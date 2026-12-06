use super::*;
use rtcore::{CalibrationBackup, FAULT_ELECTRICAL_OFFSET};

impl JlinkDevice {
    pub(super) fn backup_key(&mut self) -> Result<Option<String>, String> {
        let Some(platform) = self
            .debug_target
            .definition()
            .filter(|p| p.supports("calibrationBackup"))
        else {
            return Ok(None);
        };
        let (buffer, _, _, _) = self.read_mailbox()?;
        if u32::from_le_bytes(buffer[252..256].try_into().unwrap()) & 1 == 0 {
            return Ok(None);
        }
        let jlink = self.jlink.as_ref().ok_or("J-Link 未连接")?;
        let mut uid = vec![0; platform.debug.uid_bytes];
        let mut identity = [0; 64];
        jlink.read(platform.debug.uid_address, &mut uid)?;
        jlink.read(platform.debug.identity_address, &mut identity)?;
        if u32::from_le_bytes(identity[0..4].try_into().unwrap()) != 0x42415641
            || u32::from_le_bytes(identity[4..8].try_into().unwrap()) != 1
            || u32::from_le_bytes(identity[8..12].try_into().unwrap()) != 64
            || uid.iter().all(|b| *b == 0)
            || uid.iter().all(|b| *b == 255)
            || identity[16..48].iter().all(|b| *b == 0)
        {
            return Err("无法核对芯片或固件身份，校准备份不可用。".into());
        }
        let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
        Ok(Some(format!("{}-{}", hex(&uid), hex(&identity[16..48]))))
    }

    fn calibration_parameters(
        &mut self,
        operation: u32,
        values: [f32; 8],
    ) -> Result<[f32; 8], String> {
        if self.enabled || self.feedback.valid & 16 != 0 {
            return Err("请先失能并结束校准。".into());
        }
        if let Some(link) = &mut self.jlink {
            self.sampling.stop(link);
        }
        self.sampling.dirty = true;
        self.parameter = None;
        let until = Instant::now() + Duration::from_secs(1);
        loop {
            self.send_command(true)?;
            std::thread::sleep(Duration::from_millis(10));
            let (buffer, feedback, status, accepted) = self.read_mailbox()?;
            self.feedback = feedback;
            self.status = status;
            self.accepted_commit = accepted;
            let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
            if status == 1 && accepted == self.commit && session == self.session {
                self.acknowledge_pulse(accepted);
                break;
            }
            if Instant::now() >= until {
                return Err("设备未接受校准操作，请检查连接。".into());
            }
        }
        self.parameter_sequence = self.parameter_sequence % 16_777_215 + 1;
        let sequence = self.parameter_sequence;
        self.parameter = Some((sequence, operation, values));
        let result = (|| {
            let until = Instant::now() + Duration::from_secs(1);
            while Instant::now() < until {
                self.send_command(false)?;
                std::thread::sleep(Duration::from_millis(10));
                let (buffer, feedback, status, accepted) = self.read_mailbox()?;
                self.feedback = feedback;
                self.status = status;
                self.accepted_commit = accepted;
                let word = |at| u32::from_le_bytes(buffer[at..at + 4].try_into().unwrap());
                if accepted == self.commit && word(116) == self.session {
                    self.acknowledge_pulse(accepted);
                }
                if accepted != self.commit || word(116) != self.session || word(184) != sequence {
                    continue;
                }
                if status != 1 || word(188) != 1 {
                    return Err(match word(188) {
                        2 => "固件不支持校准备份，请更新固件。",
                        4 => "设备正在校准，暂时不能恢复。",
                        5 => "设备尚无有效校准结果。",
                        _ => "设备拒绝校准参数，请核对备份与设备。",
                    }
                    .into());
                }
                let mut values = [0.0; 8];
                for (i, value) in values.iter_mut().enumerate() {
                    *value =
                        f32::from_le_bytes(buffer[192 + i * 4..196 + i * 4].try_into().unwrap());
                }
                return Ok(values);
            }
            Err("设备未确认校准参数，请检查连接或更新固件。".into())
        })();
        self.parameter = None;
        let cleared = self.send_command(false);
        match result {
            Ok(values) => cleared.map(|_| values),
            Err(error) => Err(error),
        }
    }

    pub(super) fn read_backup(&mut self) -> Result<Option<CalibrationBackup>, String> {
        let Some(key) = self.backup_key()? else {
            return Ok(None);
        };
        let (chip_uid, firmware) = key.split_once('-').ok_or("设备身份无效")?;
        let backup = CalibrationBackup {
            version: 1,
            chip_uid: chip_uid.into(),
            firmware: firmware.into(),
            values: self.calibration_parameters(1, [0.0; 8])?,
        };
        backup.validate()?;
        Ok(Some(backup))
    }

    pub(super) fn restore_backup(&mut self, backup: &CalibrationBackup) -> Result<(), String> {
        backup.validate()?;
        if self.backup_key()?.as_deref() != Some(backup.key().as_str()) {
            return Err("备份的芯片或固件不匹配，请重新校准。".into());
        }
        if self.enabled
            || self.feedback.valid & 16 != 0
            || self.feedback.faults & !FAULT_ELECTRICAL_OFFSET != 0
        {
            return Err("请先失能并排除设备故障，再恢复校准。".into());
        }
        self.target = 0.0;
        let readback = self.calibration_parameters(2, backup.values)?;
        if readback != backup.values {
            return Err("校准回读不一致，请重新校准。".into());
        }
        let until = Instant::now() + Duration::from_secs(1);
        while Instant::now() < until {
            self.send_command(false)?;
            std::thread::sleep(Duration::from_millis(10));
            let (_, feedback, status, accepted) = self.read_mailbox()?;
            self.feedback = feedback;
            self.status = status;
            self.accepted_commit = accepted;
            if feedback.valid & 24 == 8
                && feedback.faults == 0
                && feedback.statusword & 0x6f != 0x27
            {
                return Ok(());
            }
        }
        Err("参数已写入，但设备尚未就绪，请检查采样和故障。".into())
    }
}
