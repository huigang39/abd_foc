use super::{HuayanDeviceInfo, HuayanPdoLayout};
use crate::daemon::motion::catalog::Catalog;
use crate::profile::DeviceProfile;
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum SdoDataType {
    I8,
    U16,
    I16,
    U32,
    I32,
}

impl SdoDataType {
    pub(in crate::daemon) fn decode_raw(self, bytes: &[u8]) -> Option<f64> {
        match self {
            Self::I8 if !bytes.is_empty() => Some(f64::from(bytes[0] as i8)),
            Self::U16 if bytes.len() >= 2 => {
                Some(f64::from(u16::from_le_bytes([bytes[0], bytes[1]])))
            }
            Self::I16 if bytes.len() >= 2 => {
                Some(f64::from(i16::from_le_bytes([bytes[0], bytes[1]])))
            }
            Self::U32 if bytes.len() >= 4 => {
                Some(f64::from(u32::from_le_bytes(bytes[..4].try_into().ok()?)))
            }
            Self::I32 if bytes.len() >= 4 => {
                Some(f64::from(i32::from_le_bytes(bytes[..4].try_into().ok()?)))
            }
            _ => None,
        }
    }

    pub(in crate::daemon) fn encode_raw(self, raw: f64) -> Result<Vec<u8>, String> {
        if !raw.is_finite() {
            return Err("参数数值无效".into());
        }
        let rounded = raw.round();
        Ok(match self {
            Self::I8 => {
                if rounded < f64::from(i8::MIN) || rounded > f64::from(i8::MAX) {
                    return Err("参数超出 8 位有符号范围".into());
                }
                vec![(rounded as i8) as u8]
            }
            Self::U16 => {
                if rounded < 0.0 || rounded > f64::from(u16::MAX) {
                    return Err("参数超出 16 位无符号范围".into());
                }
                (rounded as u16).to_le_bytes().to_vec()
            }
            Self::I16 => {
                if rounded < f64::from(i16::MIN) || rounded > f64::from(i16::MAX) {
                    return Err("参数超出 16 位有符号范围".into());
                }
                (rounded as i16).to_le_bytes().to_vec()
            }
            Self::U32 => {
                if rounded < 0.0 || rounded > f64::from(u32::MAX) {
                    return Err("参数超出 32 位无符号范围".into());
                }
                (rounded as u32).to_le_bytes().to_vec()
            }
            Self::I32 => {
                if rounded < f64::from(i32::MIN) || rounded > f64::from(i32::MAX) {
                    return Err("参数超出 32 位有符号范围".into());
                }
                (rounded as i32).to_le_bytes().to_vec()
            }
        })
    }
}

pub(in crate::daemon) struct SdoSpec {
    pub(in crate::daemon) id: &'static str,
    pub(in crate::daemon) index: u16,
    pub(in crate::daemon) subindex: u8,
    pub(in crate::daemon) label: &'static str,
    pub(in crate::daemon) page: &'static str,
    pub(in crate::daemon) group: &'static str,
    pub(in crate::daemon) layer: &'static str,
    pub(in crate::daemon) unit: &'static str,
    pub(in crate::daemon) data_type: SdoDataType,
    pub(in crate::daemon) scale: f64,
    pub(in crate::daemon) min: f64,
    pub(in crate::daemon) max: f64,
    pub(in crate::daemon) integer: bool,
    pub(in crate::daemon) writable: bool,
    pub(in crate::daemon) requires_disabled: bool,
    pub(in crate::daemon) options: &'static [(&'static str, &'static str)],
}

const OPT_HOMING_METHOD: &[(&str, &str)] = &[
    ("0", "无原点复位 / 设置完成"),
    ("35", "将当前位置视为原点 (自动保存)"),
];

pub(in crate::daemon) const SDO_SPECS: &[SdoSpec] = &[
    SdoSpec {
        id: "huayan.3200.01",
        index: 0x3200,
        subindex: 1,
        label: "位置环比例增益 Kp (0x3200:01)",
        page: "控制环路",
        group: "位置环增益 (可保存)",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3200.02",
        index: 0x3200,
        subindex: 2,
        label: "位置环积分增益 Ki (0x3200:02)",
        page: "控制环路",
        group: "位置环增益 (可保存)",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3200.03",
        index: 0x3200,
        subindex: 3,
        label: "位置环微分增益 Kd (0x3200:03)",
        page: "控制环路",
        group: "位置环增益 (可保存)",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3201.01",
        index: 0x3201,
        subindex: 1,
        label: "速度环比例增益 Kp (0x3201:01)",
        page: "控制环路",
        group: "速度环增益 (可保存)",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3201.02",
        index: 0x3201,
        subindex: 2,
        label: "速度环积分增益 Ki (0x3201:02)",
        page: "控制环路",
        group: "速度环增益 (可保存)",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3202.01",
        index: 0x3202,
        subindex: 1,
        label: "电流环比例增益 Kp (0x3202:01, 暂不写入底层)",
        page: "控制环路",
        group: "电流与力矩环增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3202.02",
        index: 0x3202,
        subindex: 2,
        label: "电流环积分增益 Ki (0x3202:02, 暂不写入底层)",
        page: "控制环路",
        group: "电流与力矩环增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3203.01",
        index: 0x3203,
        subindex: 1,
        label: "关节力矩环比例增益 Kp (0x3203:01, 暂不写入底层)",
        page: "控制环路",
        group: "电流与力矩环增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.3203.02",
        index: 0x3203,
        subindex: 2,
        label: "关节力矩环积分增益 Ki (0x3203:02, 暂不写入底层)",
        page: "控制环路",
        group: "电流与力矩环增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.607C",
        index: 0x607C,
        subindex: 0,
        label: "零点偏置 HomeOffset (0x607C)",
        page: "零点与保护",
        group: "驱动器零点",
        layer: "运动",
        unit: "count",
        data_type: SdoDataType::I32,
        scale: 1.0,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.6098",
        index: 0x6098,
        subindex: 0,
        label: "回零方式 HomingMethod (0x6098)",
        page: "零点与保护",
        group: "驱动器零点",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::I8,
        scale: 1.0,
        min: -128.0,
        max: 127.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: OPT_HOMING_METHOD,
    },
    SdoSpec {
        id: "huayan.607D.01",
        index: 0x607D,
        subindex: 1,
        label: "软件位置负限位 (0x607D:01)",
        page: "零点与保护",
        group: "限位与停机",
        layer: "保护",
        unit: "count",
        data_type: SdoDataType::I32,
        scale: 1.0,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.607D.02",
        index: 0x607D,
        subindex: 2,
        label: "软件位置正限位 (0x607D:02)",
        page: "零点与保护",
        group: "限位与停机",
        layer: "保护",
        unit: "count",
        data_type: SdoDataType::I32,
        scale: 1.0,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.6085",
        index: 0x6085,
        subindex: 0,
        label: "急停减速度 (0x6085)",
        page: "零点与保护",
        group: "限位与停机",
        layer: "保护",
        unit: "count/s^2",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        options: &[],
    },
    SdoSpec {
        id: "huayan.605A",
        index: 0x605A,
        subindex: 0,
        label: "急停选项码 (0x605A)",
        page: "零点与保护",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        scale: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.605B",
        index: 0x605B,
        subindex: 0,
        label: "关机选项码 (0x605B)",
        page: "零点与保护",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        scale: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.605C",
        index: 0x605C,
        subindex: 0,
        label: "失能操作选项码 (0x605C)",
        page: "零点与保护",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        scale: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.605E",
        index: 0x605E,
        subindex: 0,
        label: "故障响应选项码 (0x605E)",
        page: "零点与保护",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        scale: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        options: &[],
    },
    SdoSpec {
        id: "huayan.6164",
        index: 0x6164,
        subindex: 0,
        label: "多圈实际位置 (0x6164)",
        page: "设备信息",
        group: "铭牌与诊断",
        layer: "硬件",
        unit: "count",
        data_type: SdoDataType::I32,
        scale: 1.0,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        options: &[],
    },
    SdoSpec {
        id: "huayan.6502",
        index: 0x6502,
        subindex: 0,
        label: "支持运行模式掩码 (0x6502)",
        page: "设备信息",
        group: "铭牌与诊断",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        options: &[],
    },
];

pub(in crate::daemon) const VIRTUAL_SCALING_KEYS: &[&str] = &[
    "huayan.model",
    "huayan.gear_ratio",
    "huayan.torque_constant",
    "huayan.current_scale",
];

pub(in crate::daemon) fn is_virtual_scaling_key(key: &str) -> bool {
    VIRTUAL_SCALING_KEYS.contains(&key)
}

pub(in crate::daemon) fn spec_index(id: &str) -> Option<usize> {
    SDO_SPECS.iter().position(|s| s.id == id)
}

pub(in crate::daemon) fn format_sdo_entry(spec: &SdoSpec, value: f64, saved: Option<f64>) -> Value {
    let val_json = if spec.integer {
        json!(value.round() as i64)
    } else {
        json!((value * 10_000.0).round() / 10_000.0)
    };
    let saved_json = saved.map_or(Value::Null, |sv| {
        if spec.integer {
            json!(sv.round() as i64)
        } else {
            json!((sv * 10_000.0).round() / 10_000.0)
        }
    });
    let modified = spec.writable && !saved_json.is_null() && saved_json != val_json;
    let mut opts = Map::new();
    for &(k, v) in spec.options {
        opts.insert(k.to_owned(), json!(v));
    }
    let idx_str = if spec.subindex == 0 {
        format!("0x{:04X}", spec.index)
    } else {
        format!("0x{:04X}:{:02X}", spec.index, spec.subindex)
    };
    json!({
        "id": spec.id,
        "name": spec.label,
        "label": spec.label,
        "index": idx_str,
        "page": spec.page,
        "group": spec.group,
        "layer": spec.layer,
        "section": spec.group,
        "type": "f32",
        "unit": spec.unit,
        "step": spec.scale,
        "options": if opts.is_empty() { Value::Null } else { Value::Object(opts) },
        "integer": spec.integer,
        "min": spec.min,
        "max": spec.max,
        "value": val_json,
        "activeValue": Value::Null,
        "savedValue": saved_json,
        "modified": modified,
        "requiresDisabled": spec.requires_disabled,
        "requiresReboot": false,
        "writable": spec.writable,
        "readback": !spec.writable,
        "preview": false,
        "hidden": false
    })
}

pub(in crate::daemon) fn build_virtual_scaling_entries(info: &HuayanDeviceInfo) -> [Value; 4] {
    let mut model_opts = Map::new();
    model_opts.insert("0".into(), json!("自定义换算参数"));
    model_opts.insert("1".into(), json!("14 轴 (Kt=0.097, Scale=722.4, 100:1)"));
    model_opts.insert("2".into(), json!("17 轴 (Kt=0.108, Scale=722.4, 100:1)"));
    model_opts.insert("3".into(), json!("20 轴 (Kt=0.108, Scale=240.8, 100:1)"));
    model_opts.insert("4".into(), json!("25 轴 (Kt=0.110, Scale=240.8, 100:1)"));

    let preset_val = i64::from(info.model_preset);
    let ratio_val = (info.gear_ratio * 10_000.0).round() / 10_000.0;
    let kt_val = (info.torque_constant * 10_000.0).round() / 10_000.0;
    let scale_val = (info.current_scale * 10_000.0).round() / 10_000.0;

    [
        json!({
            "id": "huayan.model",
            "name": "关节型号预设",
            "label": "关节型号预设",
            "index": "HOST",
            "page": "模组规格",
            "group": "关节换算参数 (主机侧)",
            "layer": "硬件",
            "section": "关节换算参数 (主机侧)",
            "type": "f32",
            "unit": "",
            "step": 1.0,
            "options": Value::Object(model_opts),
            "integer": true,
            "min": 0.0,
            "max": 4.0,
            "value": preset_val,
            "activeValue": preset_val,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": true,
            "readback": false,
            "preview": false,
            "hidden": false
        }),
        json!({
            "id": "huayan.gear_ratio",
            "name": "减速机减速比",
            "label": "减速机减速比",
            "index": "HOST",
            "page": "模组规格",
            "group": "关节换算参数 (主机侧)",
            "layer": "硬件",
            "section": "关节换算参数 (主机侧)",
            "type": "f32",
            "unit": "",
            "step": 1.0,
            "options": Value::Null,
            "integer": false,
            "min": 1.0,
            "max": 500.0,
            "value": ratio_val,
            "activeValue": ratio_val,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": true,
            "readback": false,
            "preview": false,
            "hidden": false
        }),
        json!({
            "id": "huayan.torque_constant",
            "name": "电机力矩常数 Kt",
            "label": "电机力矩常数 Kt",
            "index": "HOST",
            "page": "模组规格",
            "group": "关节换算参数 (主机侧)",
            "layer": "硬件",
            "section": "关节换算参数 (主机侧)",
            "type": "f32",
            "unit": "N·m/A",
            "step": 0.001,
            "options": Value::Null,
            "integer": false,
            "min": 0.001,
            "max": 10.0,
            "value": kt_val,
            "activeValue": kt_val,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": true,
            "readback": false,
            "preview": false,
            "hidden": false
        }),
        json!({
            "id": "huayan.current_scale",
            "name": "电流 PDO 比例 Scale",
            "label": "电流 PDO 比例 Scale",
            "index": "HOST",
            "page": "模组规格",
            "group": "关节换算参数 (主机侧)",
            "layer": "硬件",
            "section": "关节换算参数 (主机侧)",
            "type": "f32",
            "unit": "count/A",
            "step": 0.1,
            "options": Value::Null,
            "integer": false,
            "min": 1.0,
            "max": 100_000.0,
            "value": scale_val,
            "activeValue": scale_val,
            "savedValue": Value::Null,
            "modified": false,
            "requiresDisabled": false,
            "requiresReboot": false,
            "writable": true,
            "readback": false,
            "preview": false,
            "hidden": false
        }),
    ]
}

pub(in crate::daemon) fn build_modes(
    info: &HuayanDeviceInfo,
    has_rx_joint_torque: bool,
) -> (Vec<Value>, Map<String, Value>, Catalog) {
    let vel_span = (info.max_output_vel_rad_s.clamp(0.5, 50.0) * 100.0).round() / 100.0;
    let torque_span = (info.output_torque_span_nm.clamp(1.0, 500.0) * 100.0).round() / 100.0;
    let pos_span = (std::f64::consts::TAU * 1000.0).round() / 1000.0;

    let mut options = vec![
        json!({
            "value": 8,
            "label": "CSP",
            "note": "周期同步位置",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": true,
            "effortFeedforward": true
        }),
        json!({
            "value": 10,
            "label": "CST",
            "note": "周期同步力矩",
            "unit": "N·m",
            "defaultSpan": torque_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": true
        }),
    ];
    if has_rx_joint_torque {
        options.push(json!({
            "value": 11,
            "label": "关节力矩",
            "note": "周期同步关节力矩 (0x3001)",
            "unit": "count",
            "defaultSpan": 1000.0,
            "quantity": "other",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }));
    }

    let mut labels = Map::new();
    labels.insert("0".into(), json!("未设置"));
    labels.insert("6".into(), json!("HM"));
    labels.insert("8".into(), json!("CSP"));
    labels.insert("10".into(), json!("CST"));
    labels.insert("11".into(), json!("关节力矩"));

    let mut synth = DeviceProfile::default();
    synth.panels.push(json!({
        "widgets": [
            { "bind": "rxpdo.mode", "options": options },
            { "bind": "rxpdo.target", "max": torque_span.max(vel_span) }
        ]
    }));
    let mut catalog = Catalog::from_profile(&synth);
    catalog.velocity_span = vel_span;
    (options, labels, catalog)
}

pub(in crate::daemon) fn build_txpdo_entries(
    layout: &HuayanPdoLayout,
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    let mut entries = vec![
        json!({ "id": "output_position_rad", "label": "输出轴位置", "group": "输出轴", "type": "f32", "unit": "rad", "binding": "0x6064:00" }),
        json!({ "id": "output_velocity_rad_s", "label": "输出轴速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "binding": "0x606C:00" }),
    ];
    if layout.has_tx(0x6077, 0) {
        entries.push(json!({ "id": "em_torque_nm", "label": "输出轴力矩", "group": "输出轴", "type": "f32", "unit": "N·m", "binding": "0x6077:00" }));
    }
    if layout.has_tx(0x2003, 0) {
        entries.push(json!({ "id": "joint_torque_raw", "label": "关节力矩原始值", "group": "输出轴", "type": "i32", "unit": "count", "binding": "0x2003:00" }));
    }
    entries.push(json!({ "id": "motor_position_rad", "label": "电机轴位置", "group": "电机轴", "type": "f32", "unit": "rad", "binding": "0x6064:00" }));
    entries.push(json!({ "id": "motor_velocity_rpm", "label": "电机轴速度", "group": "电机轴", "type": "f32", "unit": "rpm", "binding": "0x606C:00" }));
    if layout.has_tx(0x6077, 0) {
        entries.push(json!({ "id": "iq_a", "label": "电机电流", "group": "电流电压", "type": "f32", "unit": "A", "binding": "0x6077:00" }));
    }
    entries.push(json!({ "id": "position_counts", "label": "实际位置计数值", "group": "传感器", "type": "i32", "unit": "count", "binding": "0x6064:00" }));
    if layout.has_tx(0x6164, 0) {
        entries.push(json!({ "id": "multi_position_counts", "label": "多圈实际位置", "group": "传感器", "type": "i32", "unit": "count", "binding": "0x6164:00" }));
    }
    if layout.has_tx(0x3154, 0) {
        entries.push(json!({ "id": "accelerometer_raw", "label": "加速度计原始值", "group": "传感器", "type": "i16", "unit": "count", "binding": "0x3154:00" }));
    }
    entries.extend([
        json!({ "id": "feedback_mode", "label": "控制模式", "group": "状态", "type": "i8", "unit": "", "options": mode_labels, "binding": "0x6061:00" }),
        json!({ "id": "statusword", "label": "状态字", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x6041:00" }),
        json!({ "id": "error_code", "label": "故障码", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x603F:00" }),
    ]);
    entries
}

pub(in crate::daemon) fn build_rxpdo_entries(
    layout: &HuayanPdoLayout,
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    let mut entries = vec![
        json!({ "id": "rx_output_position_rad", "label": "输出轴目标位置", "group": "输出轴", "type": "f32", "unit": "rad", "binding": "0x607A:00" }),
        json!({ "id": "rx_output_velocity_rad_s", "label": "输出轴前馈速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "binding": "0x3097:00" }),
        json!({ "id": "rx_torque_nm", "label": "输出轴目标力矩", "group": "输出轴", "type": "f32", "unit": "N·m", "binding": "0x6071:00" }),
    ];
    if layout.has_rx(0x3001, 0) {
        entries.push(json!({ "id": "rx_joint_torque_raw", "label": "关节力矩目标原始值", "group": "输出轴", "type": "i32", "unit": "count", "binding": "0x3001:00" }));
    }
    entries.extend([
        json!({ "id": "rx_mode", "label": "控制模式", "group": "状态", "type": "i8", "unit": "", "options": mode_labels, "binding": "0x6060:00" }),
        json!({ "id": "rx_controlword", "label": "控制字", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x6040:00" }),
    ]);
    entries
}

pub(in crate::daemon) fn build_host_command_entries(
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    vec![
        json!({ "id": "cmd_output_position_rad", "label": "输出轴目标位置", "group": "输出轴", "type": "f32", "unit": "rad", "binding": "0x607A:00" }),
        json!({ "id": "cmd_output_velocity_rad_s", "label": "输出轴前馈速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "binding": "0x3097:00" }),
        json!({ "id": "cmd_torque_nm", "label": "输出轴目标力矩", "group": "输出轴", "type": "f32", "unit": "N·m", "binding": "0x6071:00" }),
        json!({ "id": "cmd_mode", "label": "控制模式", "group": "状态", "type": "i8", "unit": "", "options": mode_labels, "binding": "0x6060:00" }),
        json!({ "id": "cmd_controlword", "label": "控制字", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x6040:00" }),
    ]
}

pub(in crate::daemon) fn build_tuning_groups(sdo_entries: &[Value]) -> Vec<Value> {
    let present = |key: &str| sdo_entries.iter().any(|e| e["id"] == key);
    let mut groups = Vec::new();
    let pos_keys: Vec<&str> = ["huayan.3200.01", "huayan.3200.02", "huayan.3200.03"]
        .into_iter()
        .filter(|k| present(k))
        .collect();
    if !pos_keys.is_empty() {
        groups.push(json!({
            "label": "位置环",
            "modes": [8],
            "keys": pos_keys,
            "anchors": {
                "huayan.3200.01": 100.0,
                "huayan.3200.02": 50.0,
                "huayan.3200.03": 20.0
            }
        }));
    }
    let vel_keys: Vec<&str> = ["huayan.3201.01", "huayan.3201.02"]
        .into_iter()
        .filter(|k| present(k))
        .collect();
    if !vel_keys.is_empty() {
        groups.push(json!({
            "label": "速度环",
            "modes": [8],
            "keys": vel_keys,
            "anchors": {
                "huayan.3201.01": 100.0,
                "huayan.3201.02": 50.0
            }
        }));
    }
    groups
}

pub(in crate::daemon) fn build_workflows() -> Vec<Value> {
    vec![json!({
        "id": "position_zero",
        "title": "当前位置置零",
        "subtitle": "失能下写 HomingMethod=35 (0x6098=35), 自动清零实际位置并保存至 Flash (清零后需重新上下电才能使能)",
        "actionLabel": "置零",
        "reActionLabel": "重新置零",
        "completedLabel": "已置零",
        "requiresConfirm": false
    })]
}

pub(in crate::daemon) fn build_scope_profile(
    info: &HuayanDeviceInfo,
    layout: &HuayanPdoLayout,
) -> Value {
    let mut channels = vec![
        json!({ "id": "output_position_rad", "label": "Tx 输出轴位置", "group": "TxPDO · 输出轴", "unit": "rad", "axisGroup": "angle", "color": "#8B5CF6", "defaultVisible": false, "dashed": false }),
        json!({ "id": "output_velocity_rad_s", "label": "Tx 输出轴速度", "group": "TxPDO · 输出轴", "unit": "rad/s", "axisGroup": "velocity", "color": "#10B981", "defaultVisible": false, "dashed": false }),
    ];
    if layout.has_tx(0x6077, 0) {
        channels.push(json!({ "id": "em_torque_nm", "label": "Tx 输出轴力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#D946EF", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x2003, 0) {
        channels.push(json!({ "id": "joint_torque_raw", "label": "Tx 关节力矩原始值", "group": "TxPDO · 输出轴", "unit": "count", "color": "#EF4444", "defaultVisible": false, "dashed": false }));
    }
    channels.push(json!({ "id": "motor_position_rad", "label": "Tx 电机轴位置", "group": "TxPDO · 电机轴", "unit": "rad", "axisGroup": "angle", "color": "#EC4899", "defaultVisible": false, "dashed": false }));
    channels.push(json!({ "id": "motor_velocity_rpm", "label": "Tx 电机轴速度", "group": "TxPDO · 电机轴", "unit": "rpm", "axisGroup": "rpm", "color": "#14B8A6", "defaultVisible": false, "dashed": false }));
    let has_current = layout.has_tx(0x6077, 0);
    if has_current {
        channels.push(json!({ "id": "iq_a", "label": "Tx 电机电流", "group": "TxPDO · 电流电压", "unit": "A", "axisGroup": "current", "color": "#0EA5E9", "defaultVisible": false, "dashed": false }));
    }
    channels.push(json!({ "id": "position_counts", "label": "Tx 实际位置计数值", "group": "TxPDO · 传感器", "unit": "count", "color": "#6366F1", "defaultVisible": false, "dashed": false }));
    if layout.has_tx(0x6164, 0) {
        channels.push(json!({ "id": "multi_position_counts", "label": "Tx 多圈实际位置", "group": "TxPDO · 传感器", "unit": "count", "color": "#818CF8", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x3154, 0) {
        channels.push(json!({ "id": "accelerometer_raw", "label": "Tx 加速度计原始值", "group": "TxPDO · 传感器", "unit": "count", "color": "#94A3B8", "defaultVisible": false, "dashed": false }));
    }
    channels.extend([
        json!({ "id": "rx_output_position_rad", "label": "Rx 输出轴位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#A78BFA", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_output_velocity_rad_s", "label": "Rx 输出轴前馈速度", "group": "RxPDO · 实际接收", "unit": "rad/s", "axisGroup": "velocity", "color": "#34D399", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_torque_nm", "label": "Rx 输出轴力矩", "group": "RxPDO · 实际接收", "unit": "N·m", "axisGroup": "torque", "color": "#F97316", "defaultVisible": false, "dashed": true }),
    ]);
    if layout.has_rx(0x3001, 0) {
        channels.push(json!({ "id": "rx_joint_torque_raw", "label": "Rx 关节力矩原始值", "group": "RxPDO · 实际接收", "unit": "count", "color": "#F59E0B", "defaultVisible": false, "dashed": true }));
    }
    channels.extend([
        json!({ "id": "cmd_output_position_rad", "label": "下发 输出轴位置", "group": "工作台 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#C084FC", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_output_velocity_rad_s", "label": "下发 输出轴前馈速度", "group": "工作台 · 下发指令", "unit": "rad/s", "axisGroup": "velocity", "color": "#6EE7B7", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_torque_nm", "label": "下发 输出轴力矩", "group": "工作台 · 下发指令", "unit": "N·m", "axisGroup": "torque", "color": "#FB923C", "defaultVisible": false, "dashed": true }),
        json!({ "id": "valid_flags", "label": "有效标志", "unit": "", "hidden": true }),
        json!({ "id": "feedback_mode", "label": "控制模式", "unit": "", "hidden": true }),
        json!({ "id": "statusword", "label": "状态字", "unit": "", "hidden": true }),
        json!({ "id": "error_code", "label": "故障码", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits", "label": "故障字 · 执行器", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_1", "label": "故障字 · 驱动板", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_2", "label": "故障字 · 软件", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_3", "label": "故障字 · 校准 · 编码器", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_4", "label": "故障字 · 校准 · 力矩传感器", "unit": "", "hidden": true }),
        json!({ "id": "fault_bits_5", "label": "故障字 · 校准 · 摩擦与齿槽", "unit": "", "hidden": true }),
        json!({ "id": "rx_mode", "label": "Rx 控制模式", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "rx_controlword", "label": "Rx 控制字", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "cmd_mode", "label": "下发控制模式", "unit": "", "hidden": true, "dashed": true }),
        json!({ "id": "cmd_controlword", "label": "下发控制字", "unit": "", "hidden": true, "dashed": true }),
    ]);
    let trigger_ch = if has_current {
        "iq_a"
    } else {
        "output_velocity_rad_s"
    };
    json!({
        "schema": "rtscope-profile/v1",
        "name": format!("Huayan · {}", info.display_model()),
        "axisGroups": {
            "current": { "title": "电流 (A)" },
            "velocity": { "title": "速度 (rad/s)" },
            "rpm": { "title": "速度 (rpm)" },
            "angle": { "title": "角度 (rad)" },
            "torque": { "title": "力矩 (N·m)" }
        },
        "channels": channels,
        "presetTabs": [
            {
                "id": "main",
                "title": "实时示波器",
                "kind": "time",
                "removable": false,
                "windowSeconds": 2.0,
                "scaleMode": "dual",
                "trigger": { "mode": "auto", "channel": trigger_ch, "edge": "rising", "level": 0.0 }
            },
            {
                "id": "fft",
                "title": "FFT 频谱",
                "kind": "fft",
                "removable": false
            }
        ]
    })
}
