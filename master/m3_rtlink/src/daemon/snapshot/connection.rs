use super::*;

impl RtlinkDaemonState {
    pub(in crate::daemon) fn debugger_product_for_probe(&self, probe_id: &str) -> &str {
        let trimmed = probe_id.trim();
        if let Some(found) = self
            .detected_probes
            .iter()
            .find(|p| p.id == trimmed || (!trimmed.is_empty() && p.serial_text == trimmed))
        {
            return found.product.as_str();
        }
        if trimmed.starts_with("stlink:") {
            "ST-Link"
        } else if trimmed.starts_with("cmsis_dap:") {
            "CMSIS-DAP"
        } else if !trimmed.is_empty() && trimmed.chars().all(|c| c.is_ascii_digit()) {
            "J-Link"
        } else if let Some(first) = self.detected_probes.first() {
            first.product.as_str()
        } else if !self.probe_serials.is_empty() {
            "J-Link"
        } else {
            "调试器"
        }
    }

    pub(in crate::daemon) fn compute_connection_summary(
        &self,
        detected_probe: Option<u32>,
    ) -> String {
        let mut transport = self.transport_summary(detected_probe);
        if !self.connected {
            return transport;
        }
        if self.actual_sample_hz.is_finite() {
            transport.push_str(&format!(" · {:.0} Hz", self.actual_sample_hz.max(0.)));
        }
        if let Some(session) = &self.device_session {
            if let Some(lbl) = rt_shared::device_sn::distinct_label(
                self.active_device_label.as_deref(),
                self.active_mcu_uid.as_deref(),
            ) {
                if let Some(uid) = self.active_mcu_uid.as_deref() {
                    let badge = rt_shared::device_sn::format_uid_badge(uid, 16);
                    return format!("编号 {lbl} · {badge} · {transport}");
                }
                return format!("编号 {lbl} · {transport}");
            }
            let sn = session.sn.as_deref().unwrap_or("未填写");
            if rt_shared::device_sn::is_uid_key(sn) || self.active_mcu_uid.as_deref() == Some(sn) {
                let badge = rt_shared::device_sn::format_uid_badge(sn, 16);
                return format!("{badge} · {transport}");
            }
            return format!("SN {sn} · {transport}");
        }
        transport
    }

    fn transport_summary(&self, detected_probe: Option<u32>) -> String {
        if let Some(dev) = &self.external_device {
            return dev.connection_summary();
        }
        if self.transport == "serial" {
            let port_lbl = if self.serial_settings.port.trim().is_empty() {
                "未选择串口"
            } else {
                self.serial_settings.port.as_str()
            };
            let dev_lbl = external_device::descriptor(&self.serial_settings.device_id)
                .map_or(self.serial_settings.device_id.as_str(), |d| d.label);
            return format!(
                "串口 · {port_lbl} · {} bps · {dev_lbl}",
                self.serial_settings.baud_rate
            );
        }
        if self.transport == "virtual" {
            "虚拟执行器 · 内存环回 (Seqlock-v1)".to_owned()
        } else if self.transport == "can" {
            if let Some(co) = &self.canopen_active {
                return co.connection_summary();
            }
            let adp_lbl = self
                .canfd_adapters
                .iter()
                .find(|a| a["value"].as_str() == Some(self.canfd_adapter.as_str()))
                .and_then(|a| a["label"].as_str())
                .unwrap_or(if self.canfd_adapter.is_empty() {
                    "未检测到适配器"
                } else {
                    self.canfd_adapter.as_str()
                });
            if self.can_protocol == "canopen" {
                format!(
                    "CANopen · {} · {} kbps · 节点 #{}",
                    adp_lbl,
                    self.canfd_nominal_bps / 1_000,
                    self.canfd_node_id
                )
            } else {
                format!(
                    "CAN-FD · {} · {} / {} Mbps · 节点 #{}",
                    adp_lbl,
                    self.canfd_nominal_bps / 1_000_000,
                    self.canfd_data_bps / 1_000_000,
                    self.canfd_node_id
                )
            }
        } else if self.transport == "ethernet" {
            if let Some(fsa) = &self.fsa_active {
                return fsa.connection_summary();
            }
            if matches!(self.ethernet_protocol.as_str(), "fsa_v3" | "fsa_v2") {
                let proto_lbl =
                    crate::transport::ethernet::EthernetProtocol::parse(&self.ethernet_protocol)
                        .label();
                if self.ethernet_host.trim().is_empty() {
                    return format!("以太网 · {proto_lbl} · 未选择设备");
                }
                let host = self.ethernet_host.as_str();
                if self.fsa_current_version.is_empty() {
                    return format!("以太网 · {proto_lbl} · {host}");
                }
                return format!(
                    "以太网 · {proto_lbl} · {host} ({})",
                    self.fsa_current_version
                );
            }
            if let Some(tchl) = &self.tchl_active {
                return format!(
                    "以太网 (EtherCAT) · {} · {}:1 · 从站 #{}",
                    tchl.info.display_model(),
                    tchl.info.gear_ratio,
                    self.ethercat_slave
                );
            }
            if let Some(huayan) = &self.huayan_active {
                return format!(
                    "以太网 (EtherCAT) · {} · {} · 从站 #{}",
                    huayan.info.display_model(),
                    huayan.info.gear_ratio_display(),
                    self.ethercat_slave
                );
            }
            if let Some(yita) = &self.yita_active {
                return format!(
                    "以太网 (EtherCAT) · {} · {} · 从站 #{}",
                    yita.info.display_model(),
                    yita.info.reduction_ratio_display(),
                    self.ethercat_slave
                );
            }
            let nic_lbl = if self.ethercat_nic.trim().is_empty() {
                ""
            } else {
                self.network_adapters
                    .iter()
                    .find(|a| a["value"].as_str() == Some(self.ethercat_nic.as_str()))
                    .and_then(|a| a["label"].as_str())
                    .unwrap_or(self.ethercat_nic.as_str())
            };
            match (nic_lbl.is_empty(), self.ethercat_slave > 0) {
                (false, true) => format!(
                    "以太网 (EtherCAT) · {nic_lbl} · 从站 #{}",
                    self.ethercat_slave
                ),
                (false, false) => format!("以太网 (EtherCAT) · {nic_lbl}"),
                (true, true) => format!("以太网 (EtherCAT) · 从站 #{}", self.ethercat_slave),
                (true, false) => "以太网 (EtherCAT) · 未选择网卡".to_owned(),
            }
        } else {
            let effective_dev = if self.jlink_device.trim().is_empty() {
                self.profile
                    .connection
                    .device
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("自动芯片")
            } else {
                self.jlink_device.as_str()
            };
            let mode_txt = match self.jlink_mode.as_str() {
                "hss" => "HSS",
                "rtt" => "RTT",
                "rtt-plus" | "rtt_plus" => "RTT-Plus",
                _ => "DMR",
            };
            let matched_probe = if !self.jlink_probe.trim().is_empty() && self.jlink_probe != "auto"
            {
                self.detected_probes.iter().find(|p| {
                    p.id == self.jlink_probe.trim() || p.serial_text == self.jlink_probe.trim()
                })
            } else if let Some(sn) = detected_probe {
                self.detected_probes.iter().find(|p| p.serial == Some(sn))
            } else {
                self.detected_probes.first()
            };
            let probe_head = if let Some(p) = matched_probe {
                if !p.serial_text.is_empty() && p.kind == "jlink" {
                    format!("{} S/N {}", p.product, p.serial_text)
                } else if !p.serial_text.is_empty() {
                    format!("{} ({})", p.product, p.serial_text)
                } else {
                    p.product.clone()
                }
            } else if let Some(sn) = self.jlink_probe.parse::<u32>().ok().or(detected_probe) {
                format!("J-Link S/N {sn}")
            } else if self.jlink_probe.starts_with("stlink:") {
                "ST-Link".to_owned()
            } else if self.jlink_probe.starts_with("cmsis_dap:") {
                "CMSIS-DAP".to_owned()
            } else {
                "未连接调试器".to_owned()
            };
            format!("{probe_head} · {effective_dev} · {mode_txt}")
        }
    }

    pub(in crate::daemon) fn connection_snapshot(&self) -> Value {
        let probes: Vec<Value> = if !self.detected_probes.is_empty() {
            self.detected_probes
                .iter()
                .map(DebuggerProbeInfo::to_option_json)
                .collect()
        } else {
            self.probe_serials
                .iter()
                .map(|serial| {
                    json!({
                        "value": serial.to_string(),
                        "label": format!("J-Link · {serial}"),
                        "note": "USB"
                    })
                })
                .collect()
        };
        let effective_jlink_probe = if !self.jlink_probe.is_empty()
            && self.jlink_probe != "auto"
            && ((self.detected_probes.is_empty() && self.probe_serials.is_empty())
                || self
                    .detected_probes
                    .iter()
                    .any(|p| p.id == self.jlink_probe)
                || self
                    .probe_serials
                    .iter()
                    .any(|s| s.to_string() == self.jlink_probe))
        {
            self.jlink_probe.clone()
        } else {
            self.detected_probes
                .first()
                .map(|p| p.id.clone())
                .or_else(|| self.probe_serials.first().map(u32::to_string))
                .unwrap_or_default()
        };
        let ethernet_online_device = if !self.ethernet_host.trim().is_empty()
            && self
                .ethernet_devices
                .iter()
                .any(|d| d["value"].as_str() == Some(self.ethernet_host.as_str()))
        {
            json!(self.ethernet_host)
        } else {
            Value::Null
        };

        let mut flash_options = Vec::new();
        if self.flash_overwrite_parameters {
            flash_options.push("overwrite_parameters");
        }
        if self.flash_clear_calibration {
            flash_options.push("clear_calibration");
        }
        if self.flash_clear_logs {
            flash_options.push("clear_logs");
        }

        let effective_jlink_device = if !self.jlink_device.trim().is_empty() {
            self.jlink_device.as_str()
        } else {
            self.profile
                .connection
                .device
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
        };

        let current_fsa_ver = if let Some(f) = &self.fsa_active {
            f.device.version_summary()
        } else if !self.fsa_current_version.is_empty() {
            self.fsa_current_version.clone()
        } else {
            "未连接 / 点击扫描检测".into()
        };

        let mut connection = json!({
            "debuggerProbe": effective_jlink_probe,
            "debuggerDevice": effective_jlink_device,
            "debuggerInterface": self.jlink_interface,
            "debuggerMode": self.jlink_mode,
            "debuggerSpeedKhz": self.jlink_speed_khz,
            "elfPath": self.elf_path,
            "firmwareFile": self.firmware_file,
            "flashOptions": flash_options,
            "flashOverwriteParameters": self.flash_overwrite_parameters,
            "flashClearCalibration": self.flash_clear_calibration,
            "flashClearLogs": self.flash_clear_logs,
            "ethernetProtocol": self.ethernet_protocol,
            "ethernetNic": self.ethercat_nic,
            "ethernetSlave": if self.ethercat_slave > 0 { json!(self.ethercat_slave) } else { Value::Null },
            "ethernetPdoProfile": self.ethercat_pdo_profile,
            "ethernetHost": self.ethernet_host,
            "ethernetOnlineDevice": ethernet_online_device,
            "ethernetDevices": self.ethernet_devices,
            "fsaCurrentVersion": current_fsa_ver,
            "fsaV3OtaVersion": self.fsa_v3_ota_version,
            "fsaV3OtaVersions": self.fsa_v3_ota_versions,
            "fsaV2CommOtaVersion": self.fsa_v2_comm_ota_version,
            "fsaV2CommOtaVersions": self.fsa_v2_comm_ota_versions,
            "fsaV2DriverOtaVersion": self.fsa_v2_driver_ota_version,
            "fsaV2DriverOtaVersions": self.fsa_v2_driver_ota_versions,
            "fsaOtaFile": self.fsa_ota_file,
            "canProtocol": self.can_protocol,
            "canAdapter": self.canfd_adapter,
            "canAdapters": self.canfd_adapters,
            "canNodeId": self.canfd_node_id,
            "canNodes": self.canfd_nodes,
            "canNominalBitrate": self.canfd_nominal_bps,
            "canDataBitrate": self.canfd_data_bps,
            "canTermination": self.canfd_termination,
            "serialDevice": self.serial_settings.device_id,
            "serialDevices": external_device::device_options("serial"),
            "serialPort": self.serial_settings.port,
            "serialPorts": self.serial_ports,
            "serialBaudRate": self.serial_settings.baud_rate,
            "serialDataBits": self.serial_settings.data_bits,
            "serialParity": self.serial_settings.parity.as_str(),
            "serialStopBits": self.serial_settings.stop_bits.as_u8(),
            "serialAddress": self.serial_settings.address,
            "serialHasAddress": external_device::descriptor(&self.serial_settings.device_id)
                .is_none_or(|d| d.uses_address),
            "sampleHz": self.configured_sample_hz,
            "realtimeMode": self.realtime_mode.as_str(),
            "realtimeCore": self.realtime_core,
            "realtimeElevated": realtime::is_process_elevated(),
            "adapters": self.network_adapters,
            "slaves": self.scanned_slaves
        });
        connection["probes"] = Value::Array(probes);
        connection
    }

    pub(in crate::daemon) fn communication_snapshot(&self) -> Value {
        let (transport_label, mode_label, speed_label) = match self.transport.as_str() {
            "debugger" => {
                let mode = match self.jlink_mode.as_str() {
                    "hss" => "HSS",
                    "rtt" => "RTT",
                    "rtt-plus" => "RTT-Plus",
                    _ => "DMR",
                };
                (
                    self.debugger_product_for_probe(&self.jlink_probe),
                    mode,
                    format!("{} kHz", self.jlink_speed_khz),
                )
            }
            "ethernet" => match self.ethernet_protocol.as_str() {
                "fsa_v3" => (
                    "以太网",
                    "FSA v3",
                    format!("{:.0} Hz", self.configured_sample_hz.max(0.0)),
                ),
                "fsa_v2" => (
                    "以太网",
                    "FSA v2",
                    format!("{:.0} Hz", self.configured_sample_hz.max(0.0)),
                ),
                _ => (
                    "以太网",
                    if self.ethercat_pdo_active {
                        "EtherCAT PDO"
                    } else {
                        "EtherCAT SDO"
                    },
                    format!("{:.0} Hz", self.configured_sample_hz.max(0.0)),
                ),
            },
            "can" => {
                if self.can_protocol == "canopen" {
                    (
                        "CAN",
                        "CANopen",
                        format!("{} kbps", self.canfd_nominal_bps / 1_000),
                    )
                } else {
                    (
                        "CAN",
                        "CAN-FD",
                        format!(
                            "{} / {} Mbps",
                            self.canfd_nominal_bps / 1_000_000,
                            self.canfd_data_bps / 1_000_000
                        ),
                    )
                }
            }
            "serial" => (
                "串口",
                "串口",
                format!("{} bps", self.serial_settings.baud_rate),
            ),
            "virtual" => ("虚拟执行器", "Seqlock", "内存环回".to_owned()),
            other => (other, "", String::new()),
        };

        let is_seqlock = self.has_seqlock_mailbox();
        let (status_code, owned, foreign_owner, reclaiming, echo_flags, commit, accepted_commit) =
            if !self.connected {
                (None, false, false, false, 0u32, 0u32, 0u32)
            } else if is_seqlock {
                (
                    self.last_mbox_status,
                    self.mbox_owned,
                    self.mbox_foreign_owner,
                    self.mbox_reclaim_needed,
                    self.last_mbox_echo_flags,
                    self.mbox_commit,
                    self.last_mbox_accepted_commit,
                )
            } else if self.transport == "ethernet" && self.ethernet_protocol == "ethercat" {
                let code = if self.ethercat_pdo_active {
                    if self.ethercat_session_claimed { 1 } else { 0 }
                } else {
                    1
                };
                (
                    Some(code),
                    !self.ethercat_pdo_active || self.ethercat_session_claimed,
                    false,
                    self.ethercat_pdo_active && !self.ethercat_session_claimed,
                    u32::from(self.ethercat_session_claimed) * 3,
                    self.mbox_sequence,
                    self.mbox_sequence,
                )
            } else {
                (
                    Some(1),
                    true,
                    false,
                    false,
                    3,
                    self.mbox_sequence,
                    self.mbox_sequence,
                )
            };

        json!({
            "transport": self.transport,
            "transportLabel": transport_label,
            "modeLabel": mode_label,
            "speedLabel": speed_label,
            "realtimeMode": self.realtime_mode.as_str(),
            "realtimeCore": self.realtime_core,
            "realtimeElevated": realtime::is_process_elevated(),
            "actualHz": if self.connected && self.actual_sample_hz.is_finite() {
                self.actual_sample_hz.round().max(0.0) as u64
            } else {
                0
            },
            "statusCode": status_code,
            "sourceCode": if self.connected && is_seqlock { self.last_mbox_source } else { None },
            "echoFlags": echo_flags,
            "owned": owned,
            "foreignOwner": foreign_owner,
            "reclaiming": reclaiming,
            "commit": commit,
            "acceptedCommit": accepted_commit,
            "timeoutCount": self.comm_timeout_count,
            "invalidCount": self.comm_invalid_count,
            "reclaimCount": self.comm_reclaim_count,
            "lastFaultStatus": self.last_comm_fault_status,
        })
    }
}
