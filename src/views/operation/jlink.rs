use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui::{self, RichText};
use rtscope::Signal;

impl Workbench {
    pub(crate) fn runtime_jlink_content(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        w::card(ui, "J-Link", "", |ui| self.connection_settings(ui));
        ui.add_space(SPACE_MD);
        w::card(ui, "变量", "", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(!self.busy(), |ui| {
                    if w::secondary(ui, "选择 ELF／AXF").clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("固件与调试符号", &["elf", "axf", "out"])
                            .pick_file()
                    {
                        self.load_symbols(path, &ctx);
                    }
                    if self.jlink.path.is_some()
                        && w::small(ui, "重新加载", w::Tone::Secondary).clicked()
                    {
                        self.load_symbols(self.jlink.path.clone().unwrap(), &ctx);
                    }
                });
            });
            if let Some(path) = &self.jlink.path {
                ui.add(
                    egui::Label::new(
                        RichText::new(path.file_name().unwrap_or_default().to_string_lossy())
                            .color(muted(&ctx)),
                    )
                    .truncate(),
                )
                .on_hover_text(path.display().to_string());
            } else {
                ui.label(RichText::new("选择固件文件后，将变量拖入示波器").color(muted(&ctx)));
                return;
            }
            ui.add_space(SPACE_SM);
            ui.add(
                egui::TextEdit::singleline(&mut self.jlink.search)
                    .hint_text("搜索变量")
                    .desired_width(f32::INFINITY),
            );
            let search = self.jlink.search.trim().to_lowercase();
            let variables: Vec<_> = self
                .jlink
                .variables
                .iter()
                .filter(|v| {
                    search.is_empty()
                        || v.name.to_lowercase().contains(&search)
                        || format!("{:08x}", v.address).contains(&search)
                })
                .cloned()
                .collect();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} 个变量", variables.len())).size(SMALL_SIZE).color(muted(&ctx)));
                if self.jlink.omitted > 0 {
                    ui.label(RichText::new("ⓘ").color(muted(&ctx))).on_hover_text("仅显示有固定地址和数值类型的变量；栈变量、位域和无法解析的类型不显示。");
                }
            });
            if variables.is_empty() {
                ui.label(if self.jlink.variables.is_empty() {
                    "没有可读取的变量，请检查固件的调试信息。"
                } else {
                    "没有匹配的变量"
                });
            }
            egui::ScrollArea::vertical()
                .id_salt("jlink-variables")
                .max_height((ui.clip_rect().bottom() - ui.cursor().top() - 16.0).max(160.0))
                .auto_shrink([false, false])
                .show_rows(ui, 42.0, variables.len(), |ui, rows| {
                    for index in rows {
                        let variable = &variables[index];
                        let signal = Signal::Memory(variable.clone());
                        let selected = self.scope_signals.items().contains(&signal);
                        let value = self
                            .telemetry()
                            .variables
                            .iter()
                            .find(|r| r.variable.id == variable.id)
                            .map(|r| r.value)
                            .filter(|_| self.connected());
                        if variable_row(ui, variable, selected, value).double_clicked() {
                            self.add_scope_signal(signal, None, false);
                        }
                    }
                });
        });
    }
}

fn variable_row(
    ui: &mut egui::Ui,
    variable: &std::sync::Arc<rtcore::MemoryVariable>,
    selected: bool,
    value: Option<f64>,
) -> egui::Response {
    let ctx = ui.ctx().clone();
    let signal = Signal::Memory(variable.clone());
    ui.push_id(variable.id, |ui| {
        let (rect, response) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), 42.0),
            egui::Sense::click_and_drag(),
        );
        if selected || response.hovered() {
            ui.painter().rect_filled(
                rect,
                6,
                accent(&ctx).gamma_multiply(if selected { 0.12 } else { 0.06 }),
            );
        }
        let name = egui::WidgetText::from(RichText::new(&variable.name).monospace().size(12.5))
            .into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                rect.width() - 20.0,
                egui::TextStyle::Body,
            );
        ui.painter().galley(
            rect.left_top() + egui::vec2(8.0, 4.0),
            name,
            ui.visuals().text_color(),
        );
        let detail = match value.filter(|v| v.is_finite()) {
            Some(value) => format!(
                "{} · 0x{:08X} · {value:.4}",
                variable.scalar.label(),
                variable.address
            ),
            None => format!(
                "{} · 0x{:08X}{}",
                variable.scalar.label(),
                variable.address,
                if value.is_some() {
                    " · 无有效读数"
                } else {
                    ""
                }
            ),
        };
        ui.painter().text(
            rect.left_top() + egui::vec2(8.0, 24.0),
            egui::Align2::LEFT_TOP,
            detail,
            egui::FontId::monospace(10.5),
            muted(&ctx),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                true,
                selected,
                &variable.name,
            )
        });
        if response.drag_started() {
            response.dnd_set_drag_payload(signal.clone());
        }
        response
            .on_hover_cursor(egui::CursorIcon::Grab)
            .on_hover_text(format!("{}\n拖入示波器，或双击添加", variable.name))
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, pos2};
    #[test]
    fn dragging_a_typed_variable_reaches_the_scope_drop_target() {
        let ctx = egui::Context::default();
        let variable = std::sync::Arc::new(rtcore::MemoryVariable {
            id: 1,
            name: "motor.speed".into(),
            address: 0x24000000,
            scalar: rtcore::ScalarType::F32,
            little_endian: true,
        });
        let mut source = egui::Pos2::ZERO;
        let mut received = None;
        let mut frame = |events: Vec<Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 500.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::SidePanel::left("variables")
                        .exact_width(200.0)
                        .show(ctx, |ui| {
                            source = variable_row(ui, &variable, false, None).rect.center();
                        });
                    egui::CentralPanel::default().show(ctx, |ui| {
                        if let Some(drop) = super::super::scope::receive_scope_drop(
                            ui,
                            ui.available_rect_before_wrap(),
                            &[],
                        ) {
                            received = Some(drop);
                        }
                    });
                },
            );
            source
        };
        let source = frame(vec![]);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(vec![Event::PointerMoved(source), button(source, true)]);
        frame(vec![Event::PointerMoved(source + egui::vec2(30.0, 10.0))]);
        frame(vec![Event::PointerMoved(pos2(600.0, 200.0))]);
        frame(vec![button(pos2(600.0, 200.0), false)]);
        let (signal, panel, shift) = received.expect("variable must be delivered on release");
        assert_eq!(signal, Signal::Memory(variable));
        assert_eq!(panel, None);
        assert!(!shift);
    }
}
