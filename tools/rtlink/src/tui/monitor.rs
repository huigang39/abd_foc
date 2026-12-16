use super::*;

impl AppState {
    pub(super) fn poll_once(&mut self) {
        if let (Some(host), Some(jl)) = (&self.share_host, &self.jlink) {
            host.service_memory(
                |addr, len| {
                    let mut buf = vec![0u8; len];
                    jl.read(addr, &mut buf)?;
                    Ok(buf)
                },
                |addr, bytes| jl.write(addr, bytes),
            );
        }
        if let (Some(host), Some(master)) = (&self.ecat_share_host, self.master.as_mut()) {
            host.service_ethercat_master(master);
        }
        if self.paused || self.watches.is_empty() {
            return;
        }
        if let Err(err) = self.ensure_connected() {
            self.set_status(err, true);
            self.paused = true;
            return;
        }
        let mut any_ok = false;
        let mut first_err: Option<String> = None;
        for idx in 0..self.watches.len() {
            let Some(binding) = self.watches[idx].binding.clone() else {
                continue;
            };
            let read_res: Result<f64, String> = match binding {
                ResolvedBinding::Memory {
                    address,
                    scalar,
                    little_endian,
                } => {
                    let sz = scalar.size();
                    if let Some(jl) = &self.jlink {
                        let mut buf = [0u8; 8];
                        jl.read(address, &mut buf[..sz]).and_then(|()| {
                            scalar
                                .decode(&buf[..sz], little_endian)
                                .ok_or_else(|| "数值解码无效".into())
                        })
                    } else if let Some(shared) = &self.shared_session {
                        read_memory_shared(shared, address, sz as u32, None).and_then(|bytes| {
                            scalar
                                .decode(&bytes, little_endian)
                                .ok_or_else(|| "数值解码无效".into())
                        })
                    } else {
                        Err("未建立内存会话".into())
                    }
                }
                ResolvedBinding::BusObject {
                    index,
                    subindex,
                    scalar,
                } => {
                    let bytes_res = if let Some(shared) = &self.shared_ethercat {
                        read_sdo_shared(shared, self.slave, index, subindex)
                    } else if let Some(master) = &mut self.master {
                        master.sdo_read(self.slave, index, subindex)
                    } else {
                        Err("EtherCAT 未连接".into())
                    };
                    bytes_res.and_then(|bytes| {
                        if bytes.len() < scalar.size() {
                            Err("SDO 返回长度不足".into())
                        } else {
                            scalar
                                .decode(&bytes[..scalar.size()], true)
                                .ok_or_else(|| "SDO 解码无效".into())
                        }
                    })
                }
            };
            match read_res {
                Ok(raw_val) => {
                    let phys = self.watches[idx].entry.raw_to_physical(raw_val);
                    self.watches[idx].record(phys);
                    any_ok = true;
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e.clone());
                    }
                    self.watches[idx].last_error = Some(e);
                }
            }
        }
        if any_ok {
            self.poll_count += 1;
            self.last_ok_at = Some(Instant::now());
        } else if let Some(err) = first_err {
            self.shared_session = None;
            self.shared_ethercat = None;
            self.set_status(format!("采样异常: {err}"), true);
        }
    }

    pub(super) fn write_selected(&mut self, raw_input: &str) {
        let Some(sel) = self
            .watch_table
            .selected()
            .filter(|&i| i < self.watches.len())
        else {
            return;
        };
        if !self.watches[sel].entry.writable {
            self.set_status("该条目为只读项, 不可修改", true);
            return;
        }
        let physical = match self.watches[sel].entry.parse_input_value(raw_input) {
            Ok(v) => v,
            Err(e) => {
                self.set_status(e, true);
                return;
            }
        };
        if let Err(e) = self.ensure_connected() {
            self.set_status(e, true);
            return;
        }
        let Some(binding) = self.watches[sel].binding.clone() else {
            self.set_status("该条目尚未解析有效地址", true);
            return;
        };
        let raw_val = self.watches[sel].entry.physical_to_raw(physical);
        let write_res = match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => scalar.encode_f64(raw_val, little_endian).and_then(|bytes| {
                if let Some(jl) = &self.jlink {
                    jl.write(address, &bytes)
                } else if let Some(shared) = &self.shared_session {
                    write_memory_shared(shared, "rtlink tui", address, &bytes)
                } else {
                    Err("未连接 J-Link".into())
                }
            }),
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => scalar.encode_f64(raw_val, true).and_then(|bytes| {
                if let Some(shared) = &self.shared_ethercat {
                    write_sdo_shared(shared, "rtlink tui", self.slave, index, subindex, &bytes)
                } else if let Some(master) = &mut self.master {
                    master.sdo_write(self.slave, index, subindex, &bytes)
                } else {
                    Err("EtherCAT 未连接".into())
                }
            }),
        };
        match write_res {
            Ok(()) => {
                self.watches[sel].record(physical);
                let name = self.watches[sel].entry.display_name().to_owned();
                let txt = self.watches[sel].formatted_latest();
                self.set_status(format!("已写入 {name} = {txt}"), false);
            }
            Err(e) => self.set_status(format!("写入失败: {e}"), true),
        }
    }
}
