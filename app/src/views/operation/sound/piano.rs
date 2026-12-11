use crate::{app::Workbench, gui};
use crate::toolkit::{Font, Rect, Sizing};

fn stamp(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn grid_step(span: f64) -> f64 {
    let raw = (span / 8.0).max(0.1);
    let scale = 10.0f64.powf(raw.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|v| v * scale)
        .find(|v| *v >= raw).unwrap_or(scale * 10.0)
}

impl Workbench {
    pub(crate) fn runtime_sound_content(&mut self, ui: &mut gui::Ui) {
        self.runtime.sound.roll.visible = true;
        let track = self.runtime.sound.song.as_ref()
            .and_then(|song| song.tracks.get(self.runtime.sound.track)).cloned();
        let Some(track) = track else { super::super::empty_state(ui, "无音符"); return; };
        let duration = (track.duration_us as f64 / 1_000_000.0).max(0.001);
        let elapsed = self.runtime.sound.position_us as f64 / 1_000_000.0;
        ui.horizontal(|ui| {
            ui.native.text(&track.name).w_fill();
            ui.native.text(format!("{} / {}", stamp(elapsed), stamp(duration))).muted();
            if ui.native.button("全览").small().clicked() {
                self.runtime.sound.roll.span_s = duration.max(1.0);
                self.runtime.sound.roll.start_s = 0.0;
                self.runtime.sound.roll.follow = false;
            }
            if ui.native.button("跟随").small().selected(self.runtime.sound.roll.follow).clicked() {
                self.runtime.sound.roll.follow = !self.runtime.sound.roll.follow;
            }
            if ui.native.button("−").small().clicked() { self.runtime.sound.roll.span_s *= 1.5; }
            if ui.native.button("+").small().clicked() { self.runtime.sound.roll.span_s /= 1.5; }
        });
        let running = self.runtime.snapshot.sound.as_ref().is_some_and(|s| !s.paused);
        let input = ui.native.input().clone();
        let view = &mut self.runtime.sound.roll;
        view.span_s = view.span_s.clamp(1.0, duration.max(1.0));
        if view.follow && running && !view.dragging &&
            (elapsed < view.start_s || elapsed > view.start_s + view.span_s * 0.8) {
            view.start_s = (elapsed - view.span_s * 0.2).max(0.0);
        }
        view.start_s = view.start_s.clamp(0.0, (duration - view.span_s).max(0.0));
        let mut seek = None;
        let mut consumed_wheel = false;
        let response = ui.native.canvas(Sizing::FILL, Sizing::FILL)
            .focusable().aria_label("MIDI 钢琴卷帘").aria_value(stamp(elapsed)).paint(|p| {
                let (width, height) = p.size();
                if width < 100.0 || height < 90.0 || !p.is_visible() { return; }
                let theme = *p.theme();
                let keyboard = 64.0f32;
                let ruler = 32.0f32;
                let plot_width = width - keyboard;
                let rect = p.response().rect();
                let pointer = input.pointer.map(|(x, y)| (x - rect.x, y - rect.y));
                let hit = pointer.is_some_and(|(x, y)| x >= keyboard && x <= width && y >= 0.0 && y <= height);
                if p.response().pressed() && hit { view.dragging = true; }
                if view.dragging && (input.down || input.released)
                    && let Some((x, _)) = pointer {
                        let fraction = ((x - keyboard) / plot_width).clamp(0.0, 1.0) as f64;
                        seek = Some(((view.start_s + view.span_s * fraction).min(duration) * 1_000_000.0).round() as u64);
                    }
                if input.released || !input.down { view.dragging = false; }
                if hit && p.response().hovered() && input.scroll != 0.0 && !view.dragging {
                    consumed_wheel = true;
                    view.follow = false;
                    if input.shift {
                        view.start_s -= input.scroll as f64 * view.span_s * 0.001;
                    } else {
                        let fraction = ((pointer.unwrap().0 - keyboard) / plot_width).clamp(0.0, 1.0) as f64;
                        let anchor = view.start_s + view.span_s * fraction;
                        view.span_s = (view.span_s * (-input.scroll as f64 * 0.002).exp()).clamp(1.0, duration.max(1.0));
                        view.start_s = anchor - view.span_s * fraction;
                    }
                    view.start_s = view.start_s.clamp(0.0, (duration - view.span_s).max(0.0));
                }
                let end_s = view.start_s + view.span_s;
                let first_key = track.piano.first().map_or(48, |lane| lane.key).saturating_sub(2);
                let last_key = track.piano.last().map_or(72, |lane| lane.key).saturating_add(2).min(127);
                let missing = 24u8.saturating_sub(last_key - first_key + 1);
                let low = first_key.saturating_sub(missing / 2);
                let high = last_key.saturating_add(missing - missing / 2).min(127);
                let row = (height - ruler) / (high - low + 1) as f32;
                p.rect(Rect::new(0.0, 0.0, width, height), theme.surface);
                for key in low..=high {
                    let y = ruler + (high - key) as f32 * row;
                    let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
                    p.rect(Rect::new(keyboard, y, plot_width, row), if black { theme.muted.alpha(0.55) } else { theme.surface });
                    p.line((keyboard, y + row), (width, y + row), 0.6, theme.border.alpha(0.6));
                    p.rect(Rect::new(0.0, y, keyboard - 1.0, row), theme.surface);
                    if black { p.rounded(Rect::new(0.0, y + 0.5, keyboard * 0.62, (row - 1.0).max(1.0)), 2.0, theme.foreground); }
                    else { p.line((0.0, y + row), (keyboard, y + row), 0.8, theme.border); }
                    if key % 12 == 0 && row >= 9.0 {
                        p.text(Font::mono(row.min(12.0)), (keyboard - 25.0, y + (row - 12.0).max(0.0) * 0.5),
                            format!("C{}", key as i32 / 12 - 1), theme.muted_foreground);
                    }
                }
                let step = grid_step(view.span_s);
                let mut tick = (view.start_s / step).ceil() * step;
                while tick <= end_s {
                    let x = keyboard + ((tick - view.start_s) / view.span_s) as f32 * plot_width;
                    p.line((x, ruler), (x, height), 1.0, theme.border);
                    let label = if step < 1.0 { format!("{tick:.1}s") } else { stamp(tick) };
                    if x + p.measure(Font::mono(11.0), &label) < width {
                        p.text(Font::mono(11.0), (x + 4.0, 7.0), label, theme.muted_foreground);
                    }
                    tick += step;
                }
                let begin_us = (view.start_s * 1_000_000.0) as u64;
                let end_us = (end_s * 1_000_000.0) as u64;
                for lane in track.piano.iter().filter(|lane| lane.key >= low && lane.key <= high) {
                    let y = ruler + (high - lane.key) as f32 * row + 1.0;
                    let h = (row - 2.0).max(1.0);
                    let left = lane.end_index.partition_point(|v| *v <= begin_us);
                    let right = lane.notes.partition_point(|v| v.start_us < end_us);
                    let budget = (plot_width as usize).clamp(64, 2048);
                    if right.saturating_sub(left) > budget {
                        for bin in 0..budget {
                            let a = begin_us + (end_us - begin_us) * bin as u64 / budget as u64;
                            let b = begin_us + (end_us - begin_us) * (bin + 1) as u64 / budget as u64;
                            let end = lane.notes.partition_point(|n| n.start_us < b);
                            if end > 0 && lane.end_index[end - 1] > a {
                                p.rect(Rect::new(keyboard + plot_width * bin as f32 / budget as f32, y,
                                    plot_width / budget as f32 + 0.5, h), theme.accent.alpha(0.7));
                            }
                        }
                    } else {
                        for note in lane.visible(begin_us, end_us) {
                            let a = (note.start_us.max(begin_us) - begin_us) as f64 / (end_us - begin_us) as f64;
                            let b = (note.end_us.min(end_us) - begin_us) as f64 / (end_us - begin_us) as f64;
                            let x = keyboard + a as f32 * plot_width;
                            let w = ((b - a) as f32 * plot_width).max(1.5).min(width - x);
                            let active = running && note.start_us <= self.runtime.sound.position_us && note.end_us > self.runtime.sound.position_us;
                            let color = theme.accent.alpha(if active { 1.0 } else { 0.45 + note.velocity as f32 / 127.0 * 0.35 });
                            p.rounded(Rect::new(x, y, w, h), 2.0, color);
                            if active { p.rect(Rect::new(keyboard - 5.0, y, 4.0, h), theme.accent); }
                        }
                    }
                }
                let cursor_s = seek.map_or(elapsed, |v| v as f64 / 1_000_000.0);
                if (view.start_s..=end_s).contains(&cursor_s) {
                    let x = keyboard + ((cursor_s - view.start_s) / view.span_s) as f32 * plot_width;
                    p.line((x, ruler), (x, height), 2.0, theme.accent);
                    p.rounded(Rect::new((x - 5.0).max(keyboard), ruler - 10.0, 10.0f32.min(width - x + 5.0), 10.0), 3.0, theme.accent);
                }
                p.line((keyboard, 0.0), (keyboard, height), 1.0, theme.border);
                p.line((0.0, ruler), (width, ruler), 1.0, theme.border);
            });
        ui.native.grab(&response);
        if consumed_wheel { ui.native.grab_wheel(&response); }
        if let Some(position_us) = seek {
            self.runtime.sound.position_us = position_us;
            if self.runtime.snapshot.sound.is_some() { self.command(abd_core::AppCommand::SeekSound(position_us)); }
        }
        let max_start = (duration - self.runtime.sound.roll.span_s).max(0.0);
        if ui.native.slider(&mut self.runtime.sound.roll.start_s, 0.0..=max_start.max(0.001))
            .disabled(max_start == 0.0).w_fill().h(22).changed() {
            self.runtime.sound.roll.follow = false;
        }
    }
}
