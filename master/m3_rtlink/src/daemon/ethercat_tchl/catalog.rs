use super::{TchlDeviceInfo, TchlPdoLayout};
use crate::daemon::motion::catalog::Catalog;
use crate::profile::DeviceProfile;
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum SdoDataType {
    U16,
    I16,
    U32,
    I32,
    BoolU16,
}

impl SdoDataType {
    pub(in crate::daemon) fn decode_raw(self, bytes: &[u8]) -> Option<f64> {
        match self {
            Self::U16 | Self::BoolU16 if bytes.len() >= 2 => {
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
            Self::BoolU16 => {
                let v = if rounded != 0.0 { 1u16 } else { 0u16 };
                v.to_le_bytes().to_vec()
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
    pub(in crate::daemon) requires_reboot: bool,
    pub(in crate::daemon) options: &'static [(&'static str, &'static str)],
}

const OPT_SWITCH: &[(&str, &str)] = &[("0", "关闭"), ("1", "开启")];
const OPT_GAIN_MODE: &[(&str, &str)] = &[("0", "手动模式"), ("1", "半自动"), ("2", "自动")];
const OPT_VEL_SMOOTH: &[(&str, &str)] = &[
    ("0", "Pr5.12 低通滤波"),
    ("1", "2 次平滑"),
    ("2", "4 次平滑"),
    ("3", "8 次平滑"),
    ("4", "16 次平滑"),
];
const OPT_STOP_MODE: &[(&str, &str)] = &[
    ("0", "自由停车"),
    ("1", "0x6084 减速停止"),
    ("2", "0x6085 急停减速"),
];
const OPT_DIRECTION: &[(&str, &str)] = &[("0", "正向"), ("1", "反向")];
const OPT_BRAKE_FORCE: &[(&str, &str)] = &[("0", "关闭抱闸"), ("128", "强制打开抱闸")];
const OPT_POS_MODE: &[(&str, &str)] = &[("0", "上电位置为 0"), ("2", "上电绝对位置")];
const OPT_OUT_VEL_MODE: &[(&str, &str)] = &[
    ("0", "输出端不计算速度"),
    ("1", "输出端计算速度"),
    ("2", "全闭环 0x606C 用输出端"),
];

pub(in crate::daemon) const SDO_SPECS: &[SdoSpec] = &[
    SdoSpec {
        id: "tchl.3500",
        index: 0x3500,
        subindex: 0,
        label: "位置环比例增益 KPP (Pr5.00)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "rad/s",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 1.0,
        max: 2000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3501",
        index: 0x3501,
        subindex: 0,
        label: "速度环比例增益 KVP (Pr5.01)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "rad/s",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.1,
        max: 5000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3502",
        index: 0x3502,
        subindex: 0,
        label: "速度环积分时间常数 (Pr5.02)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.1,
        max: 3000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3503",
        index: 0x3503,
        subindex: 0,
        label: "增益调整模式 (Pr5.03)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 2.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_GAIN_MODE,
    },
    SdoSpec {
        id: "tchl.3504",
        index: 0x3504,
        subindex: 0,
        label: "速度前馈增益 (Pr5.04)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 100.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3505",
        index: 0x3505,
        subindex: 0,
        label: "速度前馈滤波时间 (Pr5.05)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 2.0,
        max: 100.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3506",
        index: 0x3506,
        subindex: 0,
        label: "力矩前馈增益 (Pr5.06)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 100.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3507",
        index: 0x3507,
        subindex: 0,
        label: "力矩前馈滤波时间 (Pr5.07)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 2.0,
        max: 100.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3508",
        index: 0x3508,
        subindex: 0,
        label: "位置指令一阶滤波 (Pr5.08)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 6553.5,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3509",
        index: 0x3509,
        subindex: 0,
        label: "位置指令平滑滤波 (Pr5.09)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 128.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.350B",
        index: 0x350B,
        subindex: 0,
        label: "电流指令低通滤波 (Pr5.11)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 0.01,
        min: 0.0,
        max: 100.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.350C",
        index: 0x350C,
        subindex: 0,
        label: "速度反馈低通滤波 (Pr5.12)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 0.01,
        min: 0.0,
        max: 20.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.350D",
        index: 0x350D,
        subindex: 0,
        label: "速度反馈平滑滤波 (Pr5.13)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 4.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_VEL_SMOOTH,
    },
    SdoSpec {
        id: "tchl.350F",
        index: 0x350F,
        subindex: 0,
        label: "负载惯量比 (Pr5.15)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 0.01,
        min: 0.01,
        max: 655.35,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3516",
        index: 0x3516,
        subindex: 0,
        label: "PDFF 控制系数 (Pr5.22)",
        page: "增益与滤波",
        group: "位置与速度增益",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 100.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3900",
        index: 0x3900,
        subindex: 0,
        label: "低频抑制频率 (Pr9.00)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "Hz",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 100.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3901",
        index: 0x3901,
        subindex: 0,
        label: "低频抑制增益 (Pr9.01)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 100.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.390C",
        index: 0x390C,
        subindex: 0,
        label: "高频抑制频率 (Pr9.12)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "Hz",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 5000.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.390D",
        index: 0x390D,
        subindex: 0,
        label: "高频抑制宽度 (Pr9.13)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 1000.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.390E",
        index: 0x390E,
        subindex: 0,
        label: "高频抑制深度 (Pr9.14)",
        page: "增益与滤波",
        group: "滤波与抑制",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 1000.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3C00",
        index: 0x3C00,
        subindex: 0,
        label: "外置力矩传感器开关 (PrC.00)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::BoolU16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: OPT_SWITCH,
    },
    SdoSpec {
        id: "tchl.3C01",
        index: 0x3C01,
        subindex: 0,
        label: "力矩闭环开关 (PrC.01)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::BoolU16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: OPT_SWITCH,
    },
    SdoSpec {
        id: "tchl.3C04",
        index: 0x3C04,
        subindex: 0,
        label: "力矩环比例增益 (PrC.04)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3C05",
        index: 0x3C05,
        subindex: 0,
        label: "力矩环积分增益 (PrC.05)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3C06",
        index: 0x3C06,
        subindex: 0,
        label: "力矩环微分增益 (PrC.06)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3C07",
        index: 0x3C07,
        subindex: 0,
        label: "力矩环前馈增益 (PrC.07)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 1000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3C08",
        index: 0x3C08,
        subindex: 0,
        label: "力矩环低通滤波 (PrC.08)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 1000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3C0D",
        index: 0x3C0D,
        subindex: 0,
        label: "力矩环输出限幅 (PrC.13)",
        page: "力矩与 MIT",
        group: "力矩闭环",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 210.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6072",
        index: 0x6072,
        subindex: 0,
        label: "最大力矩限制 (0x6072)",
        page: "力矩与 MIT",
        group: "力矩限制",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 350.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.60E0",
        index: 0x60E0,
        subindex: 0,
        label: "正向力矩限制 (0x60E0)",
        page: "力矩与 MIT",
        group: "力矩限制",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 350.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.60E1",
        index: 0x60E1,
        subindex: 0,
        label: "负向力矩限制 (0x60E1)",
        page: "力矩与 MIT",
        group: "力矩限制",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.0,
        max: 350.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6087",
        index: 0x6087,
        subindex: 0,
        label: "力矩斜率 (0x6087)",
        page: "力矩与 MIT",
        group: "力矩限制",
        layer: "控制",
        unit: "%/s",
        data_type: SdoDataType::U32,
        scale: 0.1,
        min: 0.0,
        max: 100000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.312E",
        index: 0x312E,
        subindex: 0,
        label: "正转最大力矩限制 (Pr1.46)",
        page: "力矩与 MIT",
        group: "力矩限制",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.5,
        max: 350.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.312F",
        index: 0x312F,
        subindex: 0,
        label: "反转最大力矩限制 (Pr1.47)",
        page: "力矩与 MIT",
        group: "力矩限制",
        layer: "控制",
        unit: "%",
        data_type: SdoDataType::U16,
        scale: 0.1,
        min: 0.5,
        max: 350.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.607F",
        index: 0x607F,
        subindex: 0,
        label: "最大轮廓速度 / 力矩限速 (0x607F)",
        page: "运动与抱闸",
        group: "轮廓参数",
        layer: "运动",
        unit: "puu/s",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6081",
        index: 0x6081,
        subindex: 0,
        label: "PP 轮廓速度 (0x6081)",
        page: "运动与抱闸",
        group: "轮廓参数",
        layer: "运动",
        unit: "puu/s",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6083",
        index: 0x6083,
        subindex: 0,
        label: "轮廓加速度 (0x6083)",
        page: "运动与抱闸",
        group: "轮廓参数",
        layer: "运动",
        unit: "puu/s²",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6084",
        index: 0x6084,
        subindex: 0,
        label: "轮廓减速度 (0x6084)",
        page: "运动与抱闸",
        group: "轮廓参数",
        layer: "运动",
        unit: "puu/s²",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6085",
        index: 0x6085,
        subindex: 0,
        label: "急停减速度 (0x6085)",
        page: "运动与抱闸",
        group: "轮廓参数",
        layer: "运动",
        unit: "puu/s²",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6065",
        index: 0x6065,
        subindex: 0,
        label: "跟踪误差窗口 (0x6065)",
        page: "运动与抱闸",
        group: "轮廓参数",
        layer: "运动",
        unit: "puu",
        data_type: SdoDataType::U32,
        scale: 1.0,
        min: 0.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6066",
        index: 0x6066,
        subindex: 0,
        label: "跟踪误差超时 (0x6066)",
        page: "运动与抱闸",
        group: "轮廓参数",
        layer: "运动",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.605A",
        index: 0x605A,
        subindex: 0,
        label: "急停选项 (0x605A)",
        page: "运动与抱闸",
        group: "停车与抱闸",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::I16,
        scale: 1.0,
        min: 0.0,
        max: 2.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_STOP_MODE,
    },
    SdoSpec {
        id: "tchl.605C",
        index: 0x605C,
        subindex: 0,
        label: "失能停车选项 (0x605C)",
        page: "运动与抱闸",
        group: "停车与抱闸",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::I16,
        scale: 1.0,
        min: 0.0,
        max: 2.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_STOP_MODE,
    },
    SdoSpec {
        id: "tchl.605E",
        index: 0x605E,
        subindex: 0,
        label: "二级故障停车选项 (0x605E)",
        page: "运动与抱闸",
        group: "停车与抱闸",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::I16,
        scale: 1.0,
        min: 0.0,
        max: 2.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_STOP_MODE,
    },
    SdoSpec {
        id: "tchl.3104",
        index: 0x3104,
        subindex: 0,
        label: "电机方向取反 (Pr1.04)",
        page: "运动与抱闸",
        group: "停车与抱闸",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: OPT_DIRECTION,
    },
    SdoSpec {
        id: "tchl.3136",
        index: 0x3136,
        subindex: 0,
        label: "使能后接收指令延迟 (Pr1.54)",
        page: "运动与抱闸",
        group: "停车与抱闸",
        layer: "运动",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 500.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3137",
        index: 0x3137,
        subindex: 0,
        label: "抱闸闭合失能延迟 (Pr1.55)",
        page: "运动与抱闸",
        group: "停车与抱闸",
        layer: "运动",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 500.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.381E",
        index: 0x381E,
        subindex: 0,
        label: "强制抱闸控制 (Pr8.30)",
        page: "运动与抱闸",
        group: "停车与抱闸",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 128.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: OPT_BRAKE_FORCE,
    },
    SdoSpec {
        id: "tchl.3D00",
        index: 0x3D00,
        subindex: 0,
        label: "输出端全闭环功能 (PrD.00)",
        page: "编码器与限位",
        group: "全闭环与编码器",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::BoolU16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: OPT_SWITCH,
    },
    SdoSpec {
        id: "tchl.3D01",
        index: 0x3D01,
        subindex: 0,
        label: "全闭环低通滤波等级 (PrD.01)",
        page: "编码器与限位",
        group: "全闭环与编码器",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 2048.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3D06",
        index: 0x3D06,
        subindex: 0,
        label: "模块减速比 (PrD.06)",
        page: "编码器与限位",
        group: "全闭环与编码器",
        layer: "硬件",
        unit: ":1",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 1.0,
        max: 512.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3D07",
        index: 0x3D07,
        subindex: 0,
        label: "输出端速度反馈模式 (PrD.07)",
        page: "编码器与限位",
        group: "全闭环与编码器",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 2.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: OPT_OUT_VEL_MODE,
    },
    SdoSpec {
        id: "tchl.3D08",
        index: 0x3D08,
        subindex: 0,
        label: "输出端速度滤波周期 (PrD.08)",
        page: "编码器与限位",
        group: "全闭环与编码器",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 1.0,
        max: 6.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.381C",
        index: 0x381C,
        subindex: 0,
        label: "上电位置反馈模式 (Pr8.28)",
        page: "编码器与限位",
        group: "全闭环与编码器",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 2.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: OPT_POS_MODE,
    },
    SdoSpec {
        id: "tchl.382E",
        index: 0x382E,
        subindex: 0,
        label: "置零偏移值 (Pr8.46)",
        page: "编码器与限位",
        group: "全闭环与编码器",
        layer: "硬件",
        unit: "ppr",
        data_type: SdoDataType::I32,
        scale: 1.0,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3809",
        index: 0x3809,
        subindex: 0,
        label: "软限位开关 (Pr8.09)",
        page: "编码器与限位",
        group: "软限位",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::BoolU16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_SWITCH,
    },
    SdoSpec {
        id: "tchl.607D.01",
        index: 0x607D,
        subindex: 1,
        label: "负向软限位 (0x607D:01)",
        page: "编码器与限位",
        group: "软限位",
        layer: "硬件",
        unit: "puu",
        data_type: SdoDataType::I32,
        scale: 1.0,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.607D.02",
        index: 0x607D,
        subindex: 2,
        label: "正向软限位 (0x607D:02)",
        page: "编码器与限位",
        group: "软限位",
        layer: "硬件",
        unit: "puu",
        data_type: SdoDataType::I32,
        scale: 1.0,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3113",
        index: 0x3113,
        subindex: 0,
        label: "超程保护减速时间 (Pr1.19)",
        page: "编码器与限位",
        group: "软限位",
        layer: "硬件",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 1.0,
        max: 30000.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3827",
        index: 0x3827,
        subindex: 0,
        label: "母线过压阈值 (Pr8.39, 0=59V)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "V",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 550.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3829",
        index: 0x3829,
        subindex: 0,
        label: "驱动器温度警告阈值 (Pr8.41)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "°C",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 125.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.382A",
        index: 0x382A,
        subindex: 0,
        label: "驱动器温度故障阈值 (Pr8.42)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "°C",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 125.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.382B",
        index: 0x382B,
        subindex: 0,
        label: "电机过热警告阈值 (Pr8.43)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "°C",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 125.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.382C",
        index: 0x382C,
        subindex: 0,
        label: "电机过热故障阈值 (Pr8.44)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "°C",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 125.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3825",
        index: 0x3825,
        subindex: 0,
        label: "堵转保护开关 (Pr8.37)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::BoolU16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_SWITCH,
    },
    SdoSpec {
        id: "tchl.3823",
        index: 0x3823,
        subindex: 0,
        label: "堵转电流阈值 (Pr8.35)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3824",
        index: 0x3824,
        subindex: 0,
        label: "堵转检测时间 (Pr8.36)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 1000.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3828",
        index: 0x3828,
        subindex: 0,
        label: "飞车保护开关 (Pr8.40)",
        page: "保护与通信",
        group: "保护阈值",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::BoolU16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: OPT_SWITCH,
    },
    SdoSpec {
        id: "tchl.3708",
        index: 0x3708,
        subindex: 0,
        label: "ECAT 0x1A 报警延时 (Pr7.08)",
        page: "保护与通信",
        group: "EtherCAT 通信",
        layer: "保护",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 1.0,
        max: 65535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3709",
        index: 0x3709,
        subindex: 0,
        label: "位置环与 DC 同步开关 (Pr7.09)",
        page: "保护与通信",
        group: "EtherCAT 通信",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::BoolU16,
        scale: 1.0,
        min: 0.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: OPT_SWITCH,
    },
    SdoSpec {
        id: "tchl.370A",
        index: 0x370A,
        subindex: 0,
        label: "网线断线报警阈值 (Pr7.10)",
        page: "保护与通信",
        group: "EtherCAT 通信",
        layer: "保护",
        unit: "ms",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 10.0,
        max: 65535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.10F1.02",
        index: 0x10F1,
        subindex: 2,
        label: "同步错误计数上限 (0x10F1:02)",
        page: "保护与通信",
        group: "EtherCAT 通信",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: true,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6075",
        index: 0x6075,
        subindex: 0,
        label: "电机额定电流 (0x6075)",
        page: "设备信息",
        group: "铭牌与诊断",
        layer: "硬件",
        unit: "A",
        data_type: SdoDataType::U32,
        scale: 0.001,
        min: 0.0,
        max: 1000.0,
        integer: false,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.6076",
        index: 0x6076,
        subindex: 0,
        label: "电机额定力矩 (0x6076)",
        page: "设备信息",
        group: "铭牌与诊断",
        layer: "硬件",
        unit: "N·m",
        data_type: SdoDataType::U32,
        scale: 0.001,
        min: 0.0,
        max: 1000.0,
        integer: false,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.3020",
        index: 0x3020,
        subindex: 0,
        label: "程序版本号 (Pr0.32)",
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
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.302E",
        index: 0x302E,
        subindex: 0,
        label: "硬件版本 (Pr0.46)",
        page: "设备信息",
        group: "铭牌与诊断",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.302C",
        index: 0x302C,
        subindex: 0,
        label: "伺服错误码 (Pr0.44)",
        page: "设备信息",
        group: "铭牌与诊断",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "tchl.302D",
        index: 0x302D,
        subindex: 0,
        label: "EtherCAT 报警码 (Pr0.45)",
        page: "设备信息",
        group: "铭牌与诊断",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        scale: 1.0,
        min: 0.0,
        max: 65535.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
];

pub(in crate::daemon) fn spec_index(id: &str) -> Option<usize> {
    SDO_SPECS.iter().position(|s| s.id == id)
}

pub(in crate::daemon) fn format_sdo_entry(spec: &SdoSpec, value: f64, saved: Option<f64>) -> Value {
    let val_json = if spec.data_type == SdoDataType::BoolU16 {
        json!(if value != 0.0 { 1 } else { 0 })
    } else if spec.integer {
        json!(value.round() as i64)
    } else {
        let rounded = (value * 10_000.0).round() / 10_000.0;
        json!(rounded)
    };
    let saved_json = saved.map_or(Value::Null, |sv| {
        if spec.data_type == SdoDataType::BoolU16 {
            json!(if sv != 0.0 { 1 } else { 0 })
        } else if spec.integer {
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
    let ty_str = if spec.data_type == SdoDataType::BoolU16 {
        "bool"
    } else {
        "f32"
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
        "type": ty_str,
        "unit": spec.unit,
        "step": spec.scale,
        "options": if opts.is_empty() { Value::Null } else { Value::Object(opts) },
        "integer": spec.integer,
        "min": spec.min,
        "max": spec.max,
        "value": val_json,
        "activeValue": if spec.requires_reboot { saved_json.clone() } else { Value::Null },
        "savedValue": saved_json,
        "modified": modified,
        "requiresDisabled": spec.requires_disabled,
        "requiresReboot": spec.requires_reboot,
        "writable": spec.writable,
        "readback": !spec.writable,
        "preview": false,
        "hidden": false
    })
}

pub(in crate::daemon) fn build_modes(
    info: &TchlDeviceInfo,
    has_rx_3c18: bool,
) -> (Vec<Value>, Map<String, Value>, Catalog) {
    let vel_span = (info.max_output_vel_rad_s.clamp(0.5, 50.0) * 100.0).round() / 100.0;
    let torque_span = (info.output_rated_torque_nm.clamp(0.5, 500.0) * 100.0).round() / 100.0;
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
            "value": 9,
            "label": "CSV",
            "note": "周期同步速度",
            "unit": "rad/s",
            "defaultSpan": vel_span,
            "quantity": "velocity",
            "velocityFeedforward": false,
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
        json!({
            "value": 1,
            "label": "PP",
            "note": "轮廓位置",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }),
        json!({
            "value": 3,
            "label": "PV",
            "note": "轮廓速度",
            "unit": "rad/s",
            "defaultSpan": vel_span,
            "quantity": "velocity",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }),
        json!({
            "value": 4,
            "label": "PT",
            "note": "轮廓力矩",
            "unit": "N·m",
            "defaultSpan": torque_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }),
    ];
    if info.torque_sensor_enabled && has_rx_3c18 {
        options.push(json!({
            "value": -1,
            "label": "力矩闭环",
            "note": "传感器力矩控制",
            "unit": "N·m",
            "defaultSpan": torque_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }));
    }
    if info.mit_supported {
        options.push(json!({
            "value": -6,
            "label": "MIT",
            "note": "阻抗控制",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": true,
            "effortFeedforward": true
        }));
    }

    let mut labels = Map::new();
    labels.insert("0".into(), json!("未设置"));
    labels.insert("1".into(), json!("PP"));
    labels.insert("3".into(), json!("PV"));
    labels.insert("4".into(), json!("PT"));
    labels.insert("6".into(), json!("HM"));
    labels.insert("8".into(), json!("CSP"));
    labels.insert("9".into(), json!("CSV"));
    labels.insert("10".into(), json!("CST"));
    labels.insert("-1".into(), json!("力矩闭环"));
    labels.insert("-6".into(), json!("MIT"));

    let mut synth = DeviceProfile::default();
    synth.panels.push(json!({
        "widgets": [
            { "bind": "rxpdo.mode", "options": options },
            { "bind": "rxpdo.target", "max": torque_span.max(vel_span) }
        ]
    }));
    let catalog = Catalog::from_profile(&synth);
    (options, labels, catalog)
}

pub(in crate::daemon) fn build_txpdo_entries(
    info: &TchlDeviceInfo,
    layout: &TchlPdoLayout,
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    let mut entries = vec![
        json!({ "id": "output_position_rad", "label": "输出轴位置", "group": "输出轴", "type": "f32", "unit": "rad", "binding": if layout.has_tx(0x4007, 0) { "0x4007:00" } else { "0x6064:00" } }),
        json!({ "id": "output_velocity_rad_s", "label": "输出轴速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "binding": if layout.has_tx(0x4008, 0) { "0x4008:00" } else { "0x606C:00" } }),
    ];
    if info.torque_sensor_enabled && (layout.has_tx(0x3C1A, 0) || layout.has_tx(0x303A, 0)) {
        let bind = if layout.has_tx(0x3C1A, 0) {
            "0x3C1A:00"
        } else {
            "0x303A:00"
        };
        entries.push(json!({ "id": "load_torque_nm", "label": "负载力矩", "group": "输出轴", "type": "f32", "unit": "N·m", "binding": bind }));
    }
    if layout.has_tx(0x6077, 0) {
        entries.push(json!({ "id": "em_torque_nm", "label": "电磁力矩", "group": "输出轴", "type": "f32", "unit": "N·m", "binding": "0x6077:00" }));
    }
    entries.push(json!({ "id": "motor_position_rad", "label": "电机轴位置", "group": "电机轴", "type": "f32", "unit": "rad", "binding": "0x6064:00" }));
    entries.push(json!({ "id": "motor_velocity_rpm", "label": "电机轴速度", "group": "电机轴", "type": "f32", "unit": "rpm", "binding": "0x606C:00" }));
    if layout.has_tx(0x300C, 0) || layout.has_tx(0x6077, 0) {
        let bind = if layout.has_tx(0x300C, 0) {
            "0x300C:00"
        } else {
            "0x6077:00"
        };
        entries.push(json!({ "id": "phase_current_rms_a", "label": "相电流有效值", "group": "电流电压", "type": "f32", "unit": "A", "binding": bind }));
    }
    if layout.has_tx(0x6079, 0) || layout.has_tx(0x300B, 0) {
        let bind = if layout.has_tx(0x6079, 0) {
            "0x6079:00"
        } else {
            "0x300B:00"
        };
        entries.push(json!({ "id": "bus_voltage_v", "label": "母线电压", "group": "电流电压", "type": "f32", "unit": "V", "binding": bind }));
    }
    if layout.has_tx(0x300F, 0) {
        entries.push(json!({ "id": "inverter_temp_c", "label": "驱动板温度", "group": "温度", "type": "f32", "unit": "°C", "binding": "0x300F:00" }));
    }
    if layout.has_tx(0x3009, 0) || layout.has_tx(0x3008, 0) {
        let bind = if layout.has_tx(0x3009, 0) {
            "0x3009:00"
        } else {
            "0x3008:00"
        };
        entries.push(json!({ "id": "motor_temp_c", "label": "电机温度", "group": "温度", "type": "f32", "unit": "°C", "binding": bind }));
    }
    entries.extend([
        json!({ "id": "feedback_mode", "label": "控制模式", "group": "状态", "type": "i8", "unit": "", "options": mode_labels, "binding": "0x6061:00" }),
        json!({ "id": "statusword", "label": "状态字", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x6041:00" }),
        json!({ "id": "error_code", "label": "故障码", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x603F:00" }),
    ]);
    entries
}

pub(in crate::daemon) fn build_rxpdo_entries(
    mit_mapped: bool,
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    let mut entries = vec![
        json!({ "id": "rx_output_position_rad", "label": "输出轴目标位置", "group": "输出轴", "type": "f32", "unit": "rad", "binding": if mit_mapped { "0x4000:00" } else { "0x607A:00" } }),
        json!({ "id": "rx_output_velocity_rad_s", "label": "输出轴目标速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "binding": if mit_mapped { "0x4001:00" } else { "0x60FF:00" } }),
        json!({ "id": "rx_torque_nm", "label": "输出轴目标力矩", "group": "输出轴", "type": "f32", "unit": "N·m", "binding": if mit_mapped { "0x4002:00" } else { "0x6071:00" } }),
        json!({ "id": "rx_mode", "label": "控制模式", "group": "状态", "type": "i8", "unit": "", "options": mode_labels, "binding": "0x6060:00" }),
        json!({ "id": "rx_controlword", "label": "控制字", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x6040:00" }),
    ];
    if mit_mapped {
        entries.push(json!({ "id": "rx_pd_kp", "label": "MIT Kp", "group": "调参", "type": "f32", "unit": "", "binding": "0x4003:00" }));
        entries.push(json!({ "id": "rx_pd_kd", "label": "MIT Kd", "group": "调参", "type": "f32", "unit": "", "binding": "0x4004:00" }));
    }
    entries
}

pub(in crate::daemon) fn build_host_command_entries(
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    vec![
        json!({ "id": "cmd_output_position_rad", "label": "输出轴目标位置", "group": "输出轴", "type": "f32", "unit": "rad", "binding": "0x607A:00" }),
        json!({ "id": "cmd_output_velocity_rad_s", "label": "输出轴目标速度", "group": "输出轴", "type": "f32", "unit": "rad/s", "binding": "0x60FF:00" }),
        json!({ "id": "cmd_torque_nm", "label": "输出轴目标力矩", "group": "输出轴", "type": "f32", "unit": "N·m", "binding": "0x6071:00" }),
        json!({ "id": "cmd_mode", "label": "控制模式", "group": "状态", "type": "i8", "unit": "", "options": mode_labels, "binding": "0x6060:00" }),
        json!({ "id": "cmd_controlword", "label": "控制字", "group": "状态", "type": "u16", "unit": "", "format": "hex", "binding": "0x6040:00" }),
    ]
}

pub(in crate::daemon) fn build_tuning_groups(info: &TchlDeviceInfo) -> Vec<Value> {
    let mut groups = vec![
        json!({
            "label": "位置环",
            "modes": [1, 8],
            "keys": ["tchl.3500"],
            "anchors": { "tchl.3500": 50.0 }
        }),
        json!({
            "label": "速度环",
            "modes": [1, 8, 3, 9],
            "keys": ["tchl.3501", "tchl.3502", "tchl.3504"],
            "anchors": { "tchl.3501": 50.0, "tchl.3502": 50.0, "tchl.3504": 50.0 }
        }),
    ];
    if info.mit_supported {
        groups.push(json!({
            "label": "MIT 阻抗",
            "modes": [-6],
            "keys": ["tchl.4003", "tchl.4004"],
            "anchors": { "tchl.4003": 50.0, "tchl.4004": 5.0 }
        }));
    }
    if info.torque_sensor_enabled {
        groups.push(json!({
            "label": "力矩环",
            "modes": [-1],
            "keys": ["tchl.3C04", "tchl.3C05", "tchl.3C06", "tchl.3C07", "tchl.3C08", "tchl.3C0D"],
            "anchors": { "tchl.3C04": 200.0, "tchl.3C05": 200.0, "tchl.3C06": 50.0, "tchl.3C07": 200.0, "tchl.3C08": 50.0, "tchl.3C0D": 210.0 }
        }));
        let mut switched_modes = vec![4, 10];
        if info.mit_supported {
            switched_modes.push(-6);
        }
        groups.push(json!({
            "label": "力矩环",
            "modes": switched_modes,
            "enableKey": "tchl.3C01",
            "keys": ["tchl.3C04", "tchl.3C05", "tchl.3C06", "tchl.3C07", "tchl.3C08", "tchl.3C0D"],
            "anchors": { "tchl.3C04": 200.0, "tchl.3C05": 200.0, "tchl.3C06": 50.0, "tchl.3C07": 200.0, "tchl.3C08": 50.0, "tchl.3C0D": 210.0 }
        }));
    }
    groups
}

pub(in crate::daemon) fn build_mit_virtual_sdo_entries(kp: f64, kd: f64) -> [Value; 2] {
    [
        json!({
            "id": "tchl.4003",
            "name": "MIT Kp (0x4003)",
            "label": "Kp",
            "index": "0x4003",
            "page": "力矩与 MIT",
            "group": "MIT 阻抗",
            "layer": "控制",
            "section": "MIT 阻抗",
            "type": "f32",
            "unit": "N·m/rad",
            "options": Value::Null,
            "integer": false,
            "min": 0.0,
            "max": 1000.0,
            "value": kp,
            "activeValue": kp,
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
            "id": "tchl.4004",
            "name": "MIT Kd (0x4004)",
            "label": "Kd",
            "index": "0x4004",
            "page": "力矩与 MIT",
            "group": "MIT 阻抗",
            "layer": "控制",
            "section": "MIT 阻抗",
            "type": "f32",
            "unit": "N·m·s/rad",
            "options": Value::Null,
            "integer": false,
            "min": 0.0,
            "max": 100.0,
            "value": kd,
            "activeValue": kd,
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

pub(in crate::daemon) fn build_workflows(info: &TchlDeviceInfo) -> Vec<Value> {
    let mut list = vec![json!({
        "id": "position_zero",
        "title": "当前位置置零",
        "subtitle": "将当前关节位置设为零点 (模式 35 立即生效; Pr8.01=5 需断电重启)",
        "actionLabel": "置零",
        "reActionLabel": "重新置零",
        "completedLabel": "已置零",
        "requiresConfirm": false,
        "variants": [
            {
                "id": "homing",
                "label": "回零置零",
                "tooltip": "回零模式 35 (0x6098=35), 立即生效"
            },
            {
                "id": "encoder",
                "label": "编码器清零",
                "tooltip": "输出编码器零位清零 (Pr8.01=5), 需断电重启生效"
            }
        ]
    })];
    if info.torque_sensor_enabled {
        list.push(json!({
            "id": "tchl_torque_zero",
            "title": "力矩传感器置零",
            "subtitle": "通过 Pr8.01=10 将内置力矩传感器当前读数置零",
            "actionLabel": "置零",
            "reActionLabel": "重新置零",
            "completedLabel": "已置零",
            "requiresConfirm": false
        }));
    }
    list.push(json!({
        "id": "encoder_fault_reset",
        "title": "编码器错误复位",
        "subtitle": "通过 Pr8.01=2 复位编码器电池错误 Er.019 / Er.01A",
        "actionLabel": "复位",
        "reActionLabel": "再次复位",
        "completedLabel": "已复位",
        "requiresConfirm": false
    }));
    list
}

pub(in crate::daemon) fn build_scope_profile(
    info: &TchlDeviceInfo,
    layout: &TchlPdoLayout,
    mit_mapped: bool,
) -> Value {
    let mut channels = vec![
        json!({ "id": "output_position_rad", "label": "Tx 输出轴位置", "group": "TxPDO · 输出轴", "unit": "rad", "axisGroup": "angle", "color": "#8B5CF6", "defaultVisible": false, "dashed": false }),
        json!({ "id": "output_velocity_rad_s", "label": "Tx 输出轴速度", "group": "TxPDO · 输出轴", "unit": "rad/s", "axisGroup": "velocity", "color": "#10B981", "defaultVisible": false, "dashed": false }),
    ];
    if info.torque_sensor_enabled && (layout.has_tx(0x3C1A, 0) || layout.has_tx(0x303A, 0)) {
        channels.push(json!({ "id": "load_torque_nm", "label": "Tx 负载力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#EF4444", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x6077, 0) {
        channels.push(json!({ "id": "em_torque_nm", "label": "Tx 电磁力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#D946EF", "defaultVisible": false, "dashed": false }));
    }
    channels.push(json!({ "id": "motor_position_rad", "label": "Tx 电机轴位置", "group": "TxPDO · 电机轴", "unit": "rad", "axisGroup": "angle", "color": "#EC4899", "defaultVisible": false, "dashed": false }));
    channels.push(json!({ "id": "motor_velocity_rpm", "label": "Tx 电机轴速度", "group": "TxPDO · 电机轴", "unit": "rpm", "axisGroup": "rpm", "color": "#14B8A6", "defaultVisible": false, "dashed": false }));
    let has_current = layout.has_tx(0x300C, 0) || layout.has_tx(0x6077, 0);
    if has_current {
        channels.push(json!({ "id": "phase_current_rms_a", "label": "Tx 相电流有效值", "group": "TxPDO · 电流电压", "unit": "A", "axisGroup": "current", "color": "#0EA5E9", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x6079, 0) || layout.has_tx(0x300B, 0) {
        channels.push(json!({ "id": "bus_voltage_v", "label": "Tx 母线电压", "group": "TxPDO · 电流电压", "unit": "V", "axisGroup": "voltage", "color": "#EAB308", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x300F, 0) {
        channels.push(json!({ "id": "inverter_temp_c", "label": "Tx 驱动板温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#94A3B8", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x3009, 0) || layout.has_tx(0x3008, 0) {
        channels.push(json!({ "id": "motor_temp_c", "label": "Tx 电机温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#FB7185", "defaultVisible": false, "dashed": false }));
    }
    channels.extend([
        json!({ "id": "rx_output_position_rad", "label": "Rx 输出轴位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#A78BFA", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_output_velocity_rad_s", "label": "Rx 输出轴速度", "group": "RxPDO · 实际接收", "unit": "rad/s", "axisGroup": "velocity", "color": "#34D399", "defaultVisible": false, "dashed": true }),
        json!({ "id": "rx_torque_nm", "label": "Rx 输出轴力矩", "group": "RxPDO · 实际接收", "unit": "N·m", "axisGroup": "torque", "color": "#F97316", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_output_position_rad", "label": "下发 输出轴位置", "group": "工作台 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#C084FC", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_output_velocity_rad_s", "label": "下发 输出轴速度", "group": "工作台 · 下发指令", "unit": "rad/s", "axisGroup": "velocity", "color": "#6EE7B7", "defaultVisible": false, "dashed": true }),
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
    if mit_mapped {
        channels.push(json!({ "id": "rx_pd_kp", "label": "Rx MIT Kp", "unit": "", "hidden": true, "dashed": true }));
        channels.push(json!({ "id": "rx_pd_kd", "label": "Rx MIT Kd", "unit": "", "hidden": true, "dashed": true }));
    }
    let trigger_ch = if has_current {
        "phase_current_rms_a"
    } else {
        "output_velocity_rad_s"
    };
    json!({
        "schema": "rtscope-profile/v1",
        "name": format!("TCHL · {}", info.display_model()),
        "axisGroups": {
            "current": { "title": "电流 (A)" },
            "velocity": { "title": "速度 (rad/s)" },
            "rpm": { "title": "速度 (rpm)" },
            "angle": { "title": "角度 (rad)" },
            "torque": { "title": "力矩 (N·m)" },
            "voltage": { "title": "母线电压 (V)" },
            "temp": { "title": "温度 (°C)" }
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
