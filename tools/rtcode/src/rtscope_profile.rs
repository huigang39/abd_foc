use serde_json::{Value, json};
use std::path::{Path, PathBuf};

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

/// Builds a domain-agnostic `rtscope-profile/v1` (`<NAME>.rtscope.json`) descriptor
/// containing dual-axis groups, channel visual metadata, preset tabs/triggers,
/// and safe mathematical expression (`expr`) curve models.
pub fn build_rtscope_profile(project: &Value) -> Value {
    let name = project["name"].as_str().unwrap_or("untitled");

    let axis_groups = json!({
        "current": { "title": "电流 (A)" },
        "speed": { "title": "速度 (rad/s)" },
        "rpm": { "title": "速度 (rpm)" },
        "angle": { "title": "角度 (rad)" },
        "torque": { "title": "力矩 (N·m)" },
        "voltage": { "title": "母线电压 (V)" },
        "temp": { "title": "温度 (°C)" },
        "percent": { "title": "进度 (%)" }
    });

    let has_torque_sensor =
        project["instances"]["hw-drivers"]["parameters"]["torqueCapability"].as_str()
            == Some("present");

    let mut channels = vec![
        // TxPDO · 输出轴
        json!({ "id": "output_position_rad", "label": "输出轴位置", "group": "TxPDO · 输出轴", "unit": "rad", "axisGroup": "angle", "color": "#8B5CF6", "defaultVisible": false, "dashed": false }),
        json!({ "id": "output_speed_rad_s", "label": "输出轴速度", "group": "TxPDO · 输出轴", "unit": "rad/s", "axisGroup": "speed", "color": "#10B981", "defaultVisible": true, "dashed": false }),
    ];
    if has_torque_sensor {
        channels.push(json!({ "id": "load_torque_nm", "label": "负载力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#EF4444", "defaultVisible": false, "dashed": false }));
    }
    channels.extend([
        // TxPDO · 电机轴
        json!({ "id": "motor_position_rad", "label": "电机轴位置", "group": "TxPDO · 电机轴", "unit": "rad", "axisGroup": "angle", "color": "#EC4899", "defaultVisible": false, "dashed": false }),
        json!({ "id": "motor_speed_rpm", "label": "电机轴速度", "group": "TxPDO · 电机轴", "unit": "rpm", "axisGroup": "rpm", "color": "#14B8A6", "defaultVisible": false, "dashed": false }),
        json!({ "id": "electrical_angle_rad", "label": "电角度", "group": "TxPDO · 电机轴", "unit": "rad", "axisGroup": "angle", "color": "#F97316", "defaultVisible": false, "dashed": false }),
        json!({ "id": "em_torque_nm", "label": "电磁力矩", "group": "TxPDO · 电机轴", "unit": "N·m", "axisGroup": "torque", "color": "#D946EF", "defaultVisible": false, "dashed": true }),
        // TxPDO · 电流电压
        json!({ "id": "iq_a", "label": "q 轴电流", "group": "TxPDO · 电流电压", "unit": "A", "axisGroup": "current", "color": "#0EA5E9", "defaultVisible": true, "dashed": false }),
        json!({ "id": "bus_voltage_v", "label": "母线电压", "group": "TxPDO · 电流电压", "unit": "V", "axisGroup": "voltage", "color": "#EAB308", "defaultVisible": false, "dashed": false }),
        // TxPDO · 温度
        json!({ "id": "inverter_temp_c", "label": "驱动板温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#94A3B8", "defaultVisible": false, "dashed": false }),
        json!({ "id": "motor_temp_c", "label": "电机温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#FB7185", "defaultVisible": false, "dashed": false }),
        // RxPDO (MCU 实际接收)
        json!({ "id": "rx_output_position_rad", "label": "Rx 输出轴目标位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#A78BFA", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_output_speed_rad_s", "label": "Rx 输出轴目标速度", "group": "RxPDO · 实际接收", "unit": "rad/s", "axisGroup": "speed", "color": "#34D399", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_motor_position_rad", "label": "Rx 电机轴目标位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#F472B6", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_motor_speed_rpm", "label": "Rx 电机轴目标速度", "group": "RxPDO · 实际接收", "unit": "rpm", "axisGroup": "rpm", "color": "#2DD4BF", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_iq_a", "label": "Rx q 轴目标电流", "group": "RxPDO · 实际接收", "unit": "A", "axisGroup": "current", "color": "#F59E0B", "defaultVisible": true, "dashed": true }),
        // 上位机下发指令
        json!({ "id": "cmd_output_position_rad", "label": "下发 输出轴目标位置", "group": "上位机 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#C084FC", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_output_speed_rad_s", "label": "下发 输出轴目标速度", "group": "上位机 · 下发指令", "unit": "rad/s", "axisGroup": "speed", "color": "#6EE7B7", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_motor_position_rad", "label": "下发 电机轴目标位置", "group": "上位机 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#F9A8D4", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_motor_speed_rpm", "label": "下发 电机轴目标速度", "group": "上位机 · 下发指令", "unit": "rpm", "axisGroup": "rpm", "color": "#5EEAD4", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_iq_a", "label": "下发 q 轴目标电流", "group": "上位机 · 下发指令", "unit": "A", "axisGroup": "current", "color": "#38BDF8", "defaultVisible": false, "dashed": true }),
        // Hidden internal status/workflow channels
        json!({ "id": "feedback_mode", "label": "控制模式", "unit": "", "hidden": true }),
        json!({ "id": "statusword", "label": "状态字", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits", "label": "故障码", "unit": "", "hidden": true }),
        json!({ "id": "calibration_progress", "label": "校准进度", "unit": "%", "axisGroup": "percent", "hidden": true }),
        json!({ "id": "pending_calibration_confirm", "label": "待确认校准结果", "unit": "", "hidden": true }),
        json!({ "id": "rx_mode", "label": "Rx 控制模式", "unit": "", "hidden": true }),
        json!({ "id": "rx_controlword", "label": "Rx 控制字", "unit": "", "hidden": true }),
        json!({ "id": "cmd_mode", "label": "下发控制模式", "unit": "", "hidden": true }),
        json!({ "id": "cmd_controlword", "label": "下发控制字", "unit": "", "hidden": true }),
        json!({ "id": "controlword", "label": "控制字", "unit": "", "hidden": true }),
        json!({ "id": "mode", "label": "控制模式", "unit": "", "hidden": true }),
        json!({ "id": "target", "label": "目标给定", "unit": "", "hidden": true }),
        json!({ "id": "velocity_ff", "label": "速度前馈", "unit": "rad/s", "hidden": true }),
        json!({ "id": "torque_ff", "label": "前馈电流", "unit": "A", "hidden": true }),
        json!({ "id": "cal_command", "label": "校准指令", "unit": "", "hidden": true }),
        json!({ "id": "cal_confirm", "label": "校准确认字", "unit": "", "hidden": true }),
    ]);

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
        json!({
            "id": "live-electrical_zero",
            "title": "电角度校准 · 实时观测",
            "kind": "time",
            "openOnDemand": true,
            "removable": true,
            "channels": ["electrical_angle_rad", "iq_a", "motor_position_rad"],
            "windowSeconds": 4.0,
            "scaleMode": "dual"
        }),
        json!({
            "id": "live-encoder_joint",
            "title": "编码器标定 · 实时观测",
            "kind": "time",
            "openOnDemand": true,
            "removable": true,
            "channels": ["electrical_angle_rad", "motor_position_rad", "output_position_rad", "iq_a"],
            "windowSeconds": 5.0,
            "scaleMode": "dual"
        }),
        json!({
            "id": "live-friction_id",
            "title": "摩擦辨识 · 速度与电流",
            "kind": "time",
            "openOnDemand": true,
            "removable": true,
            "channels": ["iq_a", "output_speed_rad_s"],
            "windowSeconds": 5.0,
            "scaleMode": "dual"
        }),
        json!({
            "id": "live-torque_ripple",
            "title": "倍频辨识 · 实时观测",
            "kind": "time",
            "openOnDemand": true,
            "removable": true,
            "channels": ["load_torque_nm", "em_torque_nm", "electrical_angle_rad", "iq_a"],
            "windowSeconds": 4.0,
            "scaleMode": "dual"
        }),
        json!({
            "id": "live-output_zero",
            "title": "输出轴标零 · 实时观测",
            "kind": "time",
            "openOnDemand": true,
            "removable": true,
            "channels": ["output_position_rad", "motor_position_rad"],
            "windowSeconds": 3.0,
            "scaleMode": "dual"
        }),
        json!({
            "id": "live-load_torque_zero",
            "title": "力矩标零 · 实时观测",
            "kind": "time",
            "openOnDemand": true,
            "removable": true,
            "channels": ["load_torque_nm", "output_position_rad"],
            "windowSeconds": 3.0,
            "scaleMode": "dual"
        }),
    ];

    let models = vec![
        json!({
            "id": "model-friction_id",
            "tabTitle": "摩擦特性拟合曲线",
            "xLabel": "出轴角速度 (rad/s)",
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
                    "label": "Stribeck+粘滞拟合曲线 (A)",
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
            "xDomain": [0.0, 6.2831853, 129],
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
            "id": "model-torque_ripple",
            "tabTitle": "倍频纹波谐波拟合曲线",
            "xLabel": "输出轴转角 (rad)",
            "yLabel": "纹波补偿电流 (A)",
            "xDomain": [0.0, 6.2831853, 161],
            "parameters": {
                "bias": { "paramKey": "cal.load_torque_zero_nm", "default": 0.0 },
                "h6": { "paramKey": "cal.ripple_h6_a", "default": 0.14 },
                "h12": { "paramKey": "cal.ripple_h12_a", "default": 0.05 }
            },
            "series": [
                {
                    "id": "ripple.measured",
                    "label": "实测力矩纹波散点 (A)",
                    "color": "#0EA5E9",
                    "style": "scatter",
                    "source": "measured_scatter"
                },
                {
                    "id": "ripple.fitted",
                    "label": "6/12 倍频谐波补偿曲线 (A)",
                    "color": "#8B5CF6",
                    "style": "line",
                    "expr": "h6 * sin(6.0 * x) + h12 * cos(12.0 * x) + 0.025 * sin(2.0 * x) + bias * 0.02"
                }
            ]
        }),
        json!({
            "id": "model-electrical_zero",
            "tabTitle": "电角度零位锁定特性",
            "xLabel": "采样相位角 (rad)",
            "yLabel": "电角度偏差 (rad)",
            "xDomain": [-3.1415926, 3.1415926, 97],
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
            "tabTitle": "力矩标零收敛特性",
            "xLabel": "采样时间 (s)",
            "yLabel": "负载力矩 (N·m)",
            "xDomain": [0.0, 1.0, 81],
            "parameters": {
                "offset": { "paramKey": "cal.load_torque_zero_nm", "default": 0.0 }
            },
            "series": [
                {
                    "id": "tzero.before",
                    "label": "标零前零点漂移",
                    "color": "#94A3B8",
                    "style": "line",
                    "dashed": true,
                    "expr": "offset"
                },
                {
                    "id": "tzero.after",
                    "label": "标零后净力矩",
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

/// Writes `<NAME>.rtscope.json` while preserving any existing user `"custom"` block on disk.
pub fn write_rtscope_profile(output_dir: &Path, project: &Value) -> Result<PathBuf, String> {
    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let safe_name = safe_stem_name(project["name"].as_str().unwrap_or("project"));
    let path = output_dir.join(format!("{safe_name}.rtscope.json"));
    let mut profile = build_rtscope_profile(project);

    if let Ok(existing_bytes) = std::fs::read(&path)
        && let Ok(existing_doc) = serde_json::from_slice::<Value>(&existing_bytes)
        && existing_doc.get("custom").is_some_and(Value::is_object)
    {
        profile["custom"] = existing_doc["custom"].clone();
    }

    let bytes = serde_json::to_vec_pretty(&profile).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}
