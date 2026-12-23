use super::*;

impl RtlinkDaemonState {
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
            let sn = session.sn.as_deref().unwrap_or("未填写");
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
                "Serial · {port_lbl} · {} bps · {dev_lbl}",
                self.serial_settings.baud_rate
            );
        }
        if self.transport == "virtual" {
            "虚拟执行器 · 内存环回 (Seqlock-v1)".to_owned()
        } else if self.transport == "canfd" {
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
            format!(
                "CAN-FD · {} · {}M/{}M · 节点 #{}",
                adp_lbl,
                self.canfd_nominal_bps / 1_000_000,
                self.canfd_data_bps / 1_000_000,
                self.canfd_node_id
            )
        } else if self.transport == "ethercat" {
            if let Some(tchl) = &self.tchl_active {
                return format!(
                    "EtherCAT · {} · {}:1 · 从站 #{}",
                    tchl.info.display_model(),
                    tchl.info.gear_ratio,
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
                (false, true) => format!("EtherCAT · {nic_lbl} · 从站 #{}", self.ethercat_slave),
                (false, false) => format!("EtherCAT · {nic_lbl}"),
                (true, true) => format!("EtherCAT · 从站 #{}", self.ethercat_slave),
                (true, false) => "EtherCAT · 未选择网卡".to_owned(),
            }
        } else {
            let effective_sn = self.jlink_probe.parse::<u32>().ok().or(detected_probe);
            let probe = if let Some(sn) = effective_sn {
                format!("S/N {sn}")
            } else {
                "未连接调试器".to_owned()
            };
            let dev = if self.jlink_device.trim().is_empty() {
                "自动芯片"
            } else {
                self.jlink_device.as_str()
            };
            let mode_txt = match self.jlink_mode.as_str() {
                "hss" => "HSS",
                "rtt" => "RTT",
                "rtt-plus" => "RTT-Plus",
                _ => "DMR",
            };
            format!("J-Link {probe} · {dev} · {mode_txt}")
        }
    }

    pub(super) fn connection_snapshot(&self) -> Value {
        let detected_serials = &self.probe_serials;
        let mut probes = Vec::with_capacity(detected_serials.len());
        for serial in detected_serials {
            probes.push(json!({
                "value": serial.to_string(),
                "label": format!("J-Link · {serial}"),
                "note": "USB"
            }));
        }
        let effective_jlink_probe = if !self.jlink_probe.is_empty()
            && self.jlink_probe != "auto"
            && (detected_serials.is_empty()
                || detected_serials
                    .iter()
                    .any(|s| s.to_string() == self.jlink_probe))
        {
            self.jlink_probe.clone()
        } else {
            detected_serials
                .first()
                .map(u32::to_string)
                .unwrap_or_default()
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

        let mut connection = json!({
            "jlinkProbe": effective_jlink_probe,
            "jlinkDevice": self.jlink_device,
            "jlinkInterface": self.jlink_interface,
            "jlinkMode": self.jlink_mode,
            "jlinkSpeedKhz": self.jlink_speed_khz,
            "elfPath": self.elf_path,
            "firmwareFile": self.firmware_file,
            "flashOptions": flash_options,
            "flashOverwriteParameters": self.flash_overwrite_parameters,
            "flashClearCalibration": self.flash_clear_calibration,
            "flashClearLogs": self.flash_clear_logs,
            "ethercatNic": self.ethercat_nic,
            "ethercatSlave": if self.ethercat_slave > 0 { json!(self.ethercat_slave) } else { Value::Null },
            "ethercatPdoProfile": self.ethercat_pdo_profile,
            "canfdAdapter": self.canfd_adapter,
            "canfdAdapters": self.canfd_adapters,
            "canfdNodeId": self.canfd_node_id,
            "canfdNodes": self.canfd_nodes,
            "canfdNominalBitrate": self.canfd_nominal_bps,
            "canfdDataBitrate": self.canfd_data_bps,
            "canfdTermination": self.canfd_termination,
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
            "adapters": self.network_adapters,
            "slaves": self.scanned_slaves
        });
        connection["probes"] = Value::Array(probes);
        connection
    }
}
