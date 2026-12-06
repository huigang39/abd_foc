use crate::gui;
use crate::{theme::*, widgets as w};
use codeforge::FlashUsage;

pub(super) fn show(ui: &mut gui::Ui, usage: &FlashUsage) {
    ui.label(gui::RichText::new("固件 Flash 占用").font(heading_font(SUBHEADING_SIZE)));
    bar(ui, "合计", usage.used_bytes, usage.capacity_bytes);
    if usage.regions.len() > 1 {
        w::Disclosure::new("分区占用")
            .id_salt("built-flash-usage")
            .default_open(true)
            .show(ui, |ui| {
                for region in &usage.regions {
                    let title = match region.id.as_str() {
                        "hardware" => "硬件",
                        "foc" => "算法",
                        "app" => "应用",
                        "cm7" => "Cortex-M7",
                        "cm4" => "Cortex-M4",
                        "rv32" => "RISC-V",
                        id => id,
                    };
                    bar(ui, title, region.used_bytes, region.capacity_bytes);
                }
            });
    }
}

fn bar(ui: &mut gui::Ui, title: &str, used: u64, capacity: u64) {
    let fraction = used as f64 / capacity as f64;
    ui.horizontal_wrapped(|ui| {
        ui.label(title);
        ui.label(format!(
            "{:.1} / {:.1} KiB · {:.1}%",
            used as f64 / 1024.0,
            capacity as f64 / 1024.0,
            fraction * 100.0,
        ));
    });
    let color = if fraction >= 1.0 {
        error(ui.ctx())
    } else if fraction >= 0.85 {
        warn(ui.ctx())
    } else {
        accent(ui.ctx())
    };
    ui.add(
        gui::ProgressBar::new(fraction.clamp(0.0, 1.0) as f32)
            .desired_height(12.0)
            .fill(color),
    )
    .on_hover_text(format!(
        "已用 {used} 字节 / {capacity} 字节。容量为本次编译的固件分区，不含校准、参数和日志存储。"
    ));
}
