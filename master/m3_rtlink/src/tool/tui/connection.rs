use super::*;

impl AppState {
    pub(super) fn ensure_connected(&mut self) -> Result<(), String> {
        let needs_mem = self
            .watches
            .iter()
            .any(|w| matches!(w.binding, Some(ResolvedBinding::Memory { .. })));
        let needs_sdo = self
            .watches
            .iter()
            .any(|w| matches!(w.binding, Some(ResolvedBinding::BusObject { .. })));

        if needs_mem && self.jlink.is_none() && self.shared_session.is_none() {
            let active = crate::tool::session_share::require_jlink_session(self.probe)?;
            self.shared_session = Some(active);
        }

        if needs_sdo && self.master.is_none() && self.shared_ethercat.is_none() {
            if let Some(active) = find_ethercat_session_any(self.ethercat_interface.as_deref())?
                && active.allow_shared_reads
            {
                if self.ethercat_interface.is_none() {
                    self.ethercat_interface = extract_ethercat_interface(&active);
                }
                if let Some(sl) = extract_ethercat_slave(&active)
                    && self.slave == 1
                {
                    self.slave = sl;
                }
                self.shared_ethercat = Some(active);
            } else {
                let nic = self
                    .ethercat_interface
                    .clone()
                    .ok_or("读取 EtherCAT SDO 需要先执行 `rtlink connect --transport ethercat --interface <网卡名>`, 或在设备发现页选择网卡")?;
                let id = SessionIdentity::ethercat(&nic, self.slave, 0);
                ensure_exclusive_access(&id)?;
                let opened = Master::open(&nic)?;
                self.ecat_share_host = SessionShareHost::start_with_extras(
                    id,
                    "rtlink tui",
                    true,
                    SessionExtras {
                        interface: Some(nic),
                        slave: Some(self.slave),
                        speed_khz: None,
                        elf: None,
                        profile: None,
                    },
                )
                .ok();
                self.master = Some(opened);
            }
        }
        Ok(())
    }

    pub(super) fn disconnect(&mut self) {
        self.share_host = None;
        self.jlink = None;
        self.shared_session = None;
        self.ecat_share_host = None;
        self.shared_ethercat = None;
        self.master = None;
        self.last_ok_at = None;
        self.set_status("已断开本地连接", false);
    }

    pub(super) fn toggle_connection(&mut self) {
        if self.jlink.is_some()
            || self.shared_session.is_some()
            || self.shared_ethercat.is_some()
            || self.master.is_some()
        {
            self.disconnect();
            self.paused = true;
        } else {
            self.paused = false;
            if let Err(e) = self.ensure_connected() {
                self.paused = true;
                self.set_status(e, true);
            } else {
                self.set_status("已连接目标设备", false);
            }
        }
    }
}
