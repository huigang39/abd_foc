use super::{
    HOME_OFFSET_INDEX, HOMING_METHOD_INDEX, HuayanDeviceInfo, SAVE_PARAMS_INDEX,
    SAVE_PARAMS_SIGNATURE, SAVE_PARAMS_SUBINDEX,
    catalog::{
        SDO_SPECS, SdoSpec, build_virtual_scaling_entries, format_sdo_entry,
        is_virtual_scaling_key, spec_index,
    },
};
use crate::ethercat;
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::mpsc::{self, Receiver, Sender},
};

pub(in crate::daemon) type SdoWriteHandle = (Receiver<Result<(), String>>, &'static SdoSpec);

pub(in crate::daemon) enum SdoEvent {
    Refreshed,
    Written,
    SavedFlash,
    HomingMethodTriggered,
    HomingStatusPolled {
        method: Option<i8>,
        home_offset: Option<i32>,
    },
}

enum SdoJob {
    RefreshAll {
        cursor: usize,
        staged: Vec<Value>,
        reply: Option<Sender<Result<(), String>>>,
    },
    WriteOne {
        spec_idx: usize,
        physical_value: f64,
        reply: Sender<Result<(), String>>,
    },
    SaveFlash {
        reply: Sender<Result<(), String>>,
    },
    TriggerHomingZero,
    PollHomingZero,
}

#[derive(Default)]
pub(in crate::daemon) struct HuayanSdoState {
    pub(in crate::daemon) entries: Vec<Value>,
    saved_values: BTreeMap<String, f64>,
    pub(in crate::daemon) generation: u64,
    pub(in crate::daemon) failed: bool,
    queue: VecDeque<SdoJob>,
}

impl HuayanSdoState {
    pub(in crate::daemon) fn busy(&self) -> bool {
        !self.queue.is_empty()
    }

    pub(in crate::daemon) fn read_all_preop(
        &mut self,
        master: &mut ethercat::Master,
        slave: u16,
        info: &HuayanDeviceInfo,
    ) {
        let mut staged = Vec::with_capacity(SDO_SPECS.len() + 4);
        staged.extend(build_virtual_scaling_entries(info));
        self.saved_values.clear();
        for spec in SDO_SPECS {
            if let Ok(bytes) = master.sdo_read(slave, spec.index, spec.subindex)
                && let Some(raw) = spec.data_type.decode_raw(&bytes)
            {
                let phys = raw * spec.scale;
                if spec.writable {
                    self.saved_values.insert(spec.id.to_owned(), phys);
                }
                staged.push(format_sdo_entry(spec, phys, spec.writable.then_some(phys)));
            }
        }
        self.entries = staged;
        self.failed = false;
        self.generation = self.generation.wrapping_add(1);
    }

    pub(in crate::daemon) fn sync_virtual_scaling(&mut self, info: &HuayanDeviceInfo) {
        let virtuals = build_virtual_scaling_entries(info);
        for item in virtuals {
            let id = item["id"].as_str().unwrap_or_default();
            if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == id) {
                *slot = item;
            } else {
                self.entries.insert(0, item);
            }
        }
        self.generation = self.generation.wrapping_add(1);
    }

    pub(in crate::daemon) fn update_cached_coe_entry(&mut self, index: u16, sub: u8, phys: f64) {
        if let Some(spec) = SDO_SPECS
            .iter()
            .find(|s| s.index == index && s.subindex == sub)
        {
            self.saved_values.insert(spec.id.to_owned(), phys);
            let updated = format_sdo_entry(spec, phys, Some(phys));
            if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == spec.id) {
                *slot = updated;
            } else {
                self.entries.push(updated);
            }
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub(in crate::daemon) fn enqueue_refresh(&mut self) -> Receiver<Result<(), String>> {
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::RefreshAll {
            cursor: 0,
            staged: Vec::with_capacity(SDO_SPECS.len() + 4),
            reply: Some(tx),
        });
        rx
    }

    pub(in crate::daemon) fn enqueue_write(
        &mut self,
        id: &str,
        value: f64,
        enabled: bool,
    ) -> Result<SdoWriteHandle, String> {
        let idx = spec_index(id).ok_or_else(|| format!("未知华沿关节参数: {id}"))?;
        let spec = &SDO_SPECS[idx];
        if !spec.writable {
            return Err(format!("参数 {} 为只读项", spec.label));
        }
        if spec.requires_disabled && enabled {
            return Err(format!("请先失能后再修改 {}", spec.label));
        }
        if !value.is_finite() {
            return Err("参数须为有效数值".into());
        }
        if spec.integer && value.fract() != 0.0 {
            return Err("此参数必须为整数".into());
        }
        if value < spec.min - 1e-6 || value > spec.max + 1e-6 {
            return Err(format!(
                "参数 {} 超出范围 [{}, {}]",
                spec.label, spec.min, spec.max
            ));
        }
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::WriteOne {
            spec_idx: idx,
            physical_value: value,
            reply: tx,
        });
        Ok((rx, spec))
    }

    pub(in crate::daemon) fn enqueue_save_flash(
        &mut self,
        enabled: bool,
    ) -> Result<Receiver<Result<(), String>>, String> {
        if enabled {
            return Err("请先失能后再保存参数至 Flash (0x1010:01)".into());
        }
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::SaveFlash { reply: tx });
        Ok(rx)
    }

    pub(in crate::daemon) fn enqueue_trigger_homing_zero(&mut self) {
        self.queue.push_back(SdoJob::TriggerHomingZero);
    }

    pub(in crate::daemon) fn enqueue_poll_homing_zero(&mut self) {
        if !self
            .queue
            .iter()
            .any(|job| matches!(job, SdoJob::PollHomingZero))
        {
            self.queue.push_back(SdoJob::PollHomingZero);
        }
    }

    pub(in crate::daemon) fn fail_all(&mut self, reason: &str) {
        while let Some(job) = self.queue.pop_front() {
            match job {
                SdoJob::RefreshAll {
                    reply: Some(tx), ..
                } => {
                    let _ = tx.send(Err(reason.to_owned()));
                }
                SdoJob::WriteOne { reply, .. } | SdoJob::SaveFlash { reply } => {
                    let _ = reply.send(Err(reason.to_owned()));
                }
                _ => {}
            }
        }
    }

    pub(in crate::daemon) fn step_live(
        &mut self,
        master: &mut ethercat::Master,
        slave: u16,
        info: &HuayanDeviceInfo,
    ) -> Option<SdoEvent> {
        let mut job = self.queue.pop_front()?;
        match &mut job {
            SdoJob::RefreshAll { cursor, staged, .. } => {
                if *cursor == 0 && staged.is_empty() {
                    staged.extend(build_virtual_scaling_entries(info));
                }
                if *cursor < SDO_SPECS.len() {
                    let spec = &SDO_SPECS[*cursor];
                    if let Ok(bytes) = master.sdo_read_live(slave, spec.index, spec.subindex)
                        && let Some(raw) = spec.data_type.decode_raw(&bytes)
                    {
                        let phys = raw * spec.scale;
                        let saved = self.saved_values.get(spec.id).copied().or_else(|| {
                            spec.writable.then(|| {
                                self.saved_values.insert(spec.id.to_owned(), phys);
                                phys
                            })
                        });
                        staged.push(format_sdo_entry(spec, phys, saved));
                    }
                    *cursor += 1;
                    self.queue.push_front(job);
                    return None;
                }
                let SdoJob::RefreshAll { staged, reply, .. } = job else {
                    unreachable!()
                };
                self.failed = false;
                self.entries = staged;
                self.generation = self.generation.wrapping_add(1);
                if let Some(tx) = reply {
                    let _ = tx.send(Ok(()));
                }
                Some(SdoEvent::Refreshed)
            }
            SdoJob::WriteOne {
                spec_idx,
                physical_value,
                ..
            } => {
                let spec = &SDO_SPECS[*spec_idx];
                let phys = *physical_value;
                let raw_val = phys / spec.scale;
                let res = spec
                    .data_type
                    .encode_raw(raw_val)
                    .and_then(|bytes| {
                        master.sdo_write_live(slave, spec.index, spec.subindex, &bytes)
                    })
                    .and_then(|()| {
                        let readback = master.sdo_read_live(slave, spec.index, spec.subindex)?;
                        let decoded = spec
                            .data_type
                            .decode_raw(&readback)
                            .ok_or_else(|| format!("读回 {} 数值无效", spec.label))?;
                        Ok(decoded * spec.scale)
                    });
                let SdoJob::WriteOne { reply, .. } = job else {
                    unreachable!()
                };
                match res {
                    Ok(actual) => {
                        let saved = if spec.index == HOMING_METHOD_INDEX
                            && (phys - f64::from(super::HOMING_METHOD_CURRENT_POS)).abs() < 1e-6
                        {
                            self.saved_values.insert(spec.id.to_owned(), actual);
                            Some(actual)
                        } else {
                            self.saved_values.get(spec.id).copied()
                        };
                        let updated = format_sdo_entry(spec, actual, saved);
                        if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == spec.id) {
                            *slot = updated;
                        } else {
                            self.entries.push(updated);
                        }
                        self.generation = self.generation.wrapping_add(1);
                        let _ = reply.send(Ok(()));
                        Some(SdoEvent::Written)
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                        None
                    }
                }
            }
            SdoJob::SaveFlash { .. } => {
                let res = master.sdo_write_live(
                    slave,
                    SAVE_PARAMS_INDEX,
                    SAVE_PARAMS_SUBINDEX,
                    &SAVE_PARAMS_SIGNATURE.to_le_bytes(),
                );
                let SdoJob::SaveFlash { reply } = job else {
                    unreachable!()
                };
                match res {
                    Ok(()) => {
                        for entry in &mut self.entries {
                            if entry["writable"] == true
                                && let Some(id) = entry["id"].as_str()
                                && !is_virtual_scaling_key(id)
                                && let Some(val) = entry["value"].as_f64()
                            {
                                self.saved_values.insert(id.to_owned(), val);
                                entry["savedValue"] = entry["value"].clone();
                                entry["modified"] = serde_json::json!(false);
                            }
                        }
                        self.generation = self.generation.wrapping_add(1);
                        let _ = reply.send(Ok(()));
                        Some(SdoEvent::SavedFlash)
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                        None
                    }
                }
            }
            SdoJob::TriggerHomingZero => master
                .sdo_write_live(
                    slave,
                    HOMING_METHOD_INDEX,
                    0,
                    &[super::HOMING_METHOD_CURRENT_POS as u8],
                )
                .ok()
                .map(|()| SdoEvent::HomingMethodTriggered),
            SdoJob::PollHomingZero => {
                let method = master
                    .sdo_read_live(slave, HOMING_METHOD_INDEX, 0)
                    .ok()
                    .and_then(|b| b.first().map(|&v| v as i8));
                let home_offset = master
                    .sdo_read_live(slave, HOME_OFFSET_INDEX, 0)
                    .ok()
                    .and_then(|b| Some(i32::from_le_bytes(b.get(..4)?.try_into().ok()?)));
                Some(SdoEvent::HomingStatusPolled {
                    method,
                    home_offset,
                })
            }
        }
    }
}
