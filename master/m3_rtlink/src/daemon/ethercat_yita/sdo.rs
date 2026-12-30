use super::{
    APP_CMD_INDEX, ERROR_CODE_INDEX, FAULT_CODE_INDEX, HOST_PID_INDEX, HOST_PID_SAVE_FLASH_OP,
    HOST_POSITION_ZERO_INDEX, RESTORE_PARAMS_INDEX, RESTORE_PARAMS_SIGNATURE,
    RESTORE_PARAMS_SUBINDEX, SAVE_PARAMS_INDEX, SAVE_PARAMS_SIGNATURE, SAVE_PARAMS_SUBINDEX,
    WARNING_CODE_INDEX, YitaCalibrationSnapshot,
    catalog::{SDO_SPECS, SdoSpec, format_sdo_entry, spec_index},
    encode_calibration_request,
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
    Written {
        id: String,
        value: f64,
    },
    SavedFlash,
    RestoredDefaults,
    FaultsPolled {
        error_code: Option<u16>,
        fault_code: Option<u32>,
        warning_code: Option<u32>,
    },
    CalibrationStarted {
        index: u16,
        baseline_attempt: Option<u32>,
    },
    CalibrationRejected {
        reason: String,
    },
    CalibrationPolled {
        index: u16,
        snapshot: YitaCalibrationSnapshot,
    },
    PositionZeroFinished {
        result: Result<(), String>,
    },
    AppCommandSent {
        command: u32,
        result: Result<(), String>,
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
    RestoreDefaults {
        command_sent: bool,
        cursor: usize,
        staged: Vec<Value>,
        reply: Sender<Result<(), String>>,
    },
    PollFaults,
    CalStart64 {
        index: u16,
    },
    CalAbort64 {
        index: u16,
    },
    CalPoll64 {
        index: u16,
    },
    PositionZeroTrigger,
    AppCommandWrite {
        command: u32,
    },
}

#[derive(Default)]
pub(in crate::daemon) struct YitaSdoState {
    pub(in crate::daemon) entries: Vec<Value>,
    saved_values: BTreeMap<String, f64>,
    pub(in crate::daemon) generation: u64,
    pub(in crate::daemon) failed: bool,
    queue: VecDeque<SdoJob>,
}

fn encode_host_pid_packet(operation: u32, gains: [f32; 5]) -> [u8; 24] {
    let mut pkt = [0u8; 24];
    pkt[0..4].copy_from_slice(&operation.to_le_bytes());
    for (i, g) in gains.into_iter().enumerate() {
        let off = 4 + i * 4;
        pkt[off..off + 4].copy_from_slice(&g.to_le_bytes());
    }
    pkt
}

impl YitaSdoState {
    pub(in crate::daemon) fn busy(&self) -> bool {
        !self.queue.is_empty()
    }

    pub(in crate::daemon) fn read_all_preop(&mut self, master: &mut ethercat::Master, slave: u16) {
        let mut staged = Vec::with_capacity(SDO_SPECS.len());
        self.saved_values.clear();
        for spec in SDO_SPECS {
            if let Ok(bytes) = master.sdo_read(slave, spec.index, spec.subindex)
                && let Some(phys) = spec.data_type.decode_raw(&bytes)
            {
                if spec.writable {
                    self.saved_values.insert(spec.id.to_owned(), phys);
                }
                staged.push(format_sdo_entry(spec, phys, spec.writable.then_some(phys)));
            }
        }
        self.entries = staged;
        self.failed = self.entries.is_empty();
        self.generation = self.generation.wrapping_add(1);
    }

    pub(in crate::daemon) fn value_of(&self, id: &str) -> Option<f64> {
        self.entries
            .iter()
            .find(|e| e["id"] == id)
            .and_then(|e| e["value"].as_f64())
    }

    fn current_pid_gains(&self) -> [f32; 5] {
        [
            self.value_of("yita.2100").unwrap_or(0.0) as f32,
            self.value_of("yita.2101").unwrap_or(0.0) as f32,
            self.value_of("yita.2102").unwrap_or(0.0) as f32,
            self.value_of("yita.2103").unwrap_or(0.0) as f32,
            self.value_of("yita.2104").unwrap_or(0.0) as f32,
        ]
    }

    pub(in crate::daemon) fn update_readonly_cached(&mut self, index: u16, sub: u8, phys: f64) {
        if let Some(spec) = SDO_SPECS
            .iter()
            .find(|s| s.index == index && s.subindex == sub && !s.writable)
        {
            let updated = format_sdo_entry(spec, phys, None);
            if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == spec.id)
                && slot["value"] != updated["value"]
            {
                *slot = updated;
                self.generation = self.generation.wrapping_add(1);
            }
        }
    }

    pub(in crate::daemon) fn enqueue_refresh(&mut self) -> Receiver<Result<(), String>> {
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::RefreshAll {
            cursor: 0,
            staged: Vec::with_capacity(SDO_SPECS.len()),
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
        let idx = spec_index(id).ok_or_else(|| format!("未知 YITA 关节参数: {id}"))?;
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
        if spec.id == "yita.29A0" && value.round() == 0.0 {
            return Err("方向符号仅允许 -1 或 1".into());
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
            return Err("请先失能后再保存参数至 Flash".into());
        }
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::SaveFlash { reply: tx });
        Ok(rx)
    }

    pub(in crate::daemon) fn enqueue_restore_defaults(
        &mut self,
        enabled: bool,
    ) -> Result<Receiver<Result<(), String>>, String> {
        if enabled {
            return Err("请先失能后再恢复出厂默认参数 (0x1011:01)".into());
        }
        let (tx, rx) = mpsc::channel();
        self.queue.push_back(SdoJob::RestoreDefaults {
            command_sent: false,
            cursor: 0,
            staged: Vec::with_capacity(SDO_SPECS.len()),
            reply: tx,
        });
        Ok(rx)
    }

    pub(in crate::daemon) fn enqueue_poll_faults(&mut self) {
        if !self
            .queue
            .iter()
            .any(|job| matches!(job, SdoJob::PollFaults))
        {
            self.queue.push_back(SdoJob::PollFaults);
        }
    }

    pub(in crate::daemon) fn enqueue_cal_start(&mut self, index: u16) {
        self.queue.push_back(SdoJob::CalStart64 { index });
    }

    pub(in crate::daemon) fn enqueue_cal_abort(&mut self, index: u16) {
        self.queue.push_front(SdoJob::CalAbort64 { index });
    }

    pub(in crate::daemon) fn enqueue_cal_poll(&mut self, index: u16) {
        if !self
            .queue
            .iter()
            .any(|job| matches!(job, SdoJob::CalPoll64 { index: idx } if *idx == index))
        {
            self.queue.push_back(SdoJob::CalPoll64 { index });
        }
    }

    pub(in crate::daemon) fn enqueue_position_zero(&mut self) {
        self.queue.push_back(SdoJob::PositionZeroTrigger);
    }

    pub(in crate::daemon) fn enqueue_app_command(&mut self, command: u32) {
        self.queue.push_back(SdoJob::AppCommandWrite { command });
    }

    pub(in crate::daemon) fn fail_all(&mut self, reason: &str) {
        while let Some(job) = self.queue.pop_front() {
            match job {
                SdoJob::RefreshAll {
                    reply: Some(tx), ..
                } => {
                    let _ = tx.send(Err(reason.to_owned()));
                }
                SdoJob::WriteOne { reply, .. }
                | SdoJob::SaveFlash { reply }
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
        host_pid_supported: bool,
    ) -> Option<SdoEvent> {
        let mut job = self.queue.pop_front()?;
        match &mut job {
            SdoJob::RefreshAll { cursor, staged, .. } => {
                if *cursor < SDO_SPECS.len() {
                    let spec = &SDO_SPECS[*cursor];
                    if let Ok(bytes) = master.sdo_read_live(slave, spec.index, spec.subindex)
                        && let Some(phys) = spec.data_type.decode_raw(&bytes)
                    {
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
                        Err("未读取到任何 YITA 关节模组 CoE SDO 参数".into())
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
                let phys = *physical_value;
                let res = spec
                    .data_type
                    .encode_raw(phys)
                    .and_then(|bytes| {
                        master.sdo_write_live(slave, spec.index, spec.subindex, &bytes)
                    })
                    .and_then(|()| {
                        let readback = master.sdo_read_live(slave, spec.index, spec.subindex)?;
                        spec.data_type
                            .decode_raw(&readback)
                            .ok_or_else(|| format!("读回 {} 数值无效", spec.label))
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
                        if host_pid_supported
                            && (0x2100..=0x2104).contains(&spec.index)
                            && spec.subindex == 0
                        {
                            let slot_bit = 1u32 << (spec.index - 0x2100);
                            let mut gains = self.current_pid_gains();
                            gains[(spec.index - 0x2100) as usize] = actual as f32;
                            let pkt = encode_host_pid_packet(0x100 | slot_bit, gains);
                            let _ = master.sdo_write_live(slave, HOST_PID_INDEX, 0, &pkt);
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
            SdoJob::SaveFlash { .. } => {
                let res = if host_pid_supported {
                    let pkt =
                        encode_host_pid_packet(HOST_PID_SAVE_FLASH_OP, self.current_pid_gains());
                    master
                        .sdo_write_live(slave, HOST_PID_INDEX, 0, &pkt)
                        .or_else(|_| {
                            master.sdo_write_live(
                                slave,
                                SAVE_PARAMS_INDEX,
                                SAVE_PARAMS_SUBINDEX,
                                &SAVE_PARAMS_SIGNATURE.to_le_bytes(),
                            )
                        })
                } else {
                    master.sdo_write_live(
                        slave,
                        SAVE_PARAMS_INDEX,
                        SAVE_PARAMS_SUBINDEX,
                        &SAVE_PARAMS_SIGNATURE.to_le_bytes(),
                    )
                };
                let SdoJob::SaveFlash { reply } = job else {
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
                        Some(SdoEvent::SavedFlash)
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
                        RESTORE_PARAMS_INDEX,
                        RESTORE_PARAMS_SUBINDEX,
                        &RESTORE_PARAMS_SIGNATURE.to_le_bytes(),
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
                        && let Some(phys) = spec.data_type.decode_raw(&bytes)
                    {
                        let saved = self.saved_values.get(spec.id).copied();
                        staged.push(format_sdo_entry(spec, phys, saved));
                    }
                    *cursor += 1;
                    self.queue.push_front(job);
                    return None;
                }
                let SdoJob::RestoreDefaults { staged, reply, .. } = job else {
                    unreachable!()
                };
                if !staged.is_empty() {
                    self.entries = staged;
                    self.generation = self.generation.wrapping_add(1);
                }
                let _ = reply.send(Ok(()));
                Some(SdoEvent::RestoredDefaults)
            }
            SdoJob::PollFaults => {
                let error_code = master
                    .sdo_read_live(slave, ERROR_CODE_INDEX, 0)
                    .ok()
                    .and_then(|b| (b.len() >= 2).then(|| u16::from_le_bytes([b[0], b[1]])));
                let fault_code = master
                    .sdo_read_live(slave, FAULT_CODE_INDEX, 0)
                    .ok()
                    .and_then(|b| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?)));
                let warning_code = master
                    .sdo_read_live(slave, WARNING_CODE_INDEX, 0)
                    .ok()
                    .and_then(|b| Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?)));
                Some(SdoEvent::FaultsPolled {
                    error_code,
                    fault_code,
                    warning_code,
                })
            }
            SdoJob::CalStart64 { index } => {
                let idx = *index;
                let pre = master
                    .sdo_read_live(slave, idx, 0)
                    .ok()
                    .and_then(|b| YitaCalibrationSnapshot::decode(&b));
                if let Some(snap) = pre
                    && !snap.can_start
                {
                    let reason = if snap.enabled {
                        "驱动器处于使能或上电状态, 请先失能后再启动校准".to_owned()
                    } else {
                        "当前状态不满足校准准入条件, 请先清除活动故障并确认编码器反馈正常"
                            .to_owned()
                    };
                    return Some(SdoEvent::CalibrationRejected { reason });
                }
                let baseline_attempt = pre.map(|s| s.attempt);
                let payload = encode_calibration_request(1);
                match master.sdo_write_live(slave, idx, 0, &payload) {
                    Ok(()) => Some(SdoEvent::CalibrationStarted {
                        index: idx,
                        baseline_attempt,
                    }),
                    Err(e) => Some(SdoEvent::CalibrationRejected {
                        reason: format!("启动校准写入 0x{idx:04X} 失败: {e}"),
                    }),
                }
            }
            SdoJob::CalAbort64 { index } => {
                let payload = encode_calibration_request(2);
                let _ = master.sdo_write_live(slave, *index, 0, &payload);
                None
            }
            SdoJob::CalPoll64 { index } => {
                let idx = *index;
                let bytes = master.sdo_read_live(slave, idx, 0).ok()?;
                let snapshot = YitaCalibrationSnapshot::decode(&bytes)?;
                Some(SdoEvent::CalibrationPolled {
                    index: idx,
                    snapshot,
                })
            }
            SdoJob::PositionZeroTrigger => {
                let res = master
                    .sdo_write_live(slave, HOST_POSITION_ZERO_INDEX, 0, &1u32.to_le_bytes())
                    .and_then(|()| {
                        let rb = master.sdo_read_live(slave, HOST_POSITION_ZERO_INDEX, 0)?;
                        let code = rb
                            .get(..4)
                            .and_then(|s| s.try_into().ok())
                            .map_or(0, u32::from_le_bytes);
                        if code == 1 {
                            Ok(())
                        } else {
                            Err(format!("输出轴置零保存失败 (0x2157 返回 {code})"))
                        }
                    });
                Some(SdoEvent::PositionZeroFinished { result: res })
            }
            SdoJob::AppCommandWrite { command } => {
                let cmd = *command;
                let res = master.sdo_write_live(slave, APP_CMD_INDEX, 0, &cmd.to_le_bytes());
                Some(SdoEvent::AppCommandSent {
                    command: cmd,
                    result: res,
                })
            }
        }
    }
}
