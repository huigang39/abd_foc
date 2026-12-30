use serde_json::{Value, json};

pub const SCHEMA_RTSCOPE_V1: &str = "rtscope-profile/v1";

pub fn safe_stem_name(raw_name: &str) -> String {
    let trimmed = raw_name.trim();
    let cleaned: String = trimmed
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "project".to_owned()
    } else {
        cleaned
    }
}

pub fn build_rtscope_profile(project: &Value) -> Value {
    let name = project["name"].as_str().unwrap_or("untitled");

    let axis_groups = json!({
        "current": { "title": "电流 (A)" },
        "velocity": { "title": "速度 (rad/s)" },
        "rpm": { "title": "速度 (rpm)" },
        "angle": { "title": "角度 (rad)" },
        "torque": { "title": "力矩 (N·m)" },
        "voltage": { "title": "母线电压 (V)" },
        "power": { "title": "功率 (W)" },
        "temp": { "title": "温度 (°C)" },
        "percent": { "title": "进度 (%)" }
    });

    let channels = vec![
        json!({ "id": "output_position_rad", "label": "Tx 输出轴位置", "group": "TxPDO · 输出轴", "unit": "rad", "axisGroup": "angle", "color": "#8B5CF6", "defaultVisible": false, "dashed": false }),
        json!({ "id": "output_velocity_rad_s", "label": "Tx 输出轴速度", "group": "TxPDO · 输出轴", "unit": "rad/s", "axisGroup": "velocity", "color": "#10B981", "defaultVisible": false, "dashed": false }),
        json!({ "id": "load_torque_nm", "label": "Tx 负载力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#EF4444", "defaultVisible": false, "dashed": false }),
        json!({ "id": "em_torque_nm", "label": "Tx 电磁力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#D946EF", "defaultVisible": false, "dashed": false }),
        json!({ "id": "motor_position_rad", "label": "Tx 电机轴位置", "group": "TxPDO · 电机轴", "unit": "rad", "axisGroup": "angle", "color": "#EC4899", "defaultVisible": false, "dashed": false }),
        json!({ "id": "motor_velocity_rpm", "label": "Tx 电机轴速度", "group": "TxPDO · 电机轴", "unit": "rpm", "axisGroup": "rpm", "color": "#14B8A6", "defaultVisible": false, "dashed": false }),
        json!({ "id": "electrical_angle_rad", "label": "Tx 电角度", "group": "TxPDO · 电机轴", "unit": "rad", "axisGroup": "angle", "color": "#F97316", "defaultVisible": false, "dashed": false }),
        json!({ "id": "id_a", "label": "Tx d 轴电流", "group": "TxPDO · 电流电压", "unit": "A", "axisGroup": "current", "color": "#6366F1", "defaultVisible": false, "dashed": false }),
        json!({ "id": "iq_a", "label": "Tx q 轴电流", "group": "TxPDO · 电流电压", "unit": "A", "axisGroup": "current", "color": "#0EA5E9", "defaultVisible": false, "dashed": false }),
        json!({ "id": "bus_voltage_v", "label": "Tx 母线电压", "group": "TxPDO · 电流电压", "unit": "V", "axisGroup": "voltage", "color": "#EAB308", "defaultVisible": false, "dashed": false }),
        json!({ "id": "input_power_w", "label": "Tx 输入功率", "group": "TxPDO · 功率", "unit": "W", "axisGroup": "power", "color": "#F59E0B", "defaultVisible": false, "dashed": false }),
        json!({ "id": "output_power_w", "label": "Tx 输出功率", "group": "TxPDO · 功率", "unit": "W", "axisGroup": "power", "color": "#22C55E", "defaultVisible": false, "dashed": false }),
        json!({ "id": "loss_power_w", "label": "Tx 损耗功率", "group": "TxPDO · 功率", "unit": "W", "axisGroup": "power", "color": "#EF4444", "defaultVisible": false, "dashed": false }),
        json!({ "id": "inverter_temp_c", "label": "Tx 驱动板温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#94A3B8", "defaultVisible": false, "dashed": false }),
        json!({ "id": "motor_temp_c", "label": "Tx 电机温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#FB7185", "defaultVisible": false, "dashed": false }),
        json!({ "id": "rx_output_position_rad", "label": "Rx 输出轴位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#A78BFA", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_output_velocity_rad_s", "label": "Rx 输出轴速度", "group": "RxPDO · 实际接收", "unit": "rad/s", "axisGroup": "velocity", "color": "#34D399", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_torque_nm", "label": "Rx 输出轴力矩", "group": "RxPDO · 实际接收", "unit": "N·m", "axisGroup": "torque", "color": "#F97316", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_motor_position_rad", "label": "Rx 电机轴位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#F472B6", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_motor_velocity_rpm", "label": "Rx 电机轴速度", "group": "RxPDO · 实际接收", "unit": "rpm", "axisGroup": "rpm", "color": "#2DD4BF", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_iq_a", "label": "Rx q 轴电流", "group": "RxPDO · 实际接收", "unit": "A", "axisGroup": "current", "color": "#F59E0B", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_id_a", "label": "Rx d 轴电流", "group": "RxPDO · 实际接收", "unit": "A", "axisGroup": "current", "color": "#818CF8", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_output_position_rad", "label": "下发 输出轴位置", "group": "工作台 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#C084FC", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_output_velocity_rad_s", "label": "下发 输出轴速度", "group": "工作台 · 下发指令", "unit": "rad/s", "axisGroup": "velocity", "color": "#6EE7B7", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_torque_nm", "label": "下发 输出轴力矩", "group": "工作台 · 下发指令", "unit": "N·m", "axisGroup": "torque", "color": "#FB923C", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_motor_position_rad", "label": "下发 电机轴位置", "group": "工作台 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#F9A8D4", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_motor_velocity_rpm", "label": "下发 电机轴速度", "group": "工作台 · 下发指令", "unit": "rpm", "axisGroup": "rpm", "color": "#5EEAD4", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_iq_a", "label": "下发 q 轴电流", "group": "工作台 · 下发指令", "unit": "A", "axisGroup": "current", "color": "#38BDF8", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_id_a", "label": "下发 d 轴电流", "group": "工作台 · 下发指令", "unit": "A", "axisGroup": "current", "color": "#A5B4FC", "defaultVisible": false, "dashed": true }),
        json!({ "id": "feedback_mode", "label": "控制模式", "unit": "", "hidden": true }),
        json!({ "id": "statusword", "label": "状态字", "unit": "", "hidden": true }),
        json!({ "id": "error_code", "label": "故障码", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits", "label": "故障字 · 执行器", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_1", "label": "故障字 · 驱动板", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_2", "label": "故障字 · 软件", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_3", "label": "故障字 · 校准 · 编码器", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_4", "label": "故障字 · 校准 · 力矩传感器", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_5", "label": "故障字 · 校准 · 摩擦与齿槽", "unit": "", "hidden": true }),
        json!({ "id": "calibration_progress", "label": "校准进度", "unit": "%", "axisGroup": "percent", "hidden": true }),
        json!({ "id": "pending_calibration_confirm", "label": "待确认校准结果", "unit": "", "hidden": true }),
        json!({ "id": "completed_calibrations", "label": "已校准掩码", "unit": "", "hidden": true }),
        json!({ "id": "rx_mode", "label": "Rx 控制模式", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_controlword", "label": "Rx 控制字", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_torque_kt", "label": "Rx 力矩环 Kt", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_torque_ks", "label": "Rx 力矩环 Ks", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_torque_kv", "label": "Rx 力矩环 Kv", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_torque_limit", "label": "Rx 力矩限幅", "unit": "N·m", "axisGroup": "torque", "hidden": true, "dashed": true }),
        json!({ "id": "rx_pd_kp", "label": "Rx PD 环 Kp", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_pd_kd", "label": "Rx PD 环 Kd", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_velocity_kp", "label": "Rx 速度环 Kp", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_velocity_ki", "label": "Rx 速度环 Ki", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_position_kp", "label": "Rx 位置环 Kp", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "cmd_mode", "label": "下发控制模式", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "cmd_controlword", "label": "下发控制字", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "torque_kt", "label": "下发 力矩环 Kt", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "torque_ks", "label": "下发 力矩环 Ks", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "torque_kv", "label": "下发 力矩环 Kv", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "torque_limit", "label": "下发 力矩限幅", "unit": "N·m", "axisGroup": "torque", "hidden": true, "dashed": true }),
        json!({ "id": "pd_kp", "label": "下发 PD 环 Kp", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "pd_kd", "label": "下发 PD 环 Kd", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "velocity_kp", "label": "下发 速度环 Kp", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "velocity_ki", "label": "下发 速度环 Ki", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "position_kp", "label": "下发 位置环 Kp", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "controlword", "label": "控制字", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "mode", "label": "控制模式", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "target", "label": "目标给定", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "velocity_ff", "label": "前馈速度", "unit": "rad/s", "hidden": true, "dashed": true }),
        json!({ "id": "torque_ff", "label": "前馈电流", "unit": "A", "hidden": true, "dashed": true }),
        json!({ "id": "cal_command", "label": "校准指令", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "cal_confirm", "label": "校准确认字", "unit": "", "hidden": true, "dashed": true }),
    ];

    let live = |id: &str, label: &str, channels: &[&str], seconds: f64| {
        json!({
            "id": format!("live-{id}"),
            "title": format!("{label} · 实时观测"),
            "kind": "time",
            "openOnDemand": true,
            "removable": true,
            "channels": channels,
            "windowSeconds": seconds,
            "scaleMode": "dual"
        })
    };
    let preset_tabs = vec![
        json!({
            "id": "main",
            "title": "实时示波器",
            "kind": "time",
            "removable": false,
            "windowSeconds": 2.0,
            "scaleMode": "dual",
            "trigger": { "mode": "auto", "channel": "iq_a", "edge": "rising", "level": 0.0 }
        }),
        json!({
            "id": "fft",
            "title": "FFT 频谱",
            "kind": "fft",
            "removable": false
        }),
        live(
            "electrical_zero",
            "电角度零位校准",
            &["electrical_angle_rad"],
            4.0,
        ),
        live(
            "encoder_joint",
            "编码器校准",
            &["motor_position_rad", "output_position_rad"],
            5.0,
        ),
        live(
            "friction_id",
            "摩擦与齿槽辨识",
            &[
                "iq_a",
                "output_velocity_rad_s",
                "id_a",
                "motor_temp_c",
                "inverter_temp_c",
            ],
            5.0,
        ),
        live(
            "harmonic_reducer_torque_ripple",
            "谐波减速机力矩倍频辨识",
            &[
                "motor_position_rad",
                "output_position_rad",
                "load_torque_nm",
            ],
            4.0,
        ),
        live(
            "load_torque_zero",
            "力矩传感器零位校准",
            &["load_torque_nm", "output_position_rad"],
            3.0,
        ),
    ];

    let models = vec![
        json!({
            "id": "model-friction_id",
            "tabTitle": "摩擦特性拟合曲线",
            "xLabel": "输出轴角速度 (rad/s)",
            "yLabel": "空载电流 Iq (A)",
            "xDomain": [-12.0, 12.0, 121],
            "parameters": {
                "ic_pos": { "paramKey": "cal.friction_coulomb_pos_a", "default": 0.18 },
                "ic_neg": { "paramKey": "cal.friction_coulomb_neg_a", "default": -0.18 },
                "viscous": { "paramKey": "cal.friction_viscous_a_per_rad_s", "default": 0.025 },
                "stribeck_a": { "paramKey": "cal.friction_stribeck_a", "default": 0.06 },
                "stribeck_w": { "paramKey": "cal.friction_stribeck_vel_rad_s", "default": 0.35 }
            },
            "series": [
                {
                    "id": "friction.measured",
                    "label": "实测空载电流散点 (A)",
                    "color": "#0EA5E9",
                    "style": "scatter",
                    "source": "measured_scatter"
                },
                {
                    "id": "friction.fitted",
                    "label": "稳态摩擦拟合曲线 (A)",
                    "color": "#EF4444",
                    "style": "line",
                    "expr": "if(abs(x) < 0.0001, 0.0, if(x > 0.0, ic_pos + stribeck_a * exp(-x / max(stribeck_w, 0.05)) + viscous * x, ic_neg - stribeck_a * exp(x / max(stribeck_w, 0.05)) + viscous * x))"
                }
            ]
        }),
        json!({
            "id": "model-encoder_joint",
            "tabTitle": "编码器非线性补偿曲线",
            "xLabel": "机械角位置 (rad)",
            "yLabel": "非线性角度补偿 (mrad)",
            "xDomain": [0.0, std::f64::consts::TAU, 129],
            "parameters": {
                "e0": { "paramKey": "cal.electrical_zero_rad", "default": 0.0 },
                "amp1": { "paramKey": "cal.encoder_ecc_mrad", "default": 1.85 },
                "amp2": { "paramKey": "cal.encoder_harm2_mrad", "default": 0.42 }
            },
            "series": [
                {
                    "id": "enc.measured",
                    "label": "实测角误差散点 (mrad)",
                    "color": "#0EA5E9",
                    "style": "scatter",
                    "source": "measured_scatter"
                },
                {
                    "id": "enc.comp",
                    "label": "偏心谐波补偿表 (mrad)",
                    "color": "#10B981",
                    "style": "line",
                    "expr": "amp1 * sin(x + e0) + amp2 * sin(2.0 * x - 0.35) + 0.15 * cos(4.0 * x)"
                }
            ]
        }),
        json!({
            "id": "model-harmonic_reducer_torque_ripple",
            "tabTitle": "谐波减速机力矩倍频辨识",
            "xLabel": "各轴角度 (rad)",
            "yLabel": "力矩 (N·m)",
            "xDomain": [0.0, std::f64::consts::TAU, 721],
            "parameters": {
                "c1":  { "paramKey": "sdo.E302", "default": 0.0 },
                "s1":  { "paramKey": "sdo.E303", "default": 0.0 },
                "c2":  { "paramKey": "sdo.E304", "default": 0.0 },
                "s2":  { "paramKey": "sdo.E305", "default": 0.0 },
                "c4":  { "paramKey": "sdo.E306", "default": 0.0 },
                "s4":  { "paramKey": "sdo.E307", "default": 0.0 },
                "c8":  { "paramKey": "sdo.E308", "default": 0.0 },
                "s8":  { "paramKey": "sdo.E309", "default": 0.0 },
                "c20": { "paramKey": "sdo.E30A", "default": 0.0 },
                "s20": { "paramKey": "sdo.E30B", "default": 0.0 },
                "oc":  { "paramKey": "sdo.E30C", "default": 0.0 },
                "os":  { "paramKey": "sdo.E30D", "default": 0.0 }
            },
            "series": [
                {
                    "id": "harmonic_reducer_torque_ripple.fitted",
                    "label": "电机轴 1, 2, 4, 8, 20 阶",
                    "color": "#2D8AF5",
                    "style": "line",
                    "expr": "c1*cos(x)+s1*sin(x)+c2*cos(2*x)+s2*sin(2*x)+c4*cos(4*x)+s4*sin(4*x)+c8*cos(8*x)+s8*sin(8*x)+c20*cos(20*x)+s20*sin(20*x)"
                },
                {
                    "id": "harmonic_reducer_torque_ripple.output",
                    "label": "输出轴 2 阶",
                    "color": "#F47D30",
                    "style": "line",
                    "expr": "oc*cos(2*x)+os*sin(2*x)"
                }
            ]
        }),
        json!({
            "id": "model-electrical_zero",
            "tabTitle": "电角度零位锁定特性",
            "xLabel": "采样相位角 (rad)",
            "yLabel": "电角度偏差 (rad)",
            "xDomain": [-std::f64::consts::PI, std::f64::consts::PI, 97],
            "parameters": {
                "zero": { "paramKey": "cal.electrical_zero_rad", "default": 0.0 }
            },
            "series": [
                {
                    "id": "ezero.measured",
                    "label": "定位电流采样点 (rad)",
                    "color": "#0EA5E9",
                    "style": "scatter",
                    "source": "measured_scatter"
                },
                {
                    "id": "ezero.lock",
                    "label": "锁定电角度相位曲线 (rad)",
                    "color": "#F59E0B",
                    "style": "line",
                    "expr": "0.28 * sin(x - zero)"
                }
            ]
        }),
        json!({
            "id": "model-output_zero",
            "tabTitle": "输出轴标零前后对比",
            "xLabel": "采样时间 (s)",
            "yLabel": "输出轴位置 (rad)",
            "xDomain": [0.0, 1.0, 81],
            "parameters": {
                "offset": { "paramKey": "cal.output_zero_rad", "default": 0.0 }
            },
            "series": [
                {
                    "id": "zero.before",
                    "label": "标零前原始读数",
                    "color": "#94A3B8",
                    "style": "line",
                    "dashed": true,
                    "expr": "offset"
                },
                {
                    "id": "zero.after",
                    "label": "标零后净输出",
                    "color": "#10B981",
                    "style": "line",
                    "expr": "if(x < 0.45, offset, offset * exp(-(x - 0.45) * 18.0))"
                }
            ]
        }),
        json!({
            "id": "model-load_torque_zero",
            "tabTitle": "力矩传感器零位校准收敛特性",
            "xLabel": "采样时间 (s)",
            "yLabel": "负载力矩 (N·m)",
            "xDomain": [0.0, 1.0, 81],
            "parameters": {
                "offset": { "paramKey": "cal.load_torque_zero_nm", "default": 0.0 }
            },
            "series": [
                {
                    "id": "tzero.before",
                    "label": "校准前零点漂移",
                    "color": "#94A3B8",
                    "style": "line",
                    "dashed": true,
                    "expr": "offset"
                },
                {
                    "id": "tzero.after",
                    "label": "校准后净力矩",
                    "color": "#10B981",
                    "style": "line",
                    "expr": "if(x < 0.45, offset, offset * exp(-(x - 0.45) * 18.0))"
                }
            ]
        }),
    ];

    json!({
        "schema": SCHEMA_RTSCOPE_V1,
        "name": name,
        "axisGroups": axis_groups,
        "channels": channels,
        "presetTabs": preset_tabs,
        "models": models,
        "custom": {
            "channels": [],
            "presetTabs": [],
            "models": []
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_channel_labels_prefix_tx_rx_and_host_commands_consistently() {
        let profile = build_rtscope_profile(&json!({ "name": "test" }));
        let channels = profile["channels"].as_array().unwrap();
        let label_of = |id: &str| {
            channels
                .iter()
                .find(|c| c["id"] == id)
                .and_then(|c| c["label"].as_str())
                .unwrap()
        };

        for ch in channels {
            let id = ch["id"].as_str().unwrap();
            if ch["hidden"] == true {
                let expected_dashed = rt_shared::contracts::is_default_dashed_channel(
                    id,
                    ch["group"].as_str(),
                    ch["label"].as_str(),
                );
                assert_eq!(
                    ch["dashed"].as_bool().unwrap_or(false),
                    expected_dashed,
                    "hidden channel {id}"
                );
                continue;
            }
            let label = ch["label"].as_str().unwrap();
            let group = ch["group"].as_str().unwrap();
            if group.starts_with("TxPDO") {
                assert!(label.starts_with("Tx "), "{label}");
                assert_eq!(ch["dashed"], false, "Tx channel {id} must be solid");
            } else if group.starts_with("RxPDO") {
                assert!(label.starts_with("Rx "), "{label}");
                assert!(!label.contains("目标"), "{label}");
                assert_eq!(ch["dashed"], true, "Rx channel {id} must be dashed");
            } else if group.starts_with("工作台") {
                assert!(label.starts_with("下发 "), "{label}");
                assert!(!label.contains("目标"), "{label}");
                assert_eq!(ch["dashed"], true, "host cmd channel {id} must be dashed");
            }
        }

        assert_eq!(label_of("output_velocity_rad_s"), "Tx 输出轴速度");
        assert_eq!(label_of("iq_a"), "Tx q 轴电流");
        assert_eq!(label_of("rx_output_velocity_rad_s"), "Rx 输出轴速度");
        assert_eq!(label_of("cmd_output_velocity_rad_s"), "下发 输出轴速度");
    }
}
