use super::Workbench;
use abd_core::{EventLevel, SessionEvent, SessionSink};
use serde_json::json;

impl Workbench {
    pub(super) fn recording_source(&self) -> &'static str {
        match self.runtime.transport {
            rtlink::TransportKind::Jlink => "jlink",
            rtlink::TransportKind::Ethercat => "ethercat",
            rtlink::TransportKind::CanFd => "canfd",
        }
    }

    pub(super) fn record_context(&self, reason: &str) {
        self.recording.handle("app").event(SessionEvent::new(
            "context", EventLevel::Info, reason,
            json!({
                "project":self.configuration.project,"project_path":self.configuration.path,"transport":self.recording_source(),
                "selected_firmware":self.build.firmware_hex,"selected_firmware_fingerprint":self.build.firmware_digest,
                "sample_rate_hz":self.runtime.sample_rate_hz,"probe":self.runtime.probe,"debug_speed_khz":self.runtime.debug_speed_khz,
                "jlink_target":format!("{:?}",self.runtime.jlink.target),
                "display_units":self.scope.view.units,"runtime_mode":self.runtime.settings.mode,
                "ethercat":{"interface":self.runtime.ethercat.interface,"slave":self.runtime.ethercat.selected,
                    "cycle_us":self.runtime.ethercat.cycle_us,"dc":self.runtime.ethercat.dc},
            }),
        ));
    }

    pub(super) fn poll_recording(&mut self) {
        let status = self.recording.status();
        let error = status.error.clone().or_else(|| self.scope.history.recording_error());
        if error.is_some() && matches!(self.runtime.snapshot.state, abd_core::DeviceState::Enabled | abd_core::DeviceState::Calibrating) {
            self.command(abd_core::AppCommand::Disable);
        }
        if error != self.recording_error {
            self.recording_error = error.clone();
            if let Some(error) = error {
                self.runtime_message(error, true);
            }
        }
        if self.diagnostics_sampled.elapsed() >= std::time::Duration::from_secs(5) {
            self.diagnostics_sampled = std::time::Instant::now();
            let snapshot = &self.runtime.snapshot;
            let history = self.scope.history.meta().map(|meta| json!({
                "path":meta.path,"samples":meta.count,"start":meta.start,"end":meta.end,
            }));
            let visible_channels: Vec<_> = self.scope.signals.items().iter()
                .filter(|signal| !self.scope.view.hidden.contains(&signal.style_key()))
                .map(abd_core::scope::Signal::csv_name)
                .collect();
            self.recording.handle("app").event(SessionEvent::new(
                "ui_health", EventLevel::Info, "运行状态",
                json!({
                    "fps":self.frame_rate.fps(),"elapsed_s":self.started.elapsed().as_secs_f64(),
                    "state":format!("{:?}",snapshot.state),"mode":snapshot.mode,
                    "fault":snapshot.fault,"speed_rpm":snapshot.telemetry.speed_rpm,
                    "current_a":snapshot.telemetry.iq_a,"bus_v":snapshot.telemetry.bus_v,
                    "position_rad":snapshot.telemetry.position_rad,
                    "motor_c":snapshot.telemetry.motor_temperature_c,
                    "inverter_c":snapshot.telemetry.inverter_temperature_c,
                    "database_samples":status.samples,"database_events":status.events,
                    "database_dropped":status.dropped,"database_pending":status.pending,
                    "database_buffer_bytes":status.buffer_bytes,"database_peak_buffer_bytes":status.peak_buffer_bytes,
                    "database_last_write_us":status.last_write_us,"database_max_write_us":status.max_write_us,
                    "recording_error":self.recording_error,
                    "history":history,"selected_channels":self.scope.signals.items().len(),
                    "visible_channels":visible_channels.len(),"visible_channel_names":visible_channels,
                    "scope_paused":self.scope.frozen.is_some(),
                }),
            ));
        }
    }

    pub(super) fn recording_menu(&mut self, ui: &mut crate::gui::Ui) {
        if ui.native.menu_item("运行记录").icon(crate::toolkit::IconName::FolderOpen).clicked()
            && let Some(path) = self.recording.path.parent()
        {
            #[cfg(windows)]
            let result = std::process::Command::new("explorer.exe").arg(path).spawn();
            #[cfg(target_os = "macos")]
            let result = std::process::Command::new("open").arg(path).spawn();
            #[cfg(all(not(windows), not(target_os = "macos")))]
            let result = std::process::Command::new("xdg-open").arg(path).spawn();
            if let Err(error) = result {
                self.runtime_message(format!("无法打开运行记录目录：{error}"), true);
            }
        }
    }
}
