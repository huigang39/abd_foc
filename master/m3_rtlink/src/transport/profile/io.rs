use super::*;

pub struct ObjectIo {
    pub transport: Option<TransportKind>,
    pub mailbox_base: Option<u32>,
    pub symbols: Option<Vec<Arc<MemoryVariable>>>,
    pub shared_jlink: Option<crate::transport::session_share::ActiveSessionInfo>,
    pub shared_ethercat: Option<crate::transport::session_share::ActiveSessionInfo>,
    pub jlink: Option<Jlink>,
    pub master: Option<Master>,
    pub slave: u16,
}

impl ObjectIo {
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        profile: Option<&DeviceProfile>,
        transport: Option<TransportKind>,
        probe: Option<u32>,
        device: Option<String>,
        interface: DebugInterface,
        speed_khz: u32,
        elf_path: Option<PathBuf>,
        ethercat_interface: Option<String>,
        slave: u16,
        entries: &[&ObjectEntry],
    ) -> Result<Self, String> {
        let mailbox_base = profile.and_then(DeviceProfile::mailbox_base_address);
        let need_symbols = entries.iter().any(|e| {
            e.effective_symbol().is_some()
                && e.effective_address().is_none()
                && (e.effective_mailbox_offset().is_none() || mailbox_base.is_none())
                && transport != Some(TransportKind::Ethernet)
        });
        let loaded_symbols = if let Some(path) = &elf_path
            && path.is_file()
        {
            Some(symbols::load(path)?.variables)
        } else if need_symbols {
            return Err(
                "解析符号对象需要通过 --elf <fw.elf> 或 profile.connection.elf 提供 ELF 文件"
                    .into(),
            );
        } else {
            None
        };

        let mut needs_memory = entries.is_empty() && transport == Some(TransportKind::Debugger);
        let mut needs_bus = entries.is_empty() && transport == Some(TransportKind::Ethernet);
        for entry in entries {
            match entry.resolve_for_transport_with_mailbox(
                transport,
                loaded_symbols.as_deref(),
                mailbox_base,
            )? {
                ResolvedBinding::Memory { .. } => needs_memory = true,
                ResolvedBinding::BusObject { .. } => needs_bus = true,
            }
        }

        let mut shared_jlink = None;
        let mut jlink = None;
        if needs_memory {
            if crate::transport::jlink::gate::is_enabled() {
                let active = crate::transport::session_share::require_jlink_session(probe)?;
                shared_jlink = Some(active);
            } else if let Some(active) = crate::transport::session_share::find_jlink_session(probe)?
                && active.allow_shared_reads
            {
                shared_jlink = Some(active);
            } else {
                let dev = device
                    .or_else(|| profile.and_then(|p| p.connection.device.clone()))
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        crate::transport::tr(
                            "J-Link access requires target device name (--device <chip> or profile connection.device)",
                            "J-Link 访问需要目标芯片名称: 请传入 --device <型号> 或在 profile.json 的 connection.device 中指定",
                        )
                        .to_owned()
                    })?;
                let serial = match probe.or_else(|| profile.and_then(|p| p.connection.probe)) {
                    Some(s) => s,
                    None => {
                        let probes = crate::transport::jlink::list_probes();
                        match probes.as_slice() {
                            [only] => *only,
                            [] => {
                                return Err(crate::transport::tr(
                                    "No USB J-Link probe detected",
                                    "未检测到任何 USB J-Link 调试器",
                                )
                                .into());
                            }
                            _ => {
                                let joined = probes
                                    .iter()
                                    .map(u32::to_string)
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                return Err(if crate::transport::is_zh() {
                                    format!(
                                        "检测到多个 J-Link ({joined}), 请通过 --probe <S/N> 指定"
                                    )
                                } else {
                                    format!(
                                        "Multiple J-Link probes detected ({joined}); pass --probe <S/N>"
                                    )
                                });
                            }
                        }
                    }
                };
                let live_attach = profile.and_then(|p| p.connection.live_attach.clone());
                let (opened, _) = tuning::open_device_with_attach_tuned(
                    Some(serial),
                    speed_khz,
                    &dev,
                    interface,
                    live_attach,
                )?;
                jlink = Some(opened);
            }
        }

        let mut shared_ethercat = None;
        let mut eff_slave = slave;
        let master = if needs_bus {
            if let Some(active) = crate::transport::session_share::find_ethercat_session_any(
                ethercat_interface.as_deref(),
            )? && active.allow_shared_reads
            {
                if eff_slave == 1
                    && let Some(s) =
                        crate::transport::session_share::extract_ethercat_slave(&active)
                {
                    eff_slave = s;
                }
                shared_ethercat = Some(active);
                None
            } else {
                let nic = ethercat_interface
                    .or_else(|| profile.and_then(|p| p.connection.ethercat_interface.clone()))
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                    crate::transport::tr(
                        "EtherCAT access requires adapter name (--interface <nic>, profile connection.ethercatInterface, or `rtlink connect --transport ethercat --interface <nic>`)",
                        "EtherCAT 访问需要网卡名称: 请传入 --interface <网卡>, 在 profile.json 中指定 ethercatInterface, 或先执行 `rtlink connect --transport ethercat --interface <网卡>`",
                    )
                    .to_owned()
                })?;
                crate::transport::session_share::ensure_exclusive_access(
                    &crate::transport::session_share::SessionIdentity::ethercat(&nic, eff_slave, 0),
                )?;
                Some(Master::open(&nic)?)
            }
        } else {
            None
        };

        Ok(Self {
            transport,
            mailbox_base,
            symbols: loaded_symbols,
            shared_jlink,
            shared_ethercat,
            jlink,
            master,
            slave: eff_slave,
        })
    }

    pub fn read_raw_memory(&self, address: u32, buf: &mut [u8]) -> Result<(), String> {
        if let Some(active) = &self.shared_jlink {
            let bytes = crate::transport::session_share::read_memory_shared(
                active,
                address,
                buf.len() as u32,
                None,
            )?;
            if bytes.len() < buf.len() {
                return Err("J-Link 读取字节数不足".into());
            }
            buf.copy_from_slice(&bytes[..buf.len()]);
            Ok(())
        } else if let Some(jl) = &self.jlink {
            jl.read(address, buf)
        } else {
            Err("J-Link 会话未打开".into())
        }
    }

    pub fn write_raw_memory(
        &self,
        address: u32,
        bytes: &[u8],
        caller_label: &str,
    ) -> Result<(), String> {
        if let Some(active) = &self.shared_jlink {
            crate::transport::session_share::write_memory_shared(
                active,
                caller_label,
                address,
                bytes,
            )
        } else if let Some(jl) = &self.jlink {
            jl.write(address, bytes)
        } else {
            Err("J-Link 会话未打开".into())
        }
    }

    pub fn read_entry(&mut self, entry: &ObjectEntry) -> Result<f64, String> {
        let binding = entry.resolve_for_transport_with_mailbox(
            self.transport,
            self.symbols.as_deref(),
            self.mailbox_base,
        )?;
        let raw_val = match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => {
                let sz = scalar.size();
                let bytes = if let Some(active) = &self.shared_jlink {
                    crate::transport::session_share::read_memory_shared(
                        active, address, sz as u32, None,
                    )?
                } else if let Some(jl) = &self.jlink {
                    let mut buf = vec![0u8; sz];
                    jl.read(address, &mut buf)?;
                    buf
                } else {
                    return Err("J-Link 会话未打开".into());
                };
                scalar.decode(&bytes, little_endian).ok_or_else(|| {
                    format!("对象\"{}\"读取到的原始数值无效 (NaN/Inf)", entry.key())
                })?
            }
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => {
                let bytes = if let Some(active) = &self.shared_ethercat {
                    crate::transport::session_share::read_sdo_shared(
                        active, self.slave, index, subindex,
                    )?
                } else {
                    let master = self.master.as_mut().ok_or("EtherCAT 主站未打开")?;
                    master.sdo_read(self.slave, index, subindex)?
                };
                if bytes.len() < scalar.size() {
                    return Err(format!(
                        "SDO 0x{index:04X}:0x{subindex:02X} 返回长度 {} 小于类型 {} 所需 {} 字节",
                        bytes.len(),
                        scalar.label(),
                        scalar.size()
                    ));
                }
                scalar
                    .decode(&bytes[..scalar.size()], true)
                    .ok_or_else(|| format!("SDO 0x{index:04X}:0x{subindex:02X} 解码无效"))?
            }
        };
        Ok(entry.raw_to_physical(raw_val))
    }

    pub fn write_entry(
        &mut self,
        entry: &ObjectEntry,
        physical_value: f64,
        caller_label: &str,
    ) -> Result<(), String> {
        if !entry.writable {
            return Err(format!("对象\"{}\"为只读属性, 禁止写入", entry.key()));
        }
        let validated = entry.validate_bounds(physical_value)?;
        let raw_val = entry.physical_to_raw(validated);
        let binding = entry.resolve_for_transport_with_mailbox(
            self.transport,
            self.symbols.as_deref(),
            self.mailbox_base,
        )?;
        match binding {
            ResolvedBinding::Memory {
                address,
                scalar,
                little_endian,
            } => {
                let bytes = scalar.encode_f64(raw_val, little_endian)?;
                if let Some(active) = &self.shared_jlink {
                    crate::transport::session_share::write_memory_shared(
                        active,
                        caller_label,
                        address,
                        &bytes,
                    )
                } else if let Some(jl) = &self.jlink {
                    jl.write(address, &bytes)
                } else {
                    Err("J-Link 会话未打开".into())
                }
            }
            ResolvedBinding::BusObject {
                index,
                subindex,
                scalar,
            } => {
                let bytes = scalar.encode_f64(raw_val, true)?;
                if let Some(active) = &self.shared_ethercat {
                    crate::transport::session_share::write_sdo_shared(
                        active,
                        caller_label,
                        self.slave,
                        index,
                        subindex,
                        &bytes,
                    )
                } else {
                    let master = self.master.as_mut().ok_or("EtherCAT 主站未打开")?;
                    master.sdo_write(self.slave, index, subindex, &bytes)
                }
            }
        }
    }
}
