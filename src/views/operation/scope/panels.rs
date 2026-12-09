use crate::gui::Ui;
pub(crate) fn empty_scope(ui: &mut Ui, height: f32, message: &str, frequency: bool) {
    if frequency {
        placeholder(ui, height * 0.55, message);
        placeholder(ui, height * 0.45, message);
    } else {
        placeholder(ui, height, message);
    }
}
pub(super) fn placeholder(ui: &mut Ui, height: f32, message: &str) {
    let height = height.max(60.0);
    let style = crate::toolkit::Style {
        direction: crate::toolkit::Direction::Stack,
        ..crate::toolkit::Style::column().w_fill().h(height)
    };
    ui.container(style, false, |ui| {
        ui.native.canvas(crate::toolkit::Sizing::FILL, height).paint(|p| {
            let (w, h) = p.size();
            let t = *p.theme();
            p.rounded(crate::toolkit::Rect::new(0.0, 0.0, w, h), 4.0, t.background);
            p.opaque();
            for i in 1..10 {
                let x = w * i as f32 / 10.0;
                p.line((x, 0.0), (x, h), 0.5, t.border.mix(t.background, 0.35));
            }
            for i in 1..6 {
                let y = h * i as f32 / 6.0;
                p.line((0.0, y), (w, y), 0.5, t.border.mix(t.background, 0.35));
            }
        });
        if message == "无波形" {
            super::super::empty_state(ui, message);
        } else {
            ui.container(
                crate::toolkit::Style::column().fill().items_center().justify_center(),
                false,
                |ui| {
                    ui.native.text(message).text_size(13).muted();
                },
            );
        }
    });
}
