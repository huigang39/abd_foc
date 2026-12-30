use super::*;

impl AppState {
    pub(super) fn refresh_discovery(&mut self) {
        self.discover_sessions = crate::tool::session_share::list_active_sessions();
        let mut probes = if crate::tool::jlink::capability().available {
            list_probes()
        } else {
            Vec::new()
        };
        for s in &self.discover_sessions {
            if let Some(p) = s.identity.probe
                && !probes.contains(&p)
            {
                probes.push(p);
            }
        }
        self.discover_probes = probes;
        self.discover_adapters = if ethercat::available() {
            ethercat::adapters()
                .unwrap_or_default()
                .into_iter()
                .map(|a| {
                    let display = a.display_name();
                    (a.name, display)
                })
                .collect()
        } else {
            Vec::new()
        };
        if !self.discover_sessions.is_empty() && self.session_table.selected().is_none() {
            self.session_table.select(Some(0));
        } else if self.discover_sessions.is_empty() {
            self.session_table.select(None);
        }
        if !self.discover_probes.is_empty() && self.discover_table.selected().is_none() {
            self.discover_table.select(Some(0));
        } else if self.discover_probes.is_empty() {
            self.discover_table.select(None);
        }
        if !self.discover_adapters.is_empty() && self.adapter_table.selected().is_none() {
            self.adapter_table.select(Some(0));
        } else if self.discover_adapters.is_empty() {
            self.adapter_table.select(None);
        }
        self.set_status(
            format!(
                "已刷新设备: 共享会话 {} 个 | J-Link {} 个 | EtherCAT 网卡 {} 个",
                self.discover_sessions.len(),
                self.discover_probes.len(),
                self.discover_adapters.len()
            ),
            false,
        );
    }

    pub(super) fn rebind_watches_for_transport(&mut self) {
        for w in &mut self.watches {
            if let Ok(b) = w.entry.resolve_for_transport_with_mailbox(
                self.transport,
                Some(&self.symbols),
                self.mailbox_base,
            ) {
                w.binding = Some(b);
            }
        }
    }

    pub(super) fn attach_shared_session_at(&mut self, idx: usize) {
        let Some(sess) = self.discover_sessions.get(idx).cloned() else {
            return;
        };
        self.disconnect();
        if sess.identity.transport == "ethernet" {
            self.transport = Some(TransportKind::Ethernet);
            if let Some(nic) = extract_ethercat_interface(&sess) {
                self.ethercat_interface = Some(nic);
            }
            if let Some(sl) = extract_ethercat_slave(&sess) {
                self.slave = sl;
            }
            self.shared_ethercat = Some(sess.clone());
            self.rebind_watches_for_transport();
            self.paused = self.watches.is_empty();
            self.set_status(
                format!(
                    "已接入以太网 (EtherCAT) 共享会话: {} (PID {}, 从站 #{})",
                    sess.owner, sess.pid, self.slave
                ),
                false,
            );
        } else {
            self.transport = Some(TransportKind::Debugger);
            if let Some(p) = sess.identity.probe {
                self.probe = Some(p);
            }
            if !sess.identity.device.is_empty() {
                self.device = Some(sess.identity.device.clone());
            }
            if let Some(elf_str) = sess.extras.elf.as_deref()
                && self.symbols.is_empty()
                && PathBuf::from(elf_str).is_file()
                && let Ok(loaded) = symbols::load(&PathBuf::from(elf_str))
            {
                self.elf_path = Some(PathBuf::from(elf_str));
                self.symbols = loaded.variables;
                self.rebuild_symbol_filter();
            }
            if self.mailbox_base.is_none()
                && let Some(prof_str) = sess.extras.profile.as_deref()
                && let Ok(Some(prof)) = DeviceProfile::discover_optional(Some(prof_str))
            {
                self.mailbox_base = prof.mailbox_base_address();
            }
            self.shared_session = Some(sess.clone());
            self.rebind_watches_for_transport();
            self.paused = self.watches.is_empty();
            self.set_status(
                format!(
                    "已接入 J-Link 共享会话: {} (PID {}, {})",
                    sess.owner, sess.pid, sess.identity.device
                ),
                false,
            );
        }
    }

    pub(super) fn end_selected_session(&mut self) {
        if let Some(sel) = self
            .session_table
            .selected()
            .and_then(|i| self.discover_sessions.get(i).cloned())
        {
            match disconnect_session(&sel) {
                Ok(()) => {
                    if self
                        .shared_session
                        .as_ref()
                        .is_some_and(|s| s.shm_path == sel.shm_path)
                    {
                        self.shared_session = None;
                    }
                    if self
                        .shared_ethercat
                        .as_ref()
                        .is_some_and(|s| s.shm_path == sel.shm_path)
                    {
                        self.shared_ethercat = None;
                    }
                    self.refresh_discovery();
                    self.set_status("已断开后台驻留共享会话", false);
                }
                Err(e) => self.set_status(e, true),
            }
        }
    }
    pub(super) fn start_ethercat(&mut self) {
        let chosen_nic = if self.discover_focus == DiscoverFocus::Adapters {
            self.adapter_table
                .selected()
                .and_then(|i| self.discover_adapters.get(i).map(|(n, _)| n.clone()))
        } else {
            None
        }
        .or_else(|| self.ethercat_interface.clone());
        if let Some(nic) = chosen_nic {
            self.disconnect();
            let conn_args = vec![
                "--interface".to_owned(),
                nic.clone(),
                "--slave".to_owned(),
                self.slave.to_string(),
            ];
            match crate::tool::cli::ethercat_cli::run_connect(&conn_args) {
                Ok(_) => {
                    self.transport = Some(TransportKind::Ethernet);
                    self.ethercat_interface = Some(nic.clone());
                    self.refresh_discovery();
                    if let Ok(Some(active)) = find_ethercat_session_any(Some(&nic)) {
                        self.shared_ethercat = Some(active);
                        self.rebind_watches_for_transport();
                    }
                    self.set_status(
                        format!("已启动并接入 EtherCAT 驻留共享会话: {nic} #{}", self.slave),
                        false,
                    );
                }
                Err(e) => self.set_status(format!("启动 EtherCAT 驻留会话失败: {e}"), true),
            }
        } else {
            self.set_status("请先在下方 EtherCAT 网卡列表中选择一个网卡", true);
        }
    }
    pub(super) fn select_target(&mut self) {
        match self.discover_focus {
            DiscoverFocus::Sessions => {
                if let Some(idx) = self.session_table.selected() {
                    self.attach_shared_session_at(idx);
                }
            }
            DiscoverFocus::Probes => {
                if let Some(sel) = self
                    .discover_table
                    .selected()
                    .and_then(|i| self.discover_probes.get(i).copied())
                {
                    if let Some(sess_idx) = self.discover_sessions.iter().position(|s| {
                        s.identity.transport == "debugger" && s.identity.probe == Some(sel)
                    }) {
                        self.attach_shared_session_at(sess_idx);
                    } else {
                        self.disconnect();
                        self.transport = Some(TransportKind::Debugger);
                        self.probe = Some(sel);
                        self.rebind_watches_for_transport();
                        let dev_hint = self.device.as_deref().unwrap_or("<芯片型号>");
                        self.set_status(
                            format!(
                                "已选择 J-Link S/N {sel}: 请先在终端执行 `rtlink connect --probe {sel} --device {dev_hint} --confirm-core-halt` 建立共享会话, 再按 r 接入"
                            ),
                            false,
                        );
                    }
                }
            }
            DiscoverFocus::Adapters => {
                if let Some((nic, desc)) = self
                    .adapter_table
                    .selected()
                    .and_then(|i| self.discover_adapters.get(i).cloned())
                {
                    self.disconnect();
                    self.transport = Some(TransportKind::Ethernet);
                    self.ethercat_interface = Some(nic.clone());
                    if let Ok(Some(active)) = find_ethercat_session_any(Some(&nic)) {
                        self.shared_ethercat = Some(active);
                    }
                    self.rebind_watches_for_transport();
                    self.set_status(
                        format!("已选择 EtherCAT 网卡: {desc} ({nic}), 按 b 可启动后台驻留会话"),
                        false,
                    );
                }
            }
        }
    }
}
