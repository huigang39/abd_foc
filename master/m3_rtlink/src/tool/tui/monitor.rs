use super::*;

impl AppState {
    pub(super) fn poll_once(&mut self) {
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

        let mut mem_targets = Vec::new();
        let mut bus_targets = Vec::new();
        for idx in 0..self.watches.len() {
            match self.watches[idx].binding.clone() {
                Some(ResolvedBinding::Memory {
                    address,
                    scalar,
                    little_endian,
                }) => mem_targets.push((idx, address, scalar, little_endian)),
                Some(ResolvedBinding::BusObject {
                    index,
                    subindex,
                    scalar,
                }) => bus_targets.push((idx, index, subindex, scalar)),
                None => {}
            }
        }

        if !mem_targets.is_empty() {
            if let Some(shared) = &self.shared_session {
                mem_targets.sort_by_key(|&(_, addr, _, _)| addr);
                let mut spans = Vec::new();
                let mut groups = Vec::new();
                let mut cursor = 0usize;
                while cursor < mem_targets.len() {
                    let start_addr = mem_targets[cursor].1;
                    let mut end_addr =
                        start_addr.saturating_add(mem_targets[cursor].2.size() as u32);
                    let mut group_end = cursor + 1;
                    while group_end < mem_targets.len() {
                        let (_, next_addr, next_sc, _) = mem_targets[group_end];
                        let next_end = next_addr.saturating_add(next_sc.size() as u32);
                        if next_end >= start_addr && (next_end - start_addr) <= 256 {
                            end_addr = end_addr.max(next_end);
                            group_end += 1;
                        } else {
                            break;
                        }
                    }
                    spans.push(MemoryReadSpan {
                        address: start_addr,
                        len: (end_addr - start_addr) as usize,
                    });
                    groups.push((start_addr, cursor, group_end));
                    cursor = group_end;
                }
                match read_memory_batch_shared(shared, &spans) {
                    Ok(chunks) => {
                        for (&(start_addr, g_start, g_end), block) in groups.iter().zip(chunks) {
                            for &(watch_idx, addr, scalar, little_endian) in
                                &mem_targets[g_start..g_end]
                            {
                                let rel = (addr - start_addr) as usize;
                                let sz = scalar.size();
                                if rel + sz <= block.len()
                                    && let Some(raw_val) =
                                        scalar.decode(&block[rel..rel + sz], little_endian)
                                {
                                    let phys =
                                        self.watches[watch_idx].entry.raw_to_physical(raw_val);
                                    self.watches[watch_idx].record(phys);
                                    any_ok = true;
                                } else {
                                    let msg = "数值解码无效".to_owned();
                                    if first_err.is_none() {
                                        first_err = Some(msg.clone());
                                    }
                                    self.watches[watch_idx].last_error = Some(msg);
                                }
                            }
                        }
                    }
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(e.clone());
                        }
                        for &(watch_idx, _, _, _) in &mem_targets {
                            self.watches[watch_idx].last_error = Some(e.clone());
                        }
                    }
                }
            } else {
                let e = "未建立内存会话".to_owned();
                if first_err.is_none() {
                    first_err = Some(e.clone());
                }
                for &(watch_idx, _, _, _) in &mem_targets {
                    self.watches[watch_idx].last_error = Some(e.clone());
                }
            }
        }

        for (idx, index, subindex, scalar) in bus_targets {
            let bytes_res = if let Some(shared) = &self.shared_ethercat {
                read_sdo_shared(shared, self.slave, index, subindex)
            } else if let Some(master) = &mut self.master {
                master.sdo_read(self.slave, index, subindex)
            } else {
                Err("EtherCAT 未连接".into())
            };
            let read_res = bytes_res.and_then(|bytes| {
                if bytes.len() < scalar.size() {
                    Err("SDO 返回长度不足".into())
                } else {
                    scalar
                        .decode(&bytes[..scalar.size()], true)
                        .ok_or_else(|| "SDO 解码无效".into())
                }
            });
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
                if let Some(shared) = &self.shared_session {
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
