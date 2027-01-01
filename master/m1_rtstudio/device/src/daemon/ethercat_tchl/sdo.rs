use super::catalog::{
    SDO_SPECS, SdoSpec, build_mit_virtual_sdo_entries, format_sdo_entry, spec_index,
};
use crate::ethercat;
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::mpsc::{self, Receiver, Sender},
};

pub(in crate::daemon) type SdoWriteHandle = (Receiver<Result<(), String>>, &'static SdoSpec);

pub(in crate::daemon) const PR1_61_SYSTEM_INIT_INDEX: u16 = 0x313D;
pub(in crate::daemon) const PR1_61_RESTORE_ALL: u16 = 77;
pub(in crate::daemon) const PR1_61_SAVE_ALL: u16 = 88;
pub(in crate::daemon) const PR8_00_SOFTWARE_RESET_INDEX: u16 = 0x3800;
pub(in crate::daemon) const PR8_01_FAULT_ZERO_INDEX: u16 = 0x3801;
pub(in crate::daemon) const PR8_01_ENCODER_FAULT_RESET: u16 = 2;
pub(in crate::daemon) const PR8_01_SECOND_ENCODER_ZERO: u16 = 5;
pub(in crate::daemon) const PR8_01_TORQUE_SENSOR_ZERO: u16 = 10;

pub(in crate::daemon) enum SdoEvent {
    Refreshed,
    Written { id: String, value: f64 },
    SavedEeprom,
    RestoredDefaults,
    RawWritten { index: u16, value: u16 },
    RawZeroPolled { index: u16, cleared: bool },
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
    SaveEeprom {
        reply: Sender<Result<(), String>>,
    },
    RestoreDefaults {
        command_sent: bool,
        cursor: usize,
        staged: Vec<Value>,
        reply: Sender<Result<(), String>>,
    },
    RawWrite {
        index: u16,
        sub: u8,
        bytes: Vec<u8>,
        value_u16: u16,
        reply: Option<Sender<Result<(), String>>>,
    },
    PollZeroU16 {
        index: u16,
        sub: u8,
    },
}

#[derive(Default)]
pub(in crate::daemon) struct TchlSdoState {
    pub(in crate::daemon) entries: Vec<Value>,
    saved_values: BTreeMap<String, f64>,
    pub(in crate::daemon) generation: u64,
    pub(in crate::daemon) failed: bool,
    queue: VecDeque<SdoJob>,
}

impl TchlSdoState {
    pub(in crate::daemon) fn busy(&self) -> bool {
        !self.queue.is_empty()
    }

    pub(in crate::daemon) fn read_all_preop(
        &mut self,
        master: &mut ethercat::Master,
        slave: u16,
        mit_supported: bool,
        kp: f64,
        kd: f64,
    ) {
        let mut staged = Vec::with_capacity(SDO_SPECS.len() + 2);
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
        if mit_supported {
            staged.extend(build_mit_virtual_sdo_entries(kp, kd));
        }
        self.entries = staged;
        self.failed = self.entries.is_empty();
        self.generation = self.generation.wrapping_add(1);
    }

    pub(in crate::daemon) fn sync_mit_gains(&mut self, kp: f64, kd: f64) {
        let mut changed = false;
        for entry in &mut self.entries {
            if entry["id"] == "tchl.4003" {
                entry["value"] = serde_json::json!(kp);
                entry["activeValue"] = serde_json::json!(kp);
                changed = true;
            } else if entry["id"] == "tchl.4004" {
                entry["value"] = serde_json::json!(kd);
                entry["activeValue"] = serde_json::json!(kd);
                changed = true;
            }
        }
        if changed {
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub(in crate::daemon) fn remove_mit_virtual_entries(&mut self) {
        let before = self.entries.len();
        self.entries
            .retain(|e| e["id"] != "tchl.4003" && e["id"] != "tchl.4004");
        if self.entries.len() != before {
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub(in crate::daemon) fn value_of(&self, id: &str) -> Option<f64> {
        self.entries
            .iter()
            .find(|e| e["id"] == id)
            .and_then(|e| e["value"].as_f64())
    }

    pub(in crate::daemon) fn enqueue_refresh(&mut self) -> Receiver<Result<(), String>> {
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::RefreshAll {
            cursor: 0,
            staged: Vec::with_capacity(SDO_SPECS.len() + 2),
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
        let idx = spec_index(id).ok_or_else(|| format!("未知 TCHL 参数: {id}"))?;
        let spec = &SDO_SPECS[idx];
        if !spec.writable {
            return Err(format!("参数 {} 为只读项", spec.label));
        }
        if spec.requires_disabled && enabled {
            return Err(format!("请先失能后再修改 {}", spec.label));
        }
        if id == "tchl.3C01" && value >= 0.5 && self.value_of("tchl.3C00").is_some_and(|v| v < 0.5)
        {
            return Err("请先开启外置力矩传感器开关 (PrC.00) 后再启用力矩闭环".into());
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

    pub(in crate::daemon) fn enqueue_save_eeprom(
        &mut self,
        enabled: bool,
    ) -> Result<Receiver<Result<(), String>>, String> {
        if enabled {
            return Err("请先失能后再写入 EEPROM".into());
        }
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::SaveEeprom { reply: tx });
        Ok(rx)
    }

    pub(in crate::daemon) fn enqueue_restore_defaults(
        &mut self,
        enabled: bool,
    ) -> Result<Receiver<Result<(), String>>, String> {
        if enabled {
            return Err("请先失能后再恢复出厂默认值".into());
        }
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::RestoreDefaults {
            command_sent: false,
            cursor: 0,
            staged: Vec::with_capacity(SDO_SPECS.len() + 2),
            reply: tx,
        });
        Ok(rx)
    }

    pub(in crate::daemon) fn enqueue_raw_u16_nowait(&mut self, index: u16, sub: u8, value: u16) {
        self.queue.push_back(SdoJob::RawWrite {
            index,
            sub,
            bytes: value.to_le_bytes().to_vec(),
            value_u16: value,
            reply: None,
        });
    }

    pub(in crate::daemon) fn enqueue_raw_i8_nowait(&mut self, index: u16, sub: u8, value: i8) {
        self.queue.push_back(SdoJob::RawWrite {
            index,
            sub,
            bytes: vec![value as u8],
            value_u16: u16::from(value as u8),
            reply: None,
        });
    }

    pub(in crate::daemon) fn enqueue_poll_zero_u16(&mut self, index: u16, sub: u8) {
        if !self.queue.iter().any(|job| {
            matches!(job, SdoJob::PollZeroU16 { index: i, sub: s } if *i == index && *s == sub)
        }) {
            self.queue.push_back(SdoJob::PollZeroU16 { index, sub });
        }
    }

    pub(in crate::daemon) fn fail_all(&mut self, reason: &str) {
        while let Some(job) = self.queue.pop_front() {
            match job {
                SdoJob::RefreshAll {
                    reply: Some(tx), ..
                }
                | SdoJob::RawWrite {
                    reply: Some(tx), ..
                } => {
                    let _ = tx.send(Err(reason.to_owned()));
                }
                SdoJob::WriteOne { reply, .. }
                | SdoJob::SaveEeprom { reply }
                | SdoJob::RestoreDefaults { reply, .. } => {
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
        mit_supported: bool,
        kp: f64,
        kd: f64,
    ) -> Option<SdoEvent> {
        let mut job = self.queue.pop_front()?;
        match &mut job {
            SdoJob::RefreshAll { cursor, staged, .. } => {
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
                let SdoJob::RefreshAll {
                    mut staged, reply, ..
                } = job
                else {
                    unreachable!()
                };
                if mit_supported {
                    staged.extend(build_mit_virtual_sdo_entries(kp, kd));
                }
                let ok = !staged.is_empty();
                self.failed = !ok;
                if ok {
                    self.entries = staged;
                    self.generation = self.generation.wrapping_add(1);
                }
                if let Some(tx) = reply {
                    let _ = tx.send(if ok {
                        Ok(())
                    } else {
                        Err("未读取到任何 TCHL CoE SDO 参数".into())
                    });
                }
                ok.then_some(SdoEvent::Refreshed)
            }
            SdoJob::WriteOne {
                spec_idx,
                physical_value,
                ..
            } => {
                let spec = &SDO_SPECS[*spec_idx];
                let raw_val = *physical_value / spec.scale;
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
                        let saved = self.saved_values.get(spec.id).copied();
                        let updated = format_sdo_entry(spec, actual, saved);
                        if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == spec.id) {
                            *slot = updated;
                        } else {
                            self.entries.push(updated);
                        }
                        self.generation = self.generation.wrapping_add(1);
                        let _ = reply.send(Ok(()));
                        Some(SdoEvent::Written {
                            id: spec.id.to_owned(),
                            value: actual,
                        })
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                        None
                    }
                }
            }
            SdoJob::SaveEeprom { .. } => {
                let res = master.sdo_write_live(
                    slave,
                    PR1_61_SYSTEM_INIT_INDEX,
                    0,
                    &PR1_61_SAVE_ALL.to_le_bytes(),
                );
                let SdoJob::SaveEeprom { reply } = job else {
                    unreachable!()
                };
                match res {
                    Ok(()) => {
                        for entry in &mut self.entries {
                            if entry["writable"] == true
                                && let Some(id) = entry["id"].as_str()
                                && let Some(val) = entry["value"].as_f64()
                            {
                                self.saved_values.insert(id.to_owned(), val);
                                entry["savedValue"] = entry["value"].clone();
                                entry["modified"] = serde_json::json!(false);
                            }
                        }
                        self.generation = self.generation.wrapping_add(1);
                        let _ = reply.send(Ok(()));
                        Some(SdoEvent::SavedEeprom)
                    }
                    Err(err) => {
                        let _ = reply.send(Err(err));
                        None
                    }
                }
            }
            SdoJob::RestoreDefaults {
                command_sent,
                cursor,
                staged,
                ..
            } => {
                if !*command_sent {
                    if let Err(err) = master.sdo_write_live(
                        slave,
                        PR1_61_SYSTEM_INIT_INDEX,
                        0,
                        &PR1_61_RESTORE_ALL.to_le_bytes(),
                    ) {
                        let SdoJob::RestoreDefaults { reply, .. } = job else {
                            unreachable!()
                        };
                        let _ = reply.send(Err(err));
                        return None;
                    }
                    *command_sent = true;
                    self.queue.push_front(job);
                    return None;
                }
                if *cursor < SDO_SPECS.len() {
                    let spec = &SDO_SPECS[*cursor];
                    if let Ok(bytes) = master.sdo_read_live(slave, spec.index, spec.subindex)
                        && let Some(raw) = spec.data_type.decode_raw(&bytes)
                    {
                        let phys = raw * spec.scale;
                        let saved = self.saved_values.get(spec.id).copied();
                        staged.push(format_sdo_entry(spec, phys, saved));
                    }
                    *cursor += 1;
                    self.queue.push_front(job);
                    return None;
                }
                let SdoJob::RestoreDefaults {
                    mut staged, reply, ..
                } = job
                else {
                    unreachable!()
                };
                if mit_supported {
                    staged.extend(build_mit_virtual_sdo_entries(kp, kd));
                }
                self.entries = staged;
                self.generation = self.generation.wrapping_add(1);
                let _ = reply.send(Ok(()));
                Some(SdoEvent::RestoredDefaults)
            }
            SdoJob::RawWrite {
                index,
                sub,
                bytes,
                value_u16,
                ..
            } => {
                let (idx, s, val) = (*index, *sub, *value_u16);
                let res = master.sdo_write_live(slave, idx, s, bytes);
                let SdoJob::RawWrite { reply, .. } = job else {
                    unreachable!()
                };
                match res {
                    Ok(()) => {
                        if let Some(spec) = SDO_SPECS
                            .iter()
                            .find(|item| item.index == idx && item.subindex == s)
                        {
                            let phys = f64::from(val) * spec.scale;
                            let saved = self.saved_values.get(spec.id).copied();
                            let updated = format_sdo_entry(spec, phys, saved);
                            if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == spec.id)
                            {
                                *slot = updated;
                                self.generation = self.generation.wrapping_add(1);
                            }
                        }
                        if let Some(tx) = reply {
                            let _ = tx.send(Ok(()));
                        }
                        Some(SdoEvent::RawWritten {
                            index: idx,
                            value: val,
                        })
                    }
                    Err(err) => {
                        if let Some(tx) = reply {
                            let _ = tx.send(Err(err));
                        }
                        None
                    }
                }
            }
            SdoJob::PollZeroU16 { index, sub } => {
                let (idx, s) = (*index, *sub);
                let cleared = master
                    .sdo_read_live(slave, idx, s)
                    .ok()
                    .and_then(|b| (b.len() >= 2).then(|| u16::from_le_bytes([b[0], b[1]])))
                    .is_some_and(|v| v == 0);
                Some(SdoEvent::RawZeroPolled {
                    index: idx,
                    cleared,
                })
            }
        }
    }
}
