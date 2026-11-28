use crate::app::simulation::{Component, Simulation};
use eframe::egui;
use rtsim::{ControlMode, Excitation, Fidelity};

fn value(ui: &mut egui::Ui, label: &str, value: &mut f64, unit: &str, speed: f64) {
    ui.horizontal(|ui| {
        ui.add_sized([110.0, 24.0], egui::Label::new(label));
        ui.add(egui::DragValue::new(value).speed(speed).max_decimals(9));
        ui.label(egui::RichText::new(unit).size(11.0));
    });
}
fn integer(ui: &mut egui::Ui, label: &str, value: &mut u32, min: u32, max: u32) {
    ui.horizontal(|ui| {
        ui.add_sized([110.0, 24.0], egui::Label::new(label));
        ui.add(egui::DragValue::new(value).range(min..=max));
    });
}
fn scaled(ui: &mut egui::Ui, label: &str, target: &mut f64, scale: f64, unit: &str, speed: f64) {
    let mut display = *target * scale;
    let before = display;
    value(ui, label, &mut display, unit, speed);
    if display != before {
        *target = display / scale;
    }
}
pub(super) fn draw(ui: &mut egui::Ui, sim: &mut Simulation) {
    egui::CollapsingHeader::new("试验工况")
        .default_open(true)
        .show(ui, |ui| {
            let speed_enabled = sim
                .config
                .firmware
                .as_ref()
                .is_some_and(|f| f.speed_enabled());
            let c = &mut sim.config.control;
            let e = &mut sim.config.experiment;
            let before = c.mode;
            ui.horizontal(|ui| {
                ui.label("指令模式");
                egui::ComboBox::from_id_salt("sim-mode")
                    .selected_text(match c.mode {
                        ControlMode::Current => "电流",
                        ControlMode::Speed => "速度",
                        ControlMode::Position => "位置",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.mode, ControlMode::Current, "电流");
                        if speed_enabled {
                            ui.selectable_value(&mut c.mode, ControlMode::Speed, "速度");
                        }
                    });
            });
            if before != c.mode {
                e.amplitude = if c.mode == ControlMode::Current {
                    2.0
                } else {
                    60.0
                };
            }
            ui.horizontal(|ui| {
                ui.label("激励信号");
                egui::ComboBox::from_id_salt("sim-excitation")
                    .selected_text(match e.excitation {
                        Excitation::Step => "阶跃",
                        Excitation::Sine => "正弦",
                        Excitation::Sweep => "线性扫频",
                    })
                    .show_ui(ui, |ui| {
                        for (v, label) in [
                            (Excitation::Step, "阶跃"),
                            (Excitation::Sine, "正弦"),
                            (Excitation::Sweep, "线性扫频"),
                        ] {
                            ui.selectable_value(&mut e.excitation, v, label);
                        }
                    });
            });
            value(
                ui,
                "指令幅值",
                &mut e.amplitude,
                if c.mode == ControlMode::Current {
                    "A"
                } else {
                    "输出 rpm"
                },
                0.1,
            );
            value(ui, "开始时间", &mut e.start_time, "s", 0.01);
            if e.excitation != Excitation::Step {
                value(ui, "信号频率", &mut e.frequency, "Hz", 0.1);
                if e.excitation == Excitation::Sweep {
                    value(ui, "扫频终止", &mut e.sweep_end_hz, "Hz", 0.1);
                }
            }
            value(ui, "负载阶跃", &mut e.load_nm, "N·m", 0.1);
            value(ui, "负载施加时间", &mut e.load_time, "s", 0.01);
            value(ui, "仿真时长", &mut e.duration, "s", 0.1);
        });
    ui.separator();
    ui.label(egui::RichText::new(sim.selected.label()).strong());
    ui.push_id(sim.selected as u8, |ui| match sim.selected {
        Component::Controller => controller(ui, sim),
        Component::Inverter => {
            let mut fidelity = sim.config.inverter.fidelity;
            ui.horizontal(|ui| {
                ui.selectable_value(&mut fidelity, Fidelity::Average, "平均模型")
                    .on_hover_text("观察控制与机械响应；使用理想直流电源，损耗仅包含导通损耗。");
                ui.selectable_value(&mut fidelity, Fidelity::Switching, "开关模型")
                    .on_hover_text(
                        "观察 PWM、死区与电流纹波；使用理想直流电源，损耗仅包含导通损耗。",
                    );
            });
            if fidelity != sim.config.inverter.fidelity {
                sim.set_fidelity(fidelity);
            }
            if sim.config.firmware.is_some() {
                ui.label(format!("PWM：{:.1} Hz", 1.0 / sim.config.pwm_period()))
                    .on_hover_text("来自工程固件配置");
                ui.label(format!(
                    "调制：{}",
                    if sim.config.inverter.modulation == rtsim::Modulation::Spwm {
                        "SPWM"
                    } else {
                        "SVPWM"
                    }
                ))
                .on_hover_text("来自工程固件配置");
            } else {
                ui.label("PWM：待构建")
                    .on_hover_text("频率和调制方式从工程固件读取");
            }
            let i = &mut sim.config.inverter;
            value(ui, "直流电源", &mut i.bus_voltage, "V", 0.1);
            value(ui, "实际死区", &mut i.deadtime_ns, "ns", 10.0);
            scaled(ui, "导通电阻", &mut i.on_resistance, 1000.0, "mΩ", 0.1);
            value(ui, "二极管压降", &mut i.diode_drop, "V", 0.01);
            integer(
                ui,
                "PWM 更新延迟",
                &mut sim.config.control.pwm_delay_cycles,
                0,
                10,
            );
        }
        Component::Motor => {
            let m = &mut sim.config.motor;
            integer(ui, "极对数", &mut m.pole_pairs, 1, 100);
            value(ui, "相电阻 Rs", &mut m.resistance, "Ω", 0.001);
            scaled(ui, "电感 Ld", &mut m.ld, 1000.0, "mH", 0.001);
            scaled(ui, "电感 Lq", &mut m.lq, 1000.0, "mH", 0.001);
            value(ui, "永磁磁链", &mut m.flux, "Wb", 0.0001);
            value(ui, "转子惯量", &mut m.inertia, "kg·m²", 0.000001);
            value(ui, "电机黏性阻尼", &mut m.damping, "N·m·s/rad", 0.00001);
        }
        Component::Gear => {
            let g = &mut sim.config.gear;
            value(ui, "减速比", &mut g.ratio, "", 0.1);
            scaled(ui, "传动效率", &mut g.efficiency, 100.0, "%", 0.1);
            ui.checkbox(&mut g.elastic, "弹性传动（双惯量）");
            if g.elastic {
                value(ui, "扭转刚度", &mut g.stiffness, "N·m/rad", 1.0);
                value(ui, "传动阻尼", &mut g.damping, "N·m·s/rad", 0.01);
                scaled(
                    ui,
                    "输出端总回差",
                    &mut g.backlash_rad,
                    180.0 / std::f64::consts::PI * 60.0,
                    "arcmin",
                    0.1,
                );
            }
        }
        Component::Load => {
            let g = &mut sim.config.gear;
            value(ui, "负载惯量", &mut g.load_inertia, "kg·m²", 0.0001);
            value(ui, "负载黏性阻尼", &mut g.load_damping, "N·m·s/rad", 0.001);
            value(ui, "库仑摩擦", &mut g.friction, "N·m", 0.01);
            value(ui, "重力矩幅值", &mut g.gravity_nm, "N·m", 0.1);
        }
    });
    ui.separator();
    egui::CollapsingHeader::new("传感器与初始状态").show(ui, |ui| {
        let e = &mut sim.config.experiment;
        ui.checkbox(&mut e.prealigned, "初始电角度已校准")
            .on_hover_text("使用理想零位；关闭后执行工程启用的校准，完成后使能。");
        ui.checkbox(&mut e.motor_encoder_valid, "电机编码器反馈有效");
        ui.checkbox(&mut e.output_encoder_valid, "输出编码器反馈有效");
        value(ui, "电机温度输入", &mut e.motor_temperature, "°C", 0.1);
        value(ui, "逆变器温度输入", &mut e.inverter_temperature, "°C", 0.1);
        value(ui, "强制电角度", &mut e.forced_angle_rad, "rad", 0.01);
    });
    egui::CollapsingHeader::new("计算与记录").show(ui, |ui| {
        integer(
            ui,
            "每 PWM 积分步",
            &mut sim.config.experiment.substeps,
            4,
            4096,
        );
        integer(
            ui,
            "每 N 步记录",
            &mut sim.config.experiment.sample_every,
            1,
            4096,
        );
        ui.label(format!("积分步长 {:.3} μs", sim.config.dt() * 1e6));
        ui.label(format!(
            "记录频率 {:.1} kHz",
            sim.config.sample_hz() / 1000.0
        ));
        ui.label(format!(
            "记录 {:.1} MB/s",
            sim.config.sample_hz() * ((rtsim::CHANNELS.len() + 1) * 8) as f64 / 1e6
        ))
        .on_hover_text("每秒仿真时间的原始数据量；全部采样写入磁盘；内存缓存最近 200000 点，全览和缩放按需读取完整记录。");
        if let Some(path) = &sim.path {
            ui.label("记录文件")
                .on_hover_text(path.display().to_string());
        }
    });
    if let Err(error) = sim.config.validate() {
        ui.colored_label(crate::theme::warn(ui.ctx()), error);
    }
}
fn controller(ui: &mut egui::Ui, sim: &Simulation) {
    let Some(fw) = &sim.config.firmware else {
        ui.label("待构建")
            .on_hover_text("运行时自动生成当前工程的控制链");
        return;
    };
    let c = &fw.parameters["config"];
    ui.label(format!(
        "电流环周期 {:.1} μs",
        c["sample_period_us"].as_f64().unwrap_or(0.0)
            * c["current_divider"].as_f64().unwrap_or(1.0)
    ));
    ui.label(format!(
        "Kp d/q：{} / {}",
        c["current"]["kp_d"], c["current"]["kp_q"]
    ));
    ui.label(format!("Ki：{}", c["current"]["ki"]));
    ui.label(format!("电流限幅 {} A", c["current"]["current_limit_a"]));
    ui.label(format!(
        "速度环：{}",
        if fw.speed_enabled() {
            "已启用"
        } else {
            "未启用"
        }
    ));
    ui.label(format!(
        "电角度来源：{}",
        if c["angle_source"] == 1 {
            "电机编码器"
        } else {
            "强制角度"
        }
    ));
    ui.label(format!(
        "保护位 0x{:08X}",
        c["fault_enabled_mask"].as_u64().unwrap_or(0)
    ));
}
