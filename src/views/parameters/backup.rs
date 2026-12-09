use super::*;
use abd_core::{BackupField, BackupSlot, ParameterSnapshot};
use crate::toolkit::{Color, Font, Painter, Style};
use std::f32::consts::{FRAC_PI_2, TAU};

const TITLES: [&str; 3] = ["参数", "校准", "日志"];

pub(super) fn show(ui: &mut gui::Ui, snapshot: &ParameterSnapshot,
                   selected: &mut Option<(u32, u32, u64)>) -> Option<ParameterAction> {
    ui.native.text("备份 Flash").font_semibold();
    if let Some(error) = &snapshot.backup_error {
        ui.label(RichText::new(error).color(warn(ui.ctx())));
    }
    let Some(backup) = snapshot.backup_flash else {
        if let Some(usage) = snapshot.flash_usage.filter(|v| v.capacity_bytes > 0) {
            ring(ui, 0, abd_core::BackupFlashRegion { address: 0, capacity_bytes: usage.capacity_bytes,
                written_bytes: Some(usage.written_bytes) }, &[], snapshot.busy, selected);
        } else {
            ui.native.text("暂无设备占用数据").muted();
        }
        return None;
    };
    let count = backup.regions.iter().filter(|r| r.capacity_bytes > 0).count();
    let capacity = backup.regions.iter().map(|r| r.capacity_bytes).sum();
    ui.native.text(format!("{count} 个备份分区 · {}", bytes(capacity))).muted();
    let wide = ui.available_width() >= 720.0;
    let mut action = None;
    ui.container(if wide { Style::row().w_fill().gap(16).items_start() } else { Style::column().w_fill().gap(16) }, false, |ui| {
        for (index, region) in backup.regions.iter().enumerate().filter(|(_, r)| r.capacity_bytes > 0) {
            ui.push_id(("backup-ring", index), |ui| {
                ui.container(Style::column().w_fill().min_w(0).gap(8), false, |ui| {
                    let slots = snapshot.backup_history.as_ref().map(|h| h.regions[index].as_slice()).unwrap_or(&[]);
                    if let Some(request) = ring(ui, index, *region, slots, snapshot.busy, selected) {
                        action = Some(request);
                    }
                    if index == 0 && let (Some(written), Some(valid)) = (region.written_bytes, backup.parameter_valid_bytes)
                        && written > valid {
                        let warning = ui.native.theme().warning;
                        ui.native.text(format!("未识别数据 {}", bytes(written - valid))).text_color(warning);
                    }
                });
            });
        }
    });
    if let Some((region, slot, sequence)) = *selected {
        ui.add_space(16.0);
        if let Some(slot) = snapshot.backup_history.as_ref()
            .and_then(|history| history.regions.get(region as usize))
            .and_then(|slots| slots.iter().find(|entry| entry.slot == slot && entry.state == 2)) {
            ui.native.text(format!("{} · 槽位 {}", TITLES[region as usize], slot.slot + 1)).font_semibold();
            let warning = ui.native.theme().warning;
            ui.native.text(slot.problem_description()).text_color(warning);
            return action;
        }
        ui.native.text(format!("{} · 备份 #{sequence}", TITLES[region as usize])).font_semibold();
        if let Some(record) = snapshot.backup_record.as_ref().filter(|r|
            (r.region, r.slot, r.sequence) == (region, slot, sequence)) {
            let mut groups: BTreeMap<String, Vec<DisplayField>> = BTreeMap::new();
            for field in record.fields.iter().filter(|field| {
                    field.key.id != 0x5101
                        && !(0xa005..=0xa014).contains(&field.key.id)
                        && (field.key.id != 0xa015 || !record.fields.iter().any(|f| f.key.id == 0xa020))
                        && (field.key.id != 0xa026 || field.bytes.iter().any(|byte| *byte != 0))
            }) {
                let field = display_field(field, snapshot);
                groups.entry(field.group.clone()).or_default().push(field);
            }
            let mut groups: Vec<_> = groups.into_iter().collect();
            groups.sort_by_key(|(group, _)| super::grouping::order(group));
            ui.container(Style::column().w_fill().gap(8), false, |ui| {
                if groups.is_empty() { ui.native.text("空记录").muted(); }
                for heading in ["运行", "故障"] {
                    if let Some((group, fields)) = groups.iter().find(|(group, _)| group == heading) {
                        field_group(ui, region, group, fields);
                    }
                }
                for layer in if region == 0 { super::grouping::LAYERS.as_slice() } else { &[""] } {
                    let groups: Vec<_> = groups.iter().filter(|(group, _)|
                        !matches!(group.as_str(), "运行" | "故障")
                            && (region != 0 || super::grouping::layer(group) == *layer)).collect();
                    if groups.is_empty() { continue; }
                    let show_groups = |ui: &mut gui::Ui| {
                        for (group, fields) in &groups {
                            field_group(ui, region, group, fields);
                        }
                    };
                    if region == 0 {
                        w::Disclosure::new(RichText::new(*layer).size(15.0))
                            .id_salt(("backup-layer", region, layer)).body_indent(20.0)
                            .default_open(true).show(ui, show_groups);
                    } else { show_groups(ui); }
                }
            });
        } else if snapshot.busy {
            ui.native.text("读取中").muted();
        } else if let Some(error) = &snapshot.error {
            ui.label(RichText::new(error).color(warn(ui.ctx())));
        }
    }
    action
}

fn arc(p: &mut Painter<'_>, center: (f32, f32), radius: f32, start: f32, end: f32, width: f32, color: Color) {
    let steps = (((end - start).abs() * radius / 3.0).ceil() as usize).max(1);
    for i in 0..steps {
        let a = start + (end - start) * i as f32 / steps as f32;
        let b = start + (end - start) * (i + 1) as f32 / steps as f32;
        p.line((center.0 + radius * a.cos(), center.1 + radius * a.sin()),
               (center.0 + radius * b.cos(), center.1 + radius * b.sin()), width, color);
    }
}

fn ring(ui: &mut gui::Ui, index: usize, region: abd_core::BackupFlashRegion, slots: &[BackupSlot],
        busy: bool, selected: &mut Option<(u32, u32, u64)>) -> Option<ParameterAction> {
    ui.native.text(TITLES[index]).font_semibold();
    let pointer = ui.native.input().pointer;
    let height = ui.available_width().min(300.0).max(200.0);
    let mut clicked = None;
    ui.native.canvas(crate::toolkit::Sizing::FILL, height).aria_label(format!("{}备份环", TITLES[index]))
        .aria_value(format!("{} 条有效备份", slots.iter().filter(|s| s.state == 1).count()))
        .paint(|p| {
            let (width, height) = p.size();
            let center = (width * 0.5, height * 0.5);
            let radius = width.min(height) * 0.5 - 26.0;
            let theme = *p.theme();
            let n = slots.len().max(16);
            let sweep = TAU / n as f32;
            let hovered = pointer.and_then(|(x, y)| {
                let bounds = p.response().rect();
                let (x, y) = (x - bounds.x - center.0, y - bounds.y - center.1);
                let r = x.hypot(y);
                ((r - radius).abs() <= 21.0).then(|| (((y.atan2(x) + FRAC_PI_2).rem_euclid(TAU) / sweep) as usize).min(n - 1))
            });
            for i in 0..n {
                let start = i as f32 * sweep - FRAC_PI_2 + 0.02;
                let end = (i + 1) as f32 * sweep - FRAC_PI_2 - 0.02;
                let slot = slots.get(i);
                let valid = slot.is_some_and(|s| s.state == 1);
                let chosen = slot.is_some_and(|s| *selected == Some((index as u32, s.slot, if s.state == 1 { s.sequence } else { 0 })));
                let color = if chosen { theme.accent } else if valid { theme.accent.alpha(if hovered == Some(i) { 0.6 } else { 0.28 }) }
                    else if slot.is_some_and(|s| s.state == 2) { theme.warning.alpha(if hovered == Some(i) { 0.6 } else { 0.35 }) }
                    else { theme.border.alpha(0.65) };
                arc(p, center, radius, start, end, 32.0, color);
                if let Some(slot) = slot.filter(|s| s.state != 0) {
                    let text = if valid { slot.sequence.to_string() } else { String::new() };
                    let text = if text.len() > 6 { "…".to_string() } else { text };
                    let middle = (start + end) * 0.5;
                    let font = Font::mono(11.0);
                    p.text(font, (center.0 + radius * middle.cos() - p.measure(font, &text) * 0.5,
                                  center.1 + radius * middle.sin() - 7.0), &text,
                           if chosen { Color::rgb(1.0, 1.0, 1.0) } else { theme.foreground });
                    if !busy && hovered == Some(i) && p.response().clicked() {
                        clicked = Some((index as u32, slot.slot, if valid { slot.sequence } else { 0 }));
                    }
                }
            }
            let valid = slots.iter().filter(|s| s.state == 1).count();
            let invalid = slots.iter().filter(|s| s.state == 2).count();
            let center_text = if slots.is_empty() { if busy { "读取中" } else if region.written_bytes == Some(0) { "无备份" } else { "未读取" }.to_string() }
                else if valid == 0 && invalid > 0 { "备份异常".to_owned() }
                else { format!("{valid} 份") };
            let font = Font::ui(22.0);
            p.text(font, (center.0 - p.measure(font, &center_text) * 0.5, center.1 - 16.0), &center_text,
                if valid == 0 && invalid > 0 { theme.warning } else { theme.foreground });
        });
    if !slots.is_empty() {
        let occupied = slots.iter().filter(|slot| slot.state != 0).count();
        let invalid = slots.iter().filter(|slot| slot.state == 2).count();
        ui.native.text(format!("槽位 {occupied} / {} · {:.1}%", slots.len(),
            100.0 * occupied as f64 / slots.len() as f64)).text_size(12).muted();
        if invalid > 0 {
            let warning = ui.native.theme().warning;
            ui.native.text(format!("{} 份有效备份 · {invalid} 个异常槽位", occupied - invalid)).text_size(12).text_color(warning);
        }
    }
    let usage = match region.written_bytes {
        Some(written) => format!("已写入 {} · 分区 {}", bytes(written), bytes(region.capacity_bytes)),
        None => format!("分区 {}", bytes(region.capacity_bytes)),
    };
    ui.native.text(usage).text_size(12).muted();
    clicked.and_then(|key @ (region, slot, sequence)| {
        *selected = Some(key);
        (sequence != 0).then_some(ParameterAction::BackupRead { region, slot, sequence })
    })
}

fn fault_names(bits: u32) -> String {
    if bits == 0 { return "无".into(); }
    let mut names: Vec<String> = abd_core::firmware_policy::FAULTS.iter()
        .filter(|(bit, _, _)| bits & bit != 0).map(|(_, _, title)| (*title).to_owned()).collect();
    let known = abd_core::firmware_policy::FAULTS.iter().fold(0, |mask, (bit, _, _)| mask | bit);
    for bit in 0..32 { if bits & !known & (1 << bit) != 0 { names.push(format!("未识别状态（位 {bit}）")); } }
    names.join("、")
}

struct DisplayField {
    group: String,
    section: Option<String>,
    name: String,
    value: String,
}

fn field_group(ui: &mut gui::Ui, region: u32, group: &str, fields: &[DisplayField]) {
    w::Disclosure::new(group)
        .id_salt(("backup-field-group", region, group))
        .body_indent(20.0)
        .default_open(true)
        .show(ui, |ui| grouped_field_table(ui, fields));
}

fn grouped_field_table(ui: &mut gui::Ui, fields: &[DisplayField]) {
    let mut sections: Vec<_> = fields.iter().map(|field| field.section.as_deref()).collect();
    sections.sort_by_key(|section| (super::grouping::section_order(section.unwrap_or("")), *section));
    sections.dedup();
    for section in sections {
        let fields: Vec<_> = fields.iter().filter(|field| field.section.as_deref() == section).collect();
        if let Some(section) = section {
            w::Disclosure::new(section).id_salt(("backup-section", section)).body_indent(20.0).default_open(true)
                .show(ui, |ui| field_table(ui, &fields));
        } else {
            field_table(ui, &fields);
        }
    }
}

fn field_table(ui: &mut gui::Ui, fields: &[&DisplayField]) {
    let theme = ui.native.theme();
    let name_width = ((ui.available_width() - 32.0) * 0.48).clamp(100.0, 280.0);
    ui.container(Style::column().w_fill().gap(0).border(1, theme.border).rounded(6), false, |ui| {
        for (index, field) in fields.iter().enumerate() {
            let style = Style::row().w_fill().px(12).py(8).gap(16).items_start();
            ui.container(if index % 2 == 1 { style.bg(theme.muted.alpha(0.45)) } else { style }, false, |ui| {
                ui.native.text(&field.name).w(name_width);
                ui.native.text(&field.value).mono().w_fill();
            });
        }
    });
}

fn display_field(field: &BackupField, snapshot: &ParameterSnapshot) -> DisplayField {
    let bits = field.bytes.as_slice().try_into().ok().map(u32::from_le_bytes);
    let wide = field.bytes.as_slice().try_into().ok().map(u64::from_le_bytes);
    let metadata = match field.key.id {
        0x5031 => Some(("负载力矩倍频辨识", "电流上限", "A")),
        0x5032 => Some(("负载力矩倍频辨识", "扫描速度", "rad/s")),
        0x6501 => Some(("负载力矩倍频", "增益", "")),
        0x6502 => Some(("负载力矩倍频", "限幅", "N*m")),
        0x6503 => Some(("负载力矩倍频", "采样延迟", "us")),
        0x6504 => Some(("负载力矩倍频", "1 阶 cos", "N*m")),
        0x6505 => Some(("负载力矩倍频", "1 阶 sin", "N*m")),
        0x6506 => Some(("负载力矩倍频", "2 阶 cos", "N*m")),
        0x6507 => Some(("负载力矩倍频", "2 阶 sin", "N*m")),
        0x6508 => Some(("负载力矩倍频", "4 阶 cos", "N*m")),
        0x6509 => Some(("负载力矩倍频", "4 阶 sin", "N*m")),
        0x650a => Some(("负载力矩倍频", "8 阶 cos", "N*m")),
        0x650b => Some(("负载力矩倍频", "8 阶 sin", "N*m")),
        0x9101 => Some(("编码器", "电角度零位", "rad")),
        0x9102 => Some(("编码器", "电机编码器方向", "")),
        0x9103 => Some(("编码器", "输出轴编码器方向", "")),
        0x9104 => Some(("编码器", "输出轴方向已校准", "")),
        0x9105 | 0x5102 => Some(("输出轴编码器", "零位", "rad")),
        0x9106 | 0x6102 => Some(("力矩传感器", "零位", "N·m")),
        0x9107 => Some(("编码器", "电角度已校准", "")),
        0x9108 => Some(("力矩传感器", "增益系数", "")),
        0x9201 => Some(("电机", "极对数", "")),
        0x9202 => Some(("电机", "减速比", "")),
        0x9203 => Some(("电机", "相电阻", "Ω")),
        0x6202 => Some(("摩擦补偿", "库仑摩擦", "N·m")),
        0x6203 => Some(("摩擦补偿", "粘性系数", "N·m·s/rad")),
        0x6204 => Some(("摩擦补偿", "过渡速度", "rad/s")),
        0x6205 => Some(("摩擦补偿", "限幅", "N·m")),
        0x6206 => Some(("摩擦补偿", "变化率", "N·m/s")),
        0x6207 => Some(("摩擦补偿", "正向静摩擦", "N·m")),
        0x6208 => Some(("摩擦补偿", "反向静摩擦", "N·m")),
        0x6209 => Some(("摩擦补偿", "Stribeck 速度", "rad/s")),
        0x9301 | 0xa001 => Some(("运行", "启动序号", "")),
        0x9302 | 0xa002 | 0xa015 | 0xa020 => Some(("运行", "启动后时间", "s")),
        0xa016 => Some(("运行", "上电总时长", "s")),
        0xa017 => Some(("运行", "使能总时长", "s")),
        0xa018 => Some(("运行", "使能中异常重启／掉电", "次")),
        0xa019 => Some(("运行", "时长统计", "")),
        0xa025 => Some(("运行", "事件", "")),
        0xa026 => Some(("运行", "丢失日志", "条")),
        0xa027 => Some(("故障", "力矩计算原因", "")),
        0xa003 => Some(("故障", "故障", "")),
        0xa004 => Some(("故障", "警告", "")),
        0xa021 => Some(("故障", if bits.is_some_and(|bits| bits.count_ones() > 1) { "同时新增故障" } else { "新增故障" }, "")),
        0xa022 => Some(("故障", if bits.is_some_and(|bits| bits.count_ones() > 1) { "同时解除故障" } else { "解除故障" }, "")),
        0xa023 => Some(("故障", if bits.is_some_and(|bits| bits.count_ones() > 1) { "同时新增警告" } else { "新增警告" }, "")),
        0xa024 => Some(("故障", if bits.is_some_and(|bits| bits.count_ones() > 1) { "同时解除警告" } else { "解除警告" }, "")),
        _ => None,
    };
    let (group, name, unit) = if let Some((group, name, unit)) = metadata {
        (group.to_owned(), name.to_owned(), unit.to_owned())
    } else if let Some(parameter) = snapshot.entries.iter().find(|p| p.key == field.key) {
        let group = if parameter.group == "调制" { "调制器" } else { &parameter.group };
        (group.to_owned(), parameter.name.clone(), abd_core::units::display_label(&parameter.unit).replace("N*m", "N·m"))
    } else {
        ("其他".into(), format!("扩展字段 {} · {}", field.key.id, field.key.instance), String::new())
    };
    let unit = abd_core::units::display_label(&unit).replace("N*m", "N·m").replace("N·m*s", "N·m·s");
    let mut value = match (field.kind, bits) {
        (0, _) if field.bytes.is_empty() => "默认值".into(),
        (1, Some(bits)) if matches!(field.key.id, 0x9102 | 0x9103) => {
            let direction = f32::from_bits(bits);
            if direction == 1.0 { "同向" } else if direction == -1.0 { "异向" } else { "未知" }.into()
        }
        (1, Some(bits)) if f32::from_bits(bits).is_finite() => {
            let value = f32::from_bits(bits);
            let rounded = value.round();
            format!("{}", if (value - rounded).abs() <= value.abs() * 2.0 * f32::EPSILON { rounded } else { value })
        }
        (2, Some(0)) => "关闭".into(), (2, Some(1)) => "开启".into(),
        (3, Some(bits)) if matches!(field.key.id, 0xa003 | 0xa004 | 0xa021..=0xa024) => fault_names(bits),
        (3, Some(bits)) if field.key.id == 0xa019 => if bits == 0 { "完整".into() } else { format!("有统计缺口（{bits} 次）") },
        (3, Some(bits)) if field.key.id == 0xa025 => match bits {
            1 => "启动", 2 => "使能准备", 3 => "使能", 4 => "失能", 5 => "故障／警告变化",
            6 => "时长保存", 7 => "使能中断后恢复", 8 => "日志队列溢出", _ => "未知事件",
        }.into(),
        (3, Some(bits)) if field.key.id == 0xa027 => [
            (1, "尚未收到有效力矩数据"), (2, "力矩数值非有限"),
            (4, "力矩采样时间间隔无效"), (8, "电机编码器速度不可用"),
            (16, "输出轴编码器速度不可用"), (32, "倍频补偿计算未通过数值检查"),
            (64, "力矩滤波计算未通过数值检查"), (128, "力矩反馈计算未通过数值检查"),
            (256, "力矩电流转换失败"), (512, "负载力矩扰动观测器计算失败"),
        ].iter().filter(|(mask, _)| bits & mask != 0).map(|(_, name)| *name).collect::<Vec<_>>().join("；"),
        (3, Some(bits)) if matches!(field.key.id, 0xa002 | 0x9302) => format!("{:.3}", bits as f64 / 1_000_000.0),
        (3, Some(bits)) => bits.to_string(),
        (4, _) if wide.is_some() => {
            let value = wide.unwrap();
            if field.key.id == 0xa020 {
                format!("{}.{:06}", value / 1_000_000, value % 1_000_000)
                    .trim_end_matches('0').trim_end_matches('.').to_owned()
            } else if matches!(field.key.id, 0xa016 | 0xa017) {
                (value / 1_000_000).to_string()
            } else { value.to_string() }
        }
        _ => format!("未知格式 · {} 字节", field.bytes.len()),
    };
    if !unit.is_empty() && value.parse::<f64>().is_ok() {
        value.push(' ');
        value.push_str(&unit);
    }
    let (group, section) = super::grouping::path(field.key.id, &group);
    DisplayField { group: group.to_owned(), section: section.map(str::to_owned), name, value }
}


