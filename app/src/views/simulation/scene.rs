use crate::app::simulation::{Component, Simulation};
use crate::gui;

pub(super) fn draw(ui: &mut gui::Ui, sim: &mut Simulation) {
    let cfg = sim.active_config.as_ref().unwrap_or(&sim.config);
    ui.horizontal(|ui| {
        for (n, component) in Component::ALL.into_iter().enumerate() {
            if n > 0 {
                ui.add_sized([16.0, 72.0], gui::Label::new("→"));
            }
            let detail = match component {
                Component::Controller => {
                    if cfg.firmware.is_some() {
                        "工程固件".into()
                    } else {
                        "等待构建".into()
                    }
                }
                Component::Inverter => format!(
                    "{:.1} V · {}",
                    cfg.inverter.bus_voltage,
                    if cfg.inverter.fidelity == crate::simulator::Fidelity::Average {
                        "平均"
                    } else {
                        "开关"
                    }
                ),
                Component::Motor => format!("{} 极对", cfg.motor.pole_pairs),
                Component::Gear => format!("{:.1} : 1", cfg.gear.ratio),
                Component::Load => format!("J = {:.4}", cfg.gear.load_inertia),
            };
            let selected = sim.selected == component;
            let r = ui
                .native
                .canvas(crate::toolkit::Sizing::FILL, 72)
                .focusable()
                .aria_label(component.label())
                .paint(|p| {
                    let (w, h) = p.size();
                    let t = *p.theme();
                    p.rounded(
                        crate::toolkit::Rect::new(0.0, 0.0, w, h),
                        6.0,
                        if selected { t.accent } else { t.border },
                    );
                    p.rounded(
                        crate::toolkit::Rect::new(1.0, 1.0, w - 2.0, h - 2.0),
                        5.0,
                        if selected {
                            t.surface.mix(t.accent, 0.08)
                        } else {
                            t.surface
                        },
                    );
                    let color = if selected { t.accent } else { t.foreground };
                    let font = crate::toolkit::Font::ui(13.0);
                    p.text(
                        font,
                        ((w - p.measure(font, component.label())) * 0.5, 15.0),
                        component.label(),
                        color,
                    );
                    p.text(
                        font,
                        ((w - p.measure(font, &detail)) * 0.5, 42.0),
                        &detail,
                        color,
                    );
                });
            if r.clicked() {
                sim.selected = component;
            }
        }
    });
}
