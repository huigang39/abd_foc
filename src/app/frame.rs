use super::{Action, Workbench};
use crate::{gui, navigation::Mode};
use std::time::{Duration, Instant};
impl Workbench {
    fn pump(&mut self, ctx: &gui::Context) {
        self.poll_recording();
        self.sync_watches();
        self.poll_ethercat();
        self.jobs.feed();
        for (mode, outcome) in self.jobs.poll() {
            self.apply(mode, outcome, ctx);
        }
        let mode_was_switching = self.runtime.snapshot.mode_switching;
        self.runtime.snapshot = self.runtime.core.snapshot();
        self.auto_load_symbols(ctx);
        self.runtime.sound.sync_playback(self.runtime.snapshot.sound.as_ref());
        if self.runtime.sound.poll() && self.runtime.snapshot.sound.is_some() {
            self.command(abd_core::AppCommand::StopSound);
        }
        if self.connected() {
            if self.runtime.settings.mode != self.runtime.snapshot.mode
                || (mode_was_switching && !self.runtime.snapshot.mode_switching)
            {
                self.runtime.target = self.runtime.snapshot.target;
                self.runtime.feedforward = Default::default();
            }
            self.runtime.settings.mode = self.runtime.snapshot.mode;
        }
        let now = self.started.elapsed().as_secs_f64();
        for event in self
            .runtime
            .snapshot
            .logs
            .iter()
            .filter(|event| event.sequence > self.runtime.last_runtime_sequence)
        {
            self.runtime_notifications
                .push(event.level, event.message.clone(), now);
        }
        self.runtime.last_runtime_sequence = self.runtime.snapshot.sequence;
        self.scope.buffer.set_retention(60.0);
        let jlink = self.runtime.core.drain_samples();
        let ethercat = self.runtime.ethercat.controller.drain_samples();
        let mut samples = if self.runtime.transport == rtlink::TransportKind::Ethercat {
            ethercat
        } else {
            jlink
        };
        self.scope.history.map_live_samples(&mut samples);
        samples.retain(|sample| self.scope.history.accepts_live_time(sample.time));
        if let Some(sample) = samples.last() {
            self.scope.history.observe_session(sample.session);
            if self
                .scope
                .buffer
                .samples()
                .back()
                .is_some_and(|old| old.session != sample.session)
            {
                self.scope.clear_frozen();
                self.scope.view.reset_data();
            }
        }
        self.runtime
            .sample_rate_meter
            .observe(&samples, Instant::now());
        self.scope.buffer.push(samples);
    }
}
impl Drop for Workbench {
    fn drop(&mut self) {
        self.save_workspace();
        if self.smoke_seconds.is_none()
            && let Err(error) = self.runtime.waveform.save()
        {
            eprintln!("无法保存指令波形设置: {error}");
        }

        if self.remember_project_on_exit
            && self.smoke_seconds.is_none()
            && let Err(error) = crate::store::remember_last_project(self.configuration.path.as_deref())
        {
            eprintln!("无法记住上次工程: {error}");
        }
    }
}
impl crate::toolkit::App for Workbench {
    fn close_requested(&mut self, _window: crate::toolkit::Window) -> bool {
        if self.close_confirmed {
            return true;
        }
        if self.jobs.is_flashing() || self.runtime.ethercat.snapshot.busy {
            self.message_in(self.mode, "正在执行硬件烧录或传输，请等待完成后退出", true);
            return false;
        }
        if self.configuration.dirty {
            self.pending = Some(Action::Quit);
            return false;
        }
        true
    }
    fn ui(&mut self, native: &mut crate::toolkit::Ui<'_>) {
        native.set_appearance(self.theme);
        self.gui.attach(native);
        self.frame_rate
            .observe(native.elapsed().as_nanos() as u64, self.started.elapsed());
        let ctx = self.gui.clone();
        self.simulation.poll(&self.configuration.project);
        if !self.simulation.notice.is_empty() {
            let notice = std::mem::take(&mut self.simulation.notice);
            self.message_in(Mode::Simulate, notice, false);
        }
        self.pump(&ctx);
        self.poll_app_update(&ctx);
        let released = native.input().released;
        let before = (self.mode == Mode::Configure && !self.connected() && !self.busy())
            .then(|| self.configuration.project.clone());
        if native.shortcut_pressed(crate::toolkit::Shortcut::command('s')) {
            self.save(&ctx);
        }
        if self.mode != Mode::Configure && native.take_window_key(crate::toolkit::Key::Space) {
            if self.mode == Mode::Operate {
                if self.runtime.sound.roll.visible || self.operation_tab == crate::navigation::OperationTab::Sound {
                    self.toggle_sound_playback();
                } else {
                    self.toggle_scope_pause();
                }
            } else {
                self.simulation.freeze();
            }
        }
        if native.key_pressed(crate::toolkit::Key::F11) {
            if self.mode == Mode::Simulate {
                self.simulation.view.fullscreen = !self.simulation.view.fullscreen;
            } else if self.mode == Mode::Operate {
                self.scope.view.fullscreen = !self.scope.view.fullscreen;
            }
        }
        if native.key_pressed(crate::toolkit::Key::Escape) {
            self.scope.view.fullscreen = false;
            self.simulation.view.fullscreen = false;
        }
        native.set_fullscreen(match self.mode {
            Mode::Simulate => self.simulation.view.fullscreen,
            Mode::Operate => self.scope.view.fullscreen,
            Mode::Configure => false,
        });
        crate::widgets::rotate_outline(&ctx);
        self.runtime.sound.roll.visible = false;
        native.column().fill().p(8).gap(8).children(|native| {
            let mut ui = gui::Ui::new(native, ctx.clone());
            self.toolbar(&mut ui);
            self.workspace_view(&mut ui);
            self.status_bar(&mut ui);
            self.dialogs(&mut ui);
            crate::notifications::Notifications::toasts(
                &mut ui,
                self.started.elapsed().as_secs_f64(),
                &mut [
                    &mut self.notifications,
                    &mut self.runtime_notifications,
                    &mut self.simulation_notifications,
                ],
            );
        });
        if let Some(before) = before
            && self.configuration.project != before
        {
            self.project_changed(&before);
            native.request_repaint();
        }
        self.ticker.set_interval(Duration::from_millis(
            if self.simulation.running || self.simulation.pending {
                16
            } else if self.connected() || self.runtime.ethercat.snapshot.running {
                16
            } else if self.status_bar_animating() {
                25
            } else if self.busy() {
                50
            } else {
                200
            },
        ));
        if self
            .smoke_seconds
            .is_some_and(|s| self.started.elapsed().as_secs_f64() > s)
        {
            self.close_confirmed = true;
            ctx.quit();
        }
        if released {
            ctx.data_mut(|d| d.remove::<abd_core::scope::Signal>(gui::drag::payload_id()));
        }
        ctx.flush(native);
        if ctx.take_quit() {
            native.quit();
        }
    }
}


