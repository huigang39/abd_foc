use crate::{app::Workbench, gui, widgets as w};
use abd_core::{AppCommand, DeviceState};
mod piano;

impl Workbench {
    pub(crate) fn can_play_sound(&self) -> bool {
        !self.runtime.sound.loading() && !self.runtime.sound.stopping()
            && self.runtime.sound.song.is_some() && self.runtime.snapshot.sound_supported
            && matches!(self.runtime.snapshot.state, DeviceState::Ready | DeviceState::Enabled)
            && !self.runtime.snapshot.mode_switching && !self.runtime.snapshot.parameters.writing && !self.busy()
    }

    pub(crate) fn toggle_sound_playback(&mut self) {
        if self.runtime.sound.stopping() { return; }
        if let Some(status) = &self.runtime.snapshot.sound {
            self.command(AppCommand::SetSoundPaused(!status.paused));
            return;
        }
        if !self.can_play_sound() { return; }
        match self.runtime.sound.playback() {
            Ok(playback) => {
                if self.runtime.sound.position_us >= playback.track.duration_us { self.runtime.sound.position_us = 0; }
                self.command(AppCommand::StartSound(playback));
                if self.runtime.sound.position_us > 0 { self.command(AppCommand::SeekSound(self.runtime.sound.position_us)); }
            }
            Err(error) => self.runtime.sound.error = Some(error),
        }
    }

    fn sound_transport(&mut self, ui: &mut gui::Ui) {
        let status = self.runtime.snapshot.sound.as_ref();
        let playing = status.is_some();
        let text = match status { Some(s) if !s.paused => "暂停", Some(_) => "继续", None => "播放" };
        ui.footer(|ui| {
            let button = ui.native.button(text).primary().h(36).w_fill().disabled(!playing && !self.can_play_sound());
            if button.clicked() { self.toggle_sound_playback(); }
            let button = ui.native.button("停止").variant(crate::toolkit::ButtonVariant::Danger).h(36).w_fill().disabled(!playing);
            if button.clicked() {
                self.runtime.sound.reset_position();
                self.command(AppCommand::StopSound);
            }
        });
    }

    pub(super) fn sound_panel(&mut self, ui: &mut gui::Ui) {
        let playing = self.runtime.snapshot.sound.is_some();
        let loading = self.runtime.sound.loading();
        ui.horizontal(|ui| {
            ui.native.text(if self.runtime.sound.name.is_empty() { "MIDI" } else { &self.runtime.sound.name }).w_fill();
            if ui.native.button("示例").disabled(loading || self.busy()).clicked() {
                self.runtime.sound.select_demo();
                if playing { self.command(AppCommand::StopSound); }
            }
            if ui.native.button("选择文件").disabled(loading || self.busy()).clicked() {
                self.runtime.sound.select_file();
            }
        });
        if loading { ui.native.text("正在读取…").muted(); }
        if let Some(error) = &self.runtime.sound.error {
            let danger = ui.native.theme().danger;
            ui.native.text(error).text_color(danger).w_fill();
        }
        let before_track = self.runtime.sound.track;
        if let Some(song) = &self.runtime.sound.song {
            w::field(ui, "轨道", |ui| {
                w::combo("sound-track").width(ui.available_width())
                    .selected_text(song.tracks.get(self.runtime.sound.track).map_or("—", |track| track.name.as_str()))
                    .show_ui(ui, |ui| {
                        for (index, track) in song.tracks.iter().enumerate() {
                            ui.add_enabled_ui(!track.segments.is_empty(), |ui| {
                                ui.selectable_value(&mut self.runtime.sound.track, index, &track.name);
                            });
                        }
                    });
            });
        }
        if before_track != self.runtime.sound.track {
            self.runtime.sound.reset_position();
            if playing { self.command(AppCommand::StopSound); }
        }
        let previous_injection = self.runtime.sound.injection;
        ui.add_enabled_ui(self.runtime.snapshot.sound_options_supported, |ui| {
            w::field(ui, "注入方向", |ui| {
                w::segmented_fill(ui, &mut self.runtime.sound.injection.torque_axis,
                    &[(false, "d 轴"), (true, "q 轴")]);
            });
            w::field(ui, "音色", |ui| {
                w::segmented_fill(ui, &mut self.runtime.sound.injection.harmonics,
                    &[(false, "正弦"), (true, "谐波")]);
            });
        });
        if self.runtime.sound.injection != previous_injection && playing {
            self.command(AppCommand::SetSoundInjection(self.runtime.sound.injection));
        }
        let previous_synthesis = self.runtime.sound.synthesis;
        ui.add_enabled_ui(self.runtime.snapshot.sound_synthesis_supported, |ui| {
            w::Disclosure::new("合成").id_salt("midi-synthesis").default_open(false).show(ui, |ui| {
                let settings = &mut self.runtime.sound.synthesis;
                w::field(ui, "声部", |ui| {
                    w::segmented_fill(ui, &mut settings.polyphony, &[(1, "单音"), (2, "双音"), (4, "四音")]);
                });
                for (label, value, minimum) in [("起音", &mut settings.attack_ms, 2),
                    ("衰减", &mut settings.decay_ms, 2), ("收音", &mut settings.release_ms, 4)] {
                    w::field(ui, label, |ui| { ui.horizontal(|ui| {
                        ui.native.number_input(value, minimum..=255).w_fill();
                        ui.native.text("ms").w(36).muted();
                    }); });
                }
                w::field(ui, "保持", |ui| {
                    ui.native.slider(&mut settings.sustain, 0.0..=1.0).step(0.01).h(24).w_fill();
                });
                w::Disclosure::new("频响").id_salt("midi-equalizer").default_open(false).show(ui, |ui| {
                    for (hz, value) in abd_core::sound::EQUALIZER_HZ.iter().zip(settings.equalizer_db.iter_mut()) {
                        w::field(ui, &format!("{hz:.0} Hz"), |ui| { ui.horizontal(|ui| {
                            ui.native.slider(value, -12.0..=12.0).step(0.5).h(24).w_fill();
                            ui.native.text(format!("{value:+.1} dB")).w(76).muted();
                        }); });
                    }
                });
            });
        });
        if previous_synthesis != self.runtime.sound.synthesis && playing {
            self.command(AppCommand::SetSoundSynthesis(self.runtime.sound.synthesis));
        }
        w::field(ui, "幅值", |ui| {
            ui.horizontal(|ui| {
                let limit = self.runtime.snapshot.sound_amplitude_limit().max(0.01) as f64;
                let changed = ui.native.number_input(&mut self.runtime.sound.amplitude_a, 0.01..=limit).w_fill().decimals(2).changed();
                ui.native.text("A").w(36).muted();
                if changed && playing {
                    self.command(AppCommand::SetSoundAmplitude(self.runtime.sound.amplitude_a as f32));
                }
            });
        });
        let previous_rate = self.runtime.sound.rate;
        ui.horizontal(|ui| {
            ui.native.text("倍速");
            ui.native.spacer();
            ui.native.text(format!("{:.2}×", self.runtime.sound.rate));
            if ui.native.button("1×").small().clicked() { self.runtime.sound.rate = 1.0; }
        });
        ui.native.slider(&mut self.runtime.sound.rate, 0.25..=4.0).step(0.05).h(24).w_fill();
        if self.runtime.sound.rate != previous_rate && playing {
            self.command(AppCommand::SetSoundRate(self.runtime.sound.rate as f64));
        }
        let previous_volume = self.runtime.sound.volume;
        ui.horizontal(|ui| {
            ui.native.text("音量");
            ui.native.spacer();
            ui.native.text(format!("{:.0}%", self.runtime.sound.volume * 100.0));
        });
        ui.native.slider(&mut self.runtime.sound.volume, 0.0..=1.0).step(0.01).h(24).w_fill();
        if self.runtime.sound.volume != previous_volume && playing {
            self.command(AppCommand::SetSoundVolume(self.runtime.sound.volume));
        }
        let previous_transpose = self.runtime.sound.transpose;
        ui.horizontal(|ui| {
            ui.native.text("音调");
            ui.native.spacer();
            ui.native.text(format!("{:+.0} 半音", self.runtime.sound.transpose));
            if ui.native.button("原调").small().clicked() { self.runtime.sound.transpose = 0.0; }
        });
        ui.native.slider(&mut self.runtime.sound.transpose, -24.0..=24.0).step(1.0).h(24).w_fill();
        if self.runtime.sound.transpose != previous_transpose && self.runtime.sound.song.is_some() {
            let transpose = self.runtime.sound.transpose.round() as i8;
            let validation = self.runtime.sound.song.as_ref()
                .and_then(|song| song.tracks.get(self.runtime.sound.track))
                .ok_or_else(|| "请选择轨道。".to_owned())
                .and_then(|track| track.validate_transpose(transpose));
            match validation {
                Ok(_) => {
                    self.runtime.sound.error = None;
                    if playing {
                        self.command(AppCommand::SetSoundTranspose(transpose));
                    }
                }
                Err(error) => {
                    self.runtime.sound.transpose = previous_transpose;
                    self.runtime.sound.error = Some(error);
                }
            }
        }
        let status = self.runtime.snapshot.sound.as_ref().filter(|_| !self.runtime.sound.stopping());
        let elapsed_us = self.runtime.sound.position_us;
        let duration_us = status.map(|status| status.duration_us).or_else(||
            self.runtime.sound.song.as_ref().and_then(|song| song.tracks.get(self.runtime.sound.track))
                .map(|track| track.duration_us)).unwrap_or(0);
        ui.horizontal(|ui| {
            ui.native.text(format!("{} / {} s", elapsed_us / 1_000_000, duration_us / 1_000_000));
            ui.native.spacer();
            let frequency = status.map_or(0.0, |status| status.frequency_hz);
            let amplitude = self.runtime.snapshot.driver_diagnostics.sound
                .filter(|_| !self.runtime.snapshot.driver_diagnostics.stale());
            ui.native.text(match amplitude {
                Some(sound) => format!("{frequency:.0} Hz · {:.2} A", sound.amplitude_a),
                None => format!("{frequency:.0} Hz"),
            });
        });
        let mut position_s = elapsed_us.min(duration_us) as f64 / 1_000_000.0;
        if ui.native.slider(&mut position_s, 0.0..=(duration_us as f64 / 1_000_000.0).max(0.001))
            .h(24).w_fill().disabled(duration_us == 0 || loading || self.runtime.sound.stopping()).changed()
        {
            self.runtime.sound.position_us = ((position_s * 1_000_000.0).round() as u64).min(duration_us);
            if playing { self.command(AppCommand::SeekSound(self.runtime.sound.position_us)); }
        }
        self.sound_transport(ui);
        if !self.runtime.snapshot.sound_supported { ui.native.text("当前通信固件不支持 MIDI 播放").muted(); }
        ui.add_space(12.0);
    }
}
