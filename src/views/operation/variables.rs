use crate::{
    app::Workbench,
    gui::{self, RichText},
    theme::*,
    widgets as w,
};
use abd_core::MemoryVariable;
use abd_core::scope::Signal;
use std::{collections::HashSet, sync::Arc};

impl Workbench {
    pub(crate) fn runtime_variables_content(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!self.busy(), |ui| {
                if !self.build.symbols.is_empty() {
                    w::action_menu(
                        ui,
                        crate::toolkit::IconName::Cpu,
                        "工程符号",
                        w::Tone::Secondary,
                        |ui| {
                            for (core, path) in self.build.symbols.clone() {
                                if w::menu_item(ui, &core, true) {
                                    self.load_symbols(path, &ctx);
                                }
                            }
                        },
                    );
                }
                if w::action(
                    ui,
                    crate::toolkit::IconName::FolderOpen,
                    "加载 ELF",
                    w::Tone::Secondary,
                )
                .clicked()
                {
                    self.select_symbols(&ctx);
                }
                if self.runtime.jlink.path.is_some()
                    && w::icon_action(ui, crate::toolkit::IconName::Refresh, "重新加载", w::Tone::Ghost)
                        .clicked()
                {
                    self.load_symbols(self.runtime.jlink.path.clone().unwrap(), &ctx);
                }
            });
            w::segmented(
                ui,
                &mut self.runtime.jlink.only_monitored,
                &[(false, "全部变量"), (true, "已监视")],
            );
        });
        let Some(path) = &self.runtime.jlink.path else {
            super::empty_state(ui, "未加载变量");
            return;
        };
        ui.add(
            gui::Label::new(
                RichText::new(path.file_name().unwrap_or_default().to_string_lossy())
                    .color(muted(&ctx)),
            )
            .truncate(),
        )
        .on_hover_text(path.display().to_string());
        w::search(
            ui,
            "variable-search",
            &mut self.runtime.jlink.search,
            "搜索变量、地址或类型",
        );
        self.runtime.jlink.filter_variables();
        let selected = self
            .runtime
            .jlink
            .requested_watches(self.scope.signals.items());
        let ids: HashSet<_> = selected.iter().map(|v| v.id).collect();
        let matching: Vec<_> = if self.runtime.jlink.only_monitored {
            self.runtime
                .jlink
                .matching
                .iter()
                .copied()
                .filter(|index| ids.contains(&self.runtime.jlink.variables[*index].id))
                .collect()
        } else {
            Vec::new()
        };
        let count = if self.runtime.jlink.only_monitored {
            matching.len()
        } else {
            self.runtime.jlink.matching.len()
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(format!(
                "{count} 项 · 已选 {}/{}",
                selected.len(),
                self.watch_limit()
            ));
            if self.runtime.jlink.omitted > 0 {
                w::info(
                    ui,
                    "仅显示有固定地址的数值变量。栈变量、位域和优化掉的变量不在列表中。",
                );
            }
            if let Some(error) = &self.runtime.jlink.watch_error {
                ui.colored_label(crate::theme::error(&ctx), error);
            } else if self.runtime.transport == rtlink::TransportKind::Ethercat {
                let state = &self.runtime.ethercat.snapshot;
                ui.label(if state.running {
                    state.variable_status.as_str()
                } else {
                    "未连接"
                });
            } else if !self.connected() {
                ui.label("未连接");
            }
        });
        if count == 0 {
            super::empty_state(
                ui,
                if self.runtime.jlink.only_monitored {
                    "未选择变量"
                } else {
                    "无匹配变量"
                },
            );
            return;
        }
        let readings = self.telemetry().variables;
        let connected = if self.runtime.transport == rtlink::TransportKind::Ethercat {
            self.runtime.ethercat.snapshot.running
        } else {
            self.connected()
        };
        let height = ui.available_height().max(46.0);
        let id = ui.id().with((
            "variables",
            self.runtime.jlink.only_monitored,
            self.runtime.jlink.search.query.text.clone(),
        ));
        ui.native.key(id, |native| {
            native
                .list(count)
                .row_height(48)
                .h(height)
                .show(|native, index| {
                    let mut row = gui::Ui {
                        native,
                        ctx: ctx.clone(),
                        id: id.with(index),
                    };
                    let index = if self.runtime.jlink.only_monitored {
                        matching[index]
                    } else {
                        self.runtime.jlink.matching[index]
                    };
                    let variable = self.runtime.jlink.variables[index].clone();
                    let signal = Signal::Memory(variable.clone());
                    let watched = ids.contains(&variable.id);
                    let plotted = self.scope.signals.items().contains(&signal);
                    let value = readings
                        .iter()
                        .find(|reading| reading.variable.id == variable.id)
                        .map(|reading| reading.value)
                        .filter(|_| connected && watched);
                    let action = variable_row(
                        &mut row,
                        &variable,
                        watched,
                        plotted,
                        value,
                        &self.runtime.jlink.search,
                    );
                    if action.monitor {
                        self.monitor_variable(variable.clone(), !watched);
                    }
                    if action.plot {
                        if plotted {
                            self.scope.signals.remove(signal);
                        } else {
                            self.add_scope_signal(signal, None, false);
                        }
                        self.sync_watches();
                    }
                })
        });
    }
}

#[derive(Default)]
struct VariableAction {
    monitor: bool,
    plot: bool,
}

fn elide(p: &crate::toolkit::Painter<'_>, text: &str, font: crate::toolkit::Font, width: f32) -> String {
    if p.measure(font, text) <= width {
        return text.to_owned();
    }
    let mut result = text.to_owned();
    while !result.is_empty() && p.measure(font, &format!("{result}…")) > width {
        result.pop();
    }
    format!("{result}…")
}

fn variable_row(
    ui: &mut gui::Ui,
    variable: &Arc<MemoryVariable>,
    watched: bool,
    plotted: bool,
    value: Option<f64>,
    search: &crate::search::Search,
) -> VariableAction {
    let mut action = VariableAction::default();
    ui.push_id(variable.id, |ui| {
        ui.horizontal(|ui| {
            action.monitor = w::icon_action(
                ui,
                crate::toolkit::IconName::Eye,
                &format!("监视 {}", variable.name),
                if watched {
                    w::Tone::Primary
                } else {
                    w::Tone::Ghost
                },
            )
            .clicked();
            let native = ui
                .native
                .canvas(crate::toolkit::Sizing::FILL, 42)
                .focusable()
                .aria_label(&variable.name)
                .paint(|p| {
                    let (width, _) = p.size();
                    let theme = *p.theme();
                    let font = crate::toolkit::Font::mono(12.5);
                    let name = elide(p, &variable.name, font, width);
                    highlighted(p, &name, search, (0.0, 2.0), font, theme.foreground);
                    let core = variable
                        .image
                        .as_ref()
                        .map(|image| {
                            if image.core == 0 {
                                " · CM7"
                            } else {
                                " · CM4"
                            }
                        })
                        .unwrap_or("");
                    let detail = format!(
                        "{} · 0x{:08X}{core}",
                        variable.scalar.label(),
                        variable.address
                    );
                    let font = crate::toolkit::Font::mono(10.5);
                    let detail = elide(p, &detail, font, width);
                    highlighted(
                        p,
                        &detail,
                        search,
                        (0.0, 24.0),
                        font,
                        theme.muted_foreground,
                    );
                });
            let response = gui::Response::new(native, ui.ctx());
            action.plot = response.double_clicked();
            gui::drag::source(ui, &response, Signal::Memory(variable.clone()));
            response.on_hover_text(&variable.name);
            let value = format_value(variable.scalar, value);
            ui.native.canvas(100, 42).aria_label(&value).paint(|p| {
                let font = crate::toolkit::Font::mono(13.0);
                let text = elide(p, &value, font, 96.0);
                p.text(
                    font,
                    (96.0 - p.measure(font, &text), 12.0),
                    &text,
                    p.theme().foreground,
                );
            });
            action.plot |= w::icon_action(
                ui,
                crate::toolkit::IconName::Chart,
                &format!("波形 {}", variable.name),
                if plotted {
                    w::Tone::Primary
                } else {
                    w::Tone::Ghost
                },
            )
            .clicked();
        })
    });
    action
}

fn format_value(scalar: abd_core::ScalarType, value: Option<f64>) -> String {
    let Some(value) = value.filter(|value| value.is_finite()) else {
        return "—".into();
    };
    match scalar {
        abd_core::ScalarType::Bool => if value == 0.0 { "false" } else { "true" }.into(),
        abd_core::ScalarType::F32 | abd_core::ScalarType::F64 => {
            if value != 0.0 && (value.abs() < 0.0001 || value.abs() >= 1e7) {
                format!("{value:.4e}")
            } else {
                format!("{value:.6}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            }
        }
        _ => format!("{value:.0}"),
    }
}

fn highlighted(
    p: &mut crate::toolkit::Painter<'_>,
    text: &str,
    search: &crate::search::Search,
    at: (f32, f32),
    font: crate::toolkit::Font,
    color: crate::toolkit::Color,
) {
    let (mut start, mut x) = (0, at.0);
    for range in search.highlights(text) {
        let prefix = &text[start..range.start];
        p.text(font, (x, at.1), prefix, color);
        x += p.measure(font, prefix);
        let hit = &text[range.clone()];
        let width = p.measure(font, hit);
        p.rect(
            crate::toolkit::Rect::new(x, at.1, width, font.size + 2.0),
            p.theme().accent.alpha(0.18),
        );
        p.text(font, (x, at.1), hit, color);
        x += width;
        start = range.end;
    }
    p.text(font, (x, at.1), &text[start..], color);
}


