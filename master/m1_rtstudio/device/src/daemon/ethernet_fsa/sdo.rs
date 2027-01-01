use crate::ethernet::{
    fsa_v2::FsaV2Client,
    fsa_v3::{
        ADDR_BASE_DIRECTION, ADDR_BASE_MAX_ACC_RAD_SS, ADDR_BASE_MAX_CUR_A, ADDR_BASE_MAX_POS_RAD,
        ADDR_BASE_MAX_TORQUE_NM, ADDR_BASE_MAX_VEL_RAD_S, ADDR_BASE_MIN_POS_RAD,
        ADDR_BASE_OUTPUT_RATIO, ADDR_CTRL_CUR_WC, ADDR_CTRL_PD_KD, ADDR_CTRL_PD_KP,
        ADDR_CTRL_POS_KD, ADDR_CTRL_POS_KP, ADDR_CTRL_VEL_KI, ADDR_CTRL_VEL_KP,
        ADDR_FUNC_COGGING_COMP, ADDR_FUNC_FRICTION_COMP, ADDR_FUNC_OUT_SHAFT_EN,
        ADDR_MOTOR_FLUX_WB, ADDR_MOTOR_INERTIA, ADDR_MOTOR_LD, ADDR_MOTOR_LQ, ADDR_MOTOR_NPP,
        ADDR_MOTOR_RS, ADDR_RT_CUR_POS_KP, ADDR_RT_CUR_VEL_KI, ADDR_RT_CUR_VEL_KP, ADDR_RT_PD_KD,
        ADDR_RT_PD_KP, ADDR_RT_PID_P_KP, ADDR_RT_PID_V_KI, ADDR_RT_PID_V_KP, ADDR_RT_TIMEOUT_MS,
        FsaV3Client, RmaPacketBuilder,
    },
};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
enum FsaWordKind {
    F32,
    U32,
    I32,
}

struct V3RmaSpec {
    id: &'static str,
    addr: u16,
    label: &'static str,
    page: &'static str,
    group: &'static str,
    layer: &'static str,
    unit: &'static str,
    kind: FsaWordKind,
    min: f64,
    max: f64,
    step: f64,
    writable: bool,
    requires_disabled: bool,
    direct_rt: bool,
}

const V3_SPECS: &[V3RmaSpec] = &[
    V3RmaSpec {
        id: "fsa3.rt_cur_pos_kp",
        addr: ADDR_RT_CUR_POS_KP,
        label: "实时位置环 Kp (RMA 1066)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.rt_cur_vel_kp",
        addr: ADDR_RT_CUR_VEL_KP,
        label: "实时速度环 Kp (RMA 1067)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.01,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.rt_cur_vel_ki",
        addr: ADDR_RT_CUR_VEL_KI,
        label: "实时速度环 Ki (RMA 1068)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.05,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.rt_pos_kp",
        addr: ADDR_RT_PID_P_KP,
        label: "实时力矩位置环 Kp (RMA 1061)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.rt_vel_kp",
        addr: ADDR_RT_PID_V_KP,
        label: "实时力矩速度环 Kp (RMA 1062)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.05,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.rt_vel_ki",
        addr: ADDR_RT_PID_V_KI,
        label: "实时力矩速度环 Ki (RMA 1063)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.01,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.rt_pd_kp",
        addr: ADDR_RT_PD_KP,
        label: "实时 PD 环 Kp (RMA 1064)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.rt_pd_kd",
        addr: ADDR_RT_PD_KD,
        label: "实时 PD 环 Kd (RMA 1065)",
        page: "增益与前馈",
        group: "实时控制环增益",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 1_000.0,
        step: 0.05,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
    V3RmaSpec {
        id: "fsa3.pos_kp",
        addr: ADDR_CTRL_POS_KP,
        label: "存储位置环 Kp (RMA 137)",
        page: "增益与前馈",
        group: "持久控制参数",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.pos_kd",
        addr: ADDR_CTRL_POS_KD,
        label: "存储位置环 Kd (RMA 138)",
        page: "增益与前馈",
        group: "持久控制参数",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 1_000.0,
        step: 0.05,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.vel_kp",
        addr: ADDR_CTRL_VEL_KP,
        label: "存储速度环 Kp (RMA 140)",
        page: "增益与前馈",
        group: "持久控制参数",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.05,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.vel_ki",
        addr: ADDR_CTRL_VEL_KI,
        label: "存储速度环 Ki (RMA 141)",
        page: "增益与前馈",
        group: "持久控制参数",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.01,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.cur_wc",
        addr: ADDR_CTRL_CUR_WC,
        label: "电流环带宽 (RMA 144)",
        page: "增益与前馈",
        group: "持久控制参数",
        layer: "控制",
        unit: "Hz",
        kind: FsaWordKind::F32,
        min: 10.0,
        max: 10_000.0,
        step: 10.0,
        writable: true,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.pd_kp",
        addr: ADDR_CTRL_PD_KP,
        label: "存储 PD 环 Kp (RMA 147)",
        page: "增益与前馈",
        group: "持久控制参数",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10_000.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.pd_kd",
        addr: ADDR_CTRL_PD_KD,
        label: "存储 PD 环 Kd (RMA 148)",
        page: "增益与前馈",
        group: "持久控制参数",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 1_000.0,
        step: 0.05,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.dir",
        addr: ADDR_BASE_DIRECTION,
        label: "执行器方向 (RMA 1)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "",
        kind: FsaWordKind::I32,
        min: -1.0,
        max: 1.0,
        step: 1.0,
        writable: true,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.ratio",
        addr: ADDR_BASE_OUTPUT_RATIO,
        label: "输出轴减速比 (RMA 2)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "",
        kind: FsaWordKind::F32,
        min: 1.0,
        max: 500.0,
        step: 0.1,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.max_pos",
        addr: ADDR_BASE_MAX_POS_RAD,
        label: "最大位置限制 (RMA 3)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "rad",
        kind: FsaWordKind::F32,
        min: -1000.0,
        max: 1000.0,
        step: 0.1,
        writable: true,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.min_pos",
        addr: ADDR_BASE_MIN_POS_RAD,
        label: "最小位置限制 (RMA 4)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "rad",
        kind: FsaWordKind::F32,
        min: -1000.0,
        max: 1000.0,
        step: 0.1,
        writable: true,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.max_vel",
        addr: ADDR_BASE_MAX_VEL_RAD_S,
        label: "最大速度限制 (RMA 5)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "rad/s",
        kind: FsaWordKind::F32,
        min: 0.1,
        max: 500.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.max_cur",
        addr: ADDR_BASE_MAX_CUR_A,
        label: "最大电流限制 (RMA 6)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "A",
        kind: FsaWordKind::F32,
        min: 0.1,
        max: 200.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.max_tor",
        addr: ADDR_BASE_MAX_TORQUE_NM,
        label: "最大力矩限制 (RMA 7)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "N·m",
        kind: FsaWordKind::F32,
        min: 0.1,
        max: 1000.0,
        step: 0.5,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.max_acc",
        addr: ADDR_BASE_MAX_ACC_RAD_SS,
        label: "最大加速度限制 (RMA 8)",
        page: "机械与限幅",
        group: "执行器基础参数",
        layer: "应用",
        unit: "rad/s^2",
        kind: FsaWordKind::F32,
        min: 0.1,
        max: 10_000.0,
        step: 1.0,
        writable: true,
        requires_disabled: false,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.friction_en",
        addr: ADDR_FUNC_FRICTION_COMP,
        label: "摩擦补偿使能 (RMA 167)",
        page: "功能与电机",
        group: "功能开关",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::U32,
        min: 0.0,
        max: 1.0,
        step: 1.0,
        writable: true,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.cogging_en",
        addr: ADDR_FUNC_COGGING_COMP,
        label: "齿槽转矩补偿使能 (RMA 169)",
        page: "功能与电机",
        group: "功能开关",
        layer: "控制",
        unit: "",
        kind: FsaWordKind::U32,
        min: 0.0,
        max: 1.0,
        step: 1.0,
        writable: true,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.out_shaft_en",
        addr: ADDR_FUNC_OUT_SHAFT_EN,
        label: "输出轴编码器使能 (RMA 170)",
        page: "功能与电机",
        group: "功能开关",
        layer: "硬件",
        unit: "",
        kind: FsaWordKind::U32,
        min: 0.0,
        max: 1.0,
        step: 1.0,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.npp",
        addr: ADDR_MOTOR_NPP,
        label: "电机极对数 (RMA 187)",
        page: "功能与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "",
        kind: FsaWordKind::U32,
        min: 1.0,
        max: 64.0,
        step: 1.0,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.rs",
        addr: ADDR_MOTOR_RS,
        label: "电机相电阻 Rs (RMA 188)",
        page: "功能与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "ohm",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 100.0,
        step: 0.001,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.ld",
        addr: ADDR_MOTOR_LD,
        label: "D 轴电感 Ld (RMA 189)",
        page: "功能与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "H",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 1.0,
        step: 0.00001,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.lq",
        addr: ADDR_MOTOR_LQ,
        label: "Q 轴电感 Lq (RMA 190)",
        page: "功能与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "H",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 1.0,
        step: 0.00001,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.flux",
        addr: ADDR_MOTOR_FLUX_WB,
        label: "永磁磁链系数 (RMA 191)",
        page: "功能与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "Wb",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10.0,
        step: 0.0001,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.inertia",
        addr: ADDR_MOTOR_INERTIA,
        label: "转子转动惯量 (RMA 193)",
        page: "功能与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "kg*m^2",
        kind: FsaWordKind::F32,
        min: 0.0,
        max: 10.0,
        step: 0.00001,
        writable: false,
        requires_disabled: true,
        direct_rt: false,
    },
    V3RmaSpec {
        id: "fsa3.timeout_ms",
        addr: ADDR_RT_TIMEOUT_MS,
        label: "实时通信看门狗超时 (RMA 1093)",
        page: "保护与状态",
        group: "通信保护",
        layer: "应用",
        unit: "ms",
        kind: FsaWordKind::U32,
        min: 0.0,
        max: 60_000.0,
        step: 10.0,
        writable: true,
        requires_disabled: false,
        direct_rt: true,
    },
];

struct V2JsonSpec {
    id: &'static str,
    label: &'static str,
    page: &'static str,
    group: &'static str,
    layer: &'static str,
    unit: &'static str,
    min: f64,
    max: f64,
    step: f64,
    integer: bool,
    writable: bool,
    requires_disabled: bool,
}

const V2_SPECS: &[V2JsonSpec] = &[
    V2JsonSpec {
        id: "fsa2.pos_kp",
        label: "位置环比例增益 Kp",
        page: "增益与前馈",
        group: "PID / PD 增益",
        layer: "控制",
        unit: "",
        min: 0.0,
        max: 10_000.0,
        step: 0.5,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.vel_kp",
        label: "速度环比例增益 Kp",
        page: "增益与前馈",
        group: "PID / PD 增益",
        layer: "控制",
        unit: "",
        min: 0.0,
        max: 10_000.0,
        step: 0.05,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.vel_ki",
        label: "速度环积分增益 Ki",
        page: "增益与前馈",
        group: "PID / PD 增益",
        layer: "控制",
        unit: "",
        min: 0.0,
        max: 10_000.0,
        step: 0.01,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.pd_kp",
        label: "PD 比例增益 Kp",
        page: "增益与前馈",
        group: "PID / PD 增益",
        layer: "控制",
        unit: "",
        min: 0.0,
        max: 10_000.0,
        step: 0.5,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.pd_kd",
        label: "PD 微分增益 Kd",
        page: "增益与前馈",
        group: "PID / PD 增益",
        layer: "控制",
        unit: "",
        min: 0.0,
        max: 1_000.0,
        step: 0.05,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.max_speed",
        label: "电机最大转速限制",
        page: "机械与限幅",
        group: "控制限幅",
        layer: "应用",
        unit: "rpm",
        min: 1.0,
        max: 20_000.0,
        step: 10.0,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.max_acc",
        label: "电机最大加速度限制",
        page: "机械与限幅",
        group: "控制限幅",
        layer: "应用",
        unit: "rpm/s",
        min: 1.0,
        max: 500_000.0,
        step: 100.0,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.max_current",
        label: "电机最大电流限制",
        page: "机械与限幅",
        group: "控制限幅",
        layer: "应用",
        unit: "A",
        min: 0.2,
        max: 150.0,
        step: 0.5,
        integer: false,
        writable: true,
        requires_disabled: false,
    },
    V2JsonSpec {
        id: "fsa2.ratio",
        label: "执行器减速比",
        page: "机械与限幅",
        group: "硬件配置",
        layer: "硬件",
        unit: "",
        min: 1.0,
        max: 500.0,
        step: 0.1,
        integer: false,
        writable: false,
        requires_disabled: true,
    },
    V2JsonSpec {
        id: "fsa2.direction",
        label: "执行器方向",
        page: "机械与限幅",
        group: "硬件配置",
        layer: "硬件",
        unit: "",
        min: -1.0,
        max: 1.0,
        step: 1.0,
        integer: true,
        writable: false,
        requires_disabled: true,
    },
    V2JsonSpec {
        id: "fsa2.motor_type",
        label: "电机型号枚举",
        page: "机械与限幅",
        group: "硬件配置",
        layer: "硬件",
        unit: "",
        min: 0.0,
        max: 100.0,
        step: 1.0,
        integer: true,
        writable: false,
        requires_disabled: true,
    },
];

fn decode_word(kind: FsaWordKind, raw: u32) -> f64 {
    match kind {
        FsaWordKind::F32 => {
            let f = f32::from_bits(raw);
            if f.is_finite() { f64::from(f) } else { 0.0 }
        }
        FsaWordKind::U32 => f64::from(raw),
        FsaWordKind::I32 => f64::from(raw as i32),
    }
}

fn encode_word(kind: FsaWordKind, val: f64) -> u32 {
    match kind {
        FsaWordKind::F32 => (val as f32).to_bits(),
        FsaWordKind::U32 => val.round().clamp(0.0, f64::from(u32::MAX)) as u32,
        FsaWordKind::I32 => {
            (val.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32) as u32
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn make_entry(
    id: &str,
    index_str: &str,
    label: &str,
    page: &str,
    group: &str,
    layer: &str,
    unit: &str,
    min: f64,
    max: f64,
    step: f64,
    integer: bool,
    writable: bool,
    requires_disabled: bool,
    value: f64,
    saved: Option<f64>,
) -> Value {
    let val_json = if integer {
        json!(value.round() as i64)
    } else {
        json!((value * 100_000.0).round() / 100_000.0)
    };
    let saved_json = saved.map_or(Value::Null, |sv| {
        if integer {
            json!(sv.round() as i64)
        } else {
            json!((sv * 100_000.0).round() / 100_000.0)
        }
    });
    let modified = writable && !saved_json.is_null() && saved_json != val_json;
    let _ = Map::new();
    json!({
        "id": id,
        "name": label,
        "label": label,
        "index": index_str,
        "page": page,
        "group": group,
        "layer": layer,
        "section": group,
        "type": if integer { "i32" } else { "f32" },
        "unit": unit,
        "step": step,
        "options": Value::Null,
        "integer": integer,
        "min": min,
        "max": max,
        "value": val_json,
        "activeValue": Value::Null,
        "savedValue": saved_json,
        "modified": modified,
        "requiresDisabled": requires_disabled,
        "requiresReboot": false,
        "writable": writable,
        "readback": !writable,
        "preview": false,
        "hidden": false
    })
}

#[derive(Default)]
pub(in crate::daemon) struct FsaSdoState {
    pub(in crate::daemon) entries: Vec<Value>,
    saved_values: BTreeMap<String, f64>,
    pub(in crate::daemon) generation: u64,
    pub(in crate::daemon) failed: bool,
}

impl FsaSdoState {
    pub(in crate::daemon) fn value_of(&self, id: &str) -> Option<f64> {
        self.entries
            .iter()
            .find(|e| e["id"] == id)
            .and_then(|e| e["value"].as_f64())
    }

    pub(in crate::daemon) fn update_cached(&mut self, id: &str, value: f64) {
        if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == id) {
            let integer = slot["integer"].as_bool().unwrap_or(false);
            let next = if integer {
                json!(value.round() as i64)
            } else {
                json!((value * 100_000.0).round() / 100_000.0)
            };
            slot["value"] = next.clone();
            if slot["writable"] == true && !slot["savedValue"].is_null() {
                slot["modified"] = json!(slot["savedValue"] != next);
            }
            self.generation = self.generation.wrapping_add(1);
        }
    }

    pub(in crate::daemon) fn refresh_v3(&mut self, client: &mut FsaV3Client) -> Result<(), String> {
        let mut pkt = RmaPacketBuilder::new(false, false, 1);
        pkt.add_read(ADDR_BASE_DIRECTION, 8);
        pkt.add_read(ADDR_CTRL_POS_KP, 12);
        pkt.add_read(ADDR_FUNC_FRICTION_COMP, 4);
        pkt.add_read(ADDR_MOTOR_NPP, 7);
        pkt.add_read(ADDR_RT_PID_P_KP, 8);
        pkt.add_read(ADDR_RT_TIMEOUT_MS, 1);
        let _ = client.exchange_rmaio(&pkt.finish(), Duration::from_millis(220));

        let mut staged = Vec::with_capacity(V3_SPECS.len());
        self.saved_values.clear();
        for spec in V3_SPECS {
            let raw = client.mem[spec.addr as usize];
            let val = decode_word(spec.kind, raw);
            if spec.writable {
                self.saved_values.insert(spec.id.to_owned(), val);
            }
            let integer = spec.kind != FsaWordKind::F32;
            staged.push(make_entry(
                spec.id,
                &format!("RMA:{}", spec.addr),
                spec.label,
                spec.page,
                spec.group,
                spec.layer,
                spec.unit,
                spec.min,
                spec.max,
                spec.step,
                integer,
                spec.writable,
                spec.requires_disabled,
                val,
                spec.writable.then_some(val),
            ));
        }
        self.entries = staged;
        self.failed = false;
        self.generation = self.generation.wrapping_add(1);
        Ok(())
    }

    pub(in crate::daemon) fn write_v3(
        &mut self,
        client: &mut FsaV3Client,
        key: &str,
        value: f64,
        enabled: bool,
    ) -> Result<String, String> {
        let spec = V3_SPECS
            .iter()
            .find(|s| s.id == key)
            .ok_or_else(|| format!("未知 FSA v3 参数: {key}"))?;
        if !spec.writable {
            return Err(format!("参数 {} 为只读项", spec.label));
        }
        if spec.requires_disabled && enabled {
            return Err(format!("修改 {} 前请先失能执行器", spec.label));
        }
        if !(spec.min..=spec.max).contains(&value) {
            return Err(format!(
                "参数 {} 超出范围 [{}, {}]",
                spec.label, spec.min, spec.max
            ));
        }
        let word = encode_word(spec.kind, value);
        client.write_words(spec.addr, &[word], spec.direct_rt)?;
        self.update_cached(spec.id, value);
        Ok(format!("已写入 {} = {}", spec.label, value))
    }

    pub(in crate::daemon) fn save_v3(
        &mut self,
        client: &mut FsaV3Client,
        enabled: bool,
    ) -> Result<String, String> {
        if enabled {
            return Err("保存 FSA v3 参数至 Flash 前请先失能执行器".into());
        }
        client.save_parameters()?;
        for entry in &mut self.entries {
            if entry["writable"] == true {
                entry["savedValue"] = entry["value"].clone();
                entry["modified"] = json!(false);
            }
        }
        self.generation = self.generation.wrapping_add(1);
        Ok("已将 FSA v3 参数掉电保存至 Flash (RMA 0 = 0x33333333)".into())
    }

    pub(in crate::daemon) fn refresh_v2(&mut self, client: &mut FsaV2Client) -> Result<(), String> {
        let _ = client.refresh_root_and_config();
        let _ = client.refresh_pid_pd();
        if let Ok(pid_json) = client.ctrl_request(
            &json!({
                "property": "CTRL_GET_PID_PARAM_IMM",
                "method": "GET",
                "reqTarget": "/pid_param_imm"
            }),
            Duration::from_millis(250),
        ) {
            if let Some(v) = pid_json
                .get("control_position_kp_imm")
                .and_then(Value::as_f64)
            {
                client.pid_pd[0] = v as f32;
            }
            if let Some(v) = pid_json
                .get("control_velocity_kp_imm")
                .and_then(Value::as_f64)
            {
                client.pid_pd[1] = v as f32;
            }
            if let Some(v) = pid_json
                .get("control_velocity_ki_imm")
                .and_then(Value::as_f64)
            {
                client.pid_pd[2] = v as f32;
            }
            if let Some(v) = pid_json.get("control_PD_kp_imm").and_then(Value::as_f64) {
                client.pid_pd[3] = v as f32;
            }
            if let Some(v) = pid_json.get("control_PD_kd_imm").and_then(Value::as_f64) {
                client.pid_pd[4] = v as f32;
            }
        }

        let mut staged = Vec::with_capacity(V2_SPECS.len());
        self.saved_values.clear();
        for spec in V2_SPECS {
            let val = match spec.id {
                "fsa2.pos_kp" => f64::from(client.pid_pd[0]),
                "fsa2.vel_kp" => f64::from(client.pid_pd[1]),
                "fsa2.vel_ki" => f64::from(client.pid_pd[2]),
                "fsa2.pd_kp" => f64::from(client.pid_pd[3]),
                "fsa2.pd_kd" => f64::from(client.pid_pd[4]),
                "fsa2.max_speed" => client.ctrl_config.motor_max_speed,
                "fsa2.max_acc" => client.ctrl_config.motor_max_acceleration,
                "fsa2.max_current" => client.ctrl_config.motor_max_current,
                "fsa2.ratio" => client.ctrl_config.actuator_reduction_ratio,
                "fsa2.direction" => f64::from(client.ctrl_config.actuator_direction),
                "fsa2.motor_type" => f64::from(client.ctrl_config.motor_type),
                _ => 0.0,
            };
            if spec.writable {
                self.saved_values.insert(spec.id.to_owned(), val);
            }
            staged.push(make_entry(
                spec.id,
                spec.id,
                spec.label,
                spec.page,
                spec.group,
                spec.layer,
                spec.unit,
                spec.min,
                spec.max,
                spec.step,
                spec.integer,
                spec.writable,
                spec.requires_disabled,
                val,
                spec.writable.then_some(val),
            ));
        }
        self.entries = staged;
        self.failed = false;
        self.generation = self.generation.wrapping_add(1);
        Ok(())
    }

    pub(in crate::daemon) fn write_v2(
        &mut self,
        client: &mut FsaV2Client,
        key: &str,
        value: f64,
        enabled: bool,
    ) -> Result<String, String> {
        let spec = V2_SPECS
            .iter()
            .find(|s| s.id == key)
            .ok_or_else(|| format!("未知 FSA v2 参数: {key}"))?;
        if !spec.writable {
            return Err(format!("参数 {} 为只读项", spec.label));
        }
        if spec.requires_disabled && enabled {
            return Err(format!("修改 {} 前请先失能执行器", spec.label));
        }
        if !(spec.min..=spec.max).contains(&value) {
            return Err(format!(
                "参数 {} 超出范围 [{}, {}]",
                spec.label, spec.min, spec.max
            ));
        }
        match spec.id {
            "fsa2.pos_kp" => {
                client.set_pid_imm(value as f32, client.pid_pd[1], client.pid_pd[2])?;
            }
            "fsa2.vel_kp" => {
                client.set_pid_imm(client.pid_pd[0], value as f32, client.pid_pd[2])?;
            }
            "fsa2.vel_ki" => {
                client.set_pid_imm(client.pid_pd[0], client.pid_pd[1], value as f32)?;
            }
            "fsa2.pd_kp" => {
                client.set_pd_imm(value as f32, client.pid_pd[4])?;
            }
            "fsa2.pd_kd" => {
                client.set_pd_imm(client.pid_pd[3], value as f32)?;
            }
            "fsa2.max_speed" | "fsa2.max_acc" | "fsa2.max_current" => {
                if spec.id == "fsa2.max_speed" {
                    client.ctrl_config.motor_max_speed = value;
                } else if spec.id == "fsa2.max_acc" {
                    client.ctrl_config.motor_max_acceleration = value;
                } else {
                    client.ctrl_config.motor_max_current = value;
                }
                client.ctrl_request(
                    &json!({
                        "property": "CTRL_SET_CONTROL_PARAM_IMM",
                        "method": "SET",
                        "reqTarget": "/control_param_imm",
                        "reply_enable": true,
                        "motor_max_speed_imm": client.ctrl_config.motor_max_speed,
                        "motor_max_acceleration_imm": client.ctrl_config.motor_max_acceleration,
                        "motor_max_current_imm": client.ctrl_config.motor_max_current
                    }),
                    Duration::from_millis(300),
                )?;
            }
            _ => {}
        }
        self.update_cached(spec.id, value);
        Ok(format!("已写入 {} = {}", spec.label, value))
    }

    pub(in crate::daemon) fn save_v2(
        &mut self,
        client: &mut FsaV2Client,
        enabled: bool,
    ) -> Result<String, String> {
        if enabled {
            return Err("保存 FSA v2 参数至 Flash 前请先失能执行器".into());
        }
        client.save_parameters()?;
        for entry in &mut self.entries {
            if entry["writable"] == true {
                entry["savedValue"] = entry["value"].clone();
                entry["modified"] = json!(false);
            }
        }
        self.generation = self.generation.wrapping_add(1);
        Ok("已将 FSA v2 控制参数保存至驱动芯片 Flash".into())
    }
}
