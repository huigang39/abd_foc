use super::{YitaDeviceInfo, YitaPdoLayout};
use crate::daemon::motion::catalog::Catalog;
use crate::profile::DeviceProfile;
use serde_json::{Map, Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::daemon) enum SdoDataType {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    F32,
}

impl SdoDataType {
    pub(in crate::daemon) fn decode_raw(self, bytes: &[u8]) -> Option<f64> {
        match self {
            Self::U8 if !bytes.is_empty() => Some(f64::from(bytes[0])),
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
            Self::F32 if bytes.len() >= 4 => {
                let val = f32::from_le_bytes(bytes[..4].try_into().ok()?);
                val.is_finite().then(|| f64::from(val))
            }
            _ => None,
        }
    }

    pub(in crate::daemon) fn encode_raw(self, raw: f64) -> Result<Vec<u8>, String> {
        if !raw.is_finite() {
            return Err("参数数值无效".into());
        }
        if self == Self::F32 {
            let val = raw as f32;
            if !val.is_finite() {
                return Err("浮点参数超出 32 位表示范围".into());
            }
            return Ok(val.to_le_bytes().to_vec());
        }
        let rounded = raw.round();
        Ok(match self {
            Self::U8 => {
                if rounded < 0.0 || rounded > f64::from(u8::MAX) {
                    return Err("参数超出 8 位无符号范围".into());
                }
                vec![rounded as u8]
            }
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
            Self::F32 => unreachable!(),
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
    pub(in crate::daemon) step: f64,
    pub(in crate::daemon) min: f64,
    pub(in crate::daemon) max: f64,
    pub(in crate::daemon) integer: bool,
    pub(in crate::daemon) writable: bool,
    pub(in crate::daemon) requires_disabled: bool,
    pub(in crate::daemon) requires_reboot: bool,
    pub(in crate::daemon) options: &'static [(&'static str, &'static str)],
}

const OPT_DIRECTION_SIGN: &[(&str, &str)] = &[("-1", "反向 (-1)"), ("1", "正向 (+1)")];

pub(in crate::daemon) const SDO_SPECS: &[SdoSpec] = &[
    SdoSpec {
        id: "yita.2100",
        index: 0x2100,
        subindex: 0,
        label: "力矩位置环比例增益 Kp (0x2100)",
        page: "增益与前馈",
        group: "力矩位置速度环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2101",
        index: 0x2101,
        subindex: 0,
        label: "力矩速度环比例增益 Kp (0x2101)",
        page: "增益与前馈",
        group: "力矩位置速度环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2102",
        index: 0x2102,
        subindex: 0,
        label: "力矩速度环积分增益 Ki (0x2102)",
        page: "增益与前馈",
        group: "力矩位置速度环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2103",
        index: 0x2103,
        subindex: 0,
        label: "PD 比例增益 Kp (0x2103)",
        page: "增益与前馈",
        group: "PD 阻抗增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2104",
        index: 0x2104,
        subindex: 0,
        label: "PD 微分增益 Kd (0x2104)",
        page: "增益与前馈",
        group: "PD 阻抗增益",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2105",
        index: 0x2105,
        subindex: 0,
        label: "电流位置环比例增益 Kp (0x2105)",
        page: "增益与前馈",
        group: "电流位置速度环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2106",
        index: 0x2106,
        subindex: 0,
        label: "电流速度环比例增益 Kp (0x2106)",
        page: "增益与前馈",
        group: "电流位置速度环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2107",
        index: 0x2107,
        subindex: 0,
        label: "电流速度环积分增益 Ki (0x2107)",
        page: "增益与前馈",
        group: "电流位置速度环",
        layer: "控制",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2110",
        index: 0x2110,
        subindex: 0,
        label: "速度前馈 (0x2110)",
        page: "增益与前馈",
        group: "前馈参数",
        layer: "控制",
        unit: "rad/s",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: -10_000.0,
        max: 10_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2111",
        index: 0x2111,
        subindex: 0,
        label: "电流前馈 (0x2111)",
        page: "增益与前馈",
        group: "前馈参数",
        layer: "控制",
        unit: "A",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: -500.0,
        max: 500.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2112",
        index: 0x2112,
        subindex: 0,
        label: "力矩前馈 (0x2112)",
        page: "增益与前馈",
        group: "前馈参数",
        layer: "控制",
        unit: "N·m",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: -1_000.0,
        max: 1_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29A0",
        index: 0x29A0,
        subindex: 0,
        label: "方向符号 (0x29A0)",
        page: "模组与电机",
        group: "机械与编码器",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::I32,
        step: 1.0,
        min: -1.0,
        max: 1.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: OPT_DIRECTION_SIGN,
    },
    SdoSpec {
        id: "yita.29A1",
        index: 0x29A1,
        subindex: 0,
        label: "减速比 (0x29A1)",
        page: "模组与电机",
        group: "机械与编码器",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: 0.1,
        max: 1_000.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29AF",
        index: 0x29AF,
        subindex: 0,
        label: "电机相序 (0x29AF)",
        page: "模组与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 255.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29CC",
        index: 0x29CC,
        subindex: 0,
        label: "电机极对数 (0x29CC)",
        page: "模组与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 1.0,
        max: 128.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29CD",
        index: 0x29CD,
        subindex: 0,
        label: "电机相电阻 (0x29CD)",
        page: "模组与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "Ω",
        data_type: SdoDataType::F32,
        step: 0.001,
        min: 0.0,
        max: 100.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29CE",
        index: 0x29CE,
        subindex: 0,
        label: "电机直轴电感 Ld (0x29CE)",
        page: "模组与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "H",
        data_type: SdoDataType::F32,
        step: 0.00001,
        min: 0.0,
        max: 1.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29CF",
        index: 0x29CF,
        subindex: 0,
        label: "电机交轴电感 Lq (0x29CF)",
        page: "模组与电机",
        group: "电机本体参数",
        layer: "硬件",
        unit: "H",
        data_type: SdoDataType::F32,
        step: 0.00001,
        min: 0.0,
        max: 1.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29C9",
        index: 0x29C9,
        subindex: 0,
        label: "执行器型号配置 (0x29C9)",
        page: "模组与电机",
        group: "型号与通信",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29CB",
        index: 0x29CB,
        subindex: 0,
        label: "当前生效执行器型号 (0x29CB)",
        page: "模组与电机",
        group: "型号与通信",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29CA",
        index: 0x29CA,
        subindex: 0,
        label: "执行器有效字段掩码 (0x29CA)",
        page: "模组与电机",
        group: "型号与通信",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29C8",
        index: 0x29C8,
        subindex: 0,
        label: "通信模式 (0x29C8, 重启生效)",
        page: "模组与电机",
        group: "型号与通信",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 255.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: &[],
    },
    SdoSpec {
        id: "yita.29A2",
        index: 0x29A2,
        subindex: 0,
        label: "电流限制 (0x29A2, 重启生效)",
        page: "限位与轮廓",
        group: "运行限制",
        layer: "运动",
        unit: "A",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 500.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: &[],
    },
    SdoSpec {
        id: "yita.29A4",
        index: 0x29A4,
        subindex: 0,
        label: "速度限制 (0x29A4, 重启生效)",
        page: "限位与轮廓",
        group: "运行限制",
        layer: "运动",
        unit: "rad/s",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 1_000.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: &[],
    },
    SdoSpec {
        id: "yita.29A5",
        index: 0x29A5,
        subindex: 0,
        label: "加速度限制 (0x29A5, 重启生效)",
        page: "限位与轮廓",
        group: "运行限制",
        layer: "运动",
        unit: "rad/s²",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: &[],
    },
    SdoSpec {
        id: "yita.2A20",
        index: 0x2A20,
        subindex: 0,
        label: "减速度限制 (0x2A20, 重启生效)",
        page: "限位与轮廓",
        group: "运行限制",
        layer: "运动",
        unit: "rad/s²",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: true,
        options: &[],
    },
    SdoSpec {
        id: "yita.607D.01",
        index: 0x607D,
        subindex: 1,
        label: "软件位置负限位 (0x607D:01)",
        page: "限位与轮廓",
        group: "软件限位与插补",
        layer: "运动",
        unit: "rad",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: -100_000.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.607D.02",
        index: 0x607D,
        subindex: 2,
        label: "软件位置正限位 (0x607D:02)",
        page: "限位与轮廓",
        group: "软件限位与插补",
        layer: "运动",
        unit: "rad",
        data_type: SdoDataType::F32,
        step: 0.01,
        min: -100_000.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.6085",
        index: 0x6085,
        subindex: 0,
        label: "急停减速度 (0x6085)",
        page: "限位与轮廓",
        group: "软件限位与插补",
        layer: "运动",
        unit: "rad/s²",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 100_000.0,
        integer: false,
        writable: true,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.60C2.01",
        index: 0x60C2,
        subindex: 1,
        label: "插补周期数值 (0x60C2:01)",
        page: "限位与轮廓",
        group: "软件限位与插补",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::U8,
        step: 1.0,
        min: 0.0,
        max: 255.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.60C2.02",
        index: 0x60C2,
        subindex: 2,
        label: "插补周期指数 (0x60C2:02)",
        page: "限位与轮廓",
        group: "软件限位与插补",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::I8,
        step: 1.0,
        min: -128.0,
        max: 127.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29A9",
        index: 0x29A9,
        subindex: 0,
        label: "轮廓加加速度 (0x29A9)",
        page: "限位与轮廓",
        group: "轮廓规划只读",
        layer: "运动",
        unit: "rad/s³",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 1_000_000.0,
        integer: false,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29AA",
        index: 0x29AA,
        subindex: 0,
        label: "轮廓力矩上升率 (0x29AA)",
        page: "限位与轮廓",
        group: "轮廓规划只读",
        layer: "运动",
        unit: "N·m/s",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 1_000_000.0,
        integer: false,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2A21",
        index: 0x2A21,
        subindex: 0,
        label: "轮廓力矩下降率 (0x2A21)",
        page: "限位与轮廓",
        group: "轮廓规划只读",
        layer: "运动",
        unit: "N·m/s",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 1_000_000.0,
        integer: false,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29AB",
        index: 0x29AB,
        subindex: 0,
        label: "轮廓力矩变化率 (0x29AB)",
        page: "限位与轮廓",
        group: "轮廓规划只读",
        layer: "运动",
        unit: "N·m/s²",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: 0.0,
        max: 1_000_000.0,
        integer: false,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29AC",
        index: 0x29AC,
        subindex: 0,
        label: "位置轮廓曲线类型 (0x29AC)",
        page: "限位与轮廓",
        group: "轮廓规划只读",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29AD",
        index: 0x29AD,
        subindex: 0,
        label: "速度轮廓曲线类型 (0x29AD)",
        page: "限位与轮廓",
        group: "轮廓规划只读",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.29AE",
        index: 0x29AE,
        subindex: 0,
        label: "力矩轮廓曲线类型 (0x29AE)",
        page: "限位与轮廓",
        group: "轮廓规划只读",
        layer: "运动",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.605A",
        index: 0x605A,
        subindex: 0,
        label: "急停选项码 (0x605A)",
        page: "保护与状态",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        step: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.605B",
        index: 0x605B,
        subindex: 0,
        label: "关机选项码 (0x605B)",
        page: "保护与状态",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        step: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.605C",
        index: 0x605C,
        subindex: 0,
        label: "失能操作选项码 (0x605C)",
        page: "保护与状态",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        step: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.605E",
        index: 0x605E,
        subindex: 0,
        label: "故障响应选项码 (0x605E)",
        page: "保护与状态",
        group: "状态机选项",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I16,
        step: 1.0,
        min: -32_768.0,
        max: 32_767.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2000",
        index: 0x2000,
        subindex: 0,
        label: "应用命令字 (0x2000)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2153",
        index: 0x2153,
        subindex: 0,
        label: "主机模式请求 (0x2153)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::I8,
        step: 1.0,
        min: -128.0,
        max: 127.0,
        integer: true,
        writable: true,
        requires_disabled: true,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.215A",
        index: 0x215A,
        subindex: 0,
        label: "抱闸状态 (0x215A)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U8,
        step: 1.0,
        min: 0.0,
        max: 255.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2123",
        index: 0x2123,
        subindex: 0,
        label: "第二绕组温度 (0x2123)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "°C",
        data_type: SdoDataType::F32,
        step: 0.1,
        min: -100.0,
        max: 300.0,
        integer: false,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2130",
        index: 0x2130,
        subindex: 0,
        label: "驱动故障码 (0x2130)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2131",
        index: 0x2131,
        subindex: 0,
        label: "扩展故障码 2 (0x2131)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2132",
        index: 0x2132,
        subindex: 0,
        label: "扩展故障码 3 (0x2132)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.603F",
        index: 0x603F,
        subindex: 0,
        label: "CiA 402 错误码 (0x603F)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "保护",
        unit: "",
        data_type: SdoDataType::U16,
        step: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2985",
        index: 0x2985,
        subindex: 0,
        label: "固件版本号 (0x2985)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U16,
        step: 1.0,
        min: 0.0,
        max: 65_535.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.2151",
        index: 0x2151,
        subindex: 0,
        label: "运动接口版本 (0x2151)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
    SdoSpec {
        id: "yita.6502",
        index: 0x6502,
        subindex: 0,
        label: "支持驱动模式掩码 (0x6502)",
        page: "保护与状态",
        group: "主机与诊断",
        layer: "硬件",
        unit: "",
        data_type: SdoDataType::U32,
        step: 1.0,
        min: 0.0,
        max: 4_294_967_295.0,
        integer: true,
        writable: false,
        requires_disabled: false,
        requires_reboot: false,
        options: &[],
    },
];

pub(in crate::daemon) fn spec_index(id: &str) -> Option<usize> {
    if let Some(rest) = id.strip_prefix("yt.") {
        let mapped = format!("yita.{rest}");
        return SDO_SPECS.iter().position(|s| s.id == mapped);
    }
    SDO_SPECS.iter().position(|s| s.id == id)
}

pub(in crate::daemon) fn format_sdo_entry(spec: &SdoSpec, value: f64, saved: Option<f64>) -> Value {
    let val_json = if spec.integer {
        json!(value.round() as i64)
    } else {
        json!((value * 100_000.0).round() / 100_000.0)
    };
    let saved_json = saved.map_or(Value::Null, |sv| {
        if spec.integer {
            json!(sv.round() as i64)
        } else {
            json!((sv * 100_000.0).round() / 100_000.0)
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
        "step": spec.step,
        "options": if opts.is_empty() { Value::Null } else { Value::Object(opts) },
        "integer": spec.integer,
        "min": spec.min,
        "max": spec.max,
        "value": val_json,
        "activeValue": Value::Null,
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
    info: &YitaDeviceInfo,
    layout: &YitaPdoLayout,
) -> (Vec<Value>, Map<String, Value>, Catalog) {
    let vel_span = (info.max_output_vel_rad_s.clamp(0.5, 100.0) * 100.0).round() / 100.0;
    let torque_span = (info.output_torque_span_nm.clamp(1.0, 500.0) * 100.0).round() / 100.0;
    let pos_span = match (info.pos_limit_min_rad, info.pos_limit_max_rad) {
        (Some(lo), Some(hi)) if hi > lo && (hi - lo) >= 0.5 => {
            ((hi.abs().max(lo.abs())).clamp(0.5, 62.832) * 1000.0).round() / 1000.0
        }
        _ => (std::f64::consts::TAU * 1000.0).round() / 1000.0,
    };

    let has_pos = layout.has_rx(0x607A, 0);
    let has_vel = layout.has_rx(0x60FF, 0);
    let has_trq = layout.has_rx(0x6071, 0);

    let mut options = Vec::new();
    if has_pos && info.mode_supported_by_mask(8) {
        options.push(json!({
            "value": 8,
            "label": "CSP",
            "note": "周期同步位置",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": has_vel,
            "effortFeedforward": has_trq
        }));
    }
    if has_vel && info.mode_supported_by_mask(9) {
        options.push(json!({
            "value": 9,
            "label": "CSV",
            "note": "周期同步速度",
            "unit": "rad/s",
            "defaultSpan": vel_span,
            "quantity": "velocity",
            "velocityFeedforward": false,
            "effortFeedforward": has_trq
        }));
    }
    if has_trq && info.mode_supported_by_mask(10) {
        options.push(json!({
            "value": 10,
            "label": "CST",
            "note": "周期同步力矩",
            "unit": "N·m",
            "defaultSpan": torque_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": true
        }));
    }
    if has_pos && info.mode_supported_by_mask(1) {
        options.push(json!({
            "value": 1,
            "label": "PP",
            "note": "轮廓位置",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }));
    }
    if has_vel && info.mode_supported_by_mask(3) {
        options.push(json!({
            "value": 3,
            "label": "PV",
            "note": "轮廓速度",
            "unit": "rad/s",
            "defaultSpan": vel_span,
            "quantity": "velocity",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }));
    }
    if has_trq && info.mode_supported_by_mask(4) {
        options.push(json!({
            "value": 4,
            "label": "PT",
            "note": "轮廓力矩",
            "unit": "N·m",
            "defaultSpan": torque_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }));
    }
    if has_pos && has_vel && has_trq {
        options.push(json!({
            "value": -128,
            "label": "PD",
            "note": "PD 阻抗控制",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": true,
            "effortFeedforward": true
        }));
    }
    if options.is_empty() {
        options.push(json!({
            "value": 8,
            "label": "CSP",
            "note": "周期同步位置",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": has_vel,
            "effortFeedforward": has_trq
        }));
    }

    let mut labels = Map::new();
    labels.insert("-128".into(), json!("PD"));
    labels.insert("0".into(), json!("未设置"));
    labels.insert("1".into(), json!("PP"));
    labels.insert("3".into(), json!("PV"));
    labels.insert("4".into(), json!("PT"));
    labels.insert("6".into(), json!("HM"));
    labels.insert("8".into(), json!("CSP"));
    labels.insert("9".into(), json!("CSV"));
    labels.insert("10".into(), json!("CST"));

    let mut synth = DeviceProfile::default();
    synth.panels.push(json!({
        "widgets": [
            { "bind": "rxpdo.mode", "options": options },
            { "bind": "rxpdo.target", "max": torque_span.max(vel_span) }
        ]
    }));
    let mut catalog = Catalog::from_profile(&synth);
    catalog.velocity_span = vel_span;
    catalog.effort_span = torque_span;
    catalog.effort_unit = "N·m".into();
    (options, labels, catalog)
}

pub(in crate::daemon) fn build_txpdo_entries(
    layout: &YitaPdoLayout,
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    let mut entries = vec![json!({
        "id": "output_position_rad",
        "label": "输出轴位置",
        "group": "输出轴",
        "type": "f32",
        "unit": "rad",
        "binding": "0x6064:00"
    })];
    if layout.has_tx(0x606C, 0) {
        entries.push(json!({
            "id": "output_velocity_rad_s",
            "label": "输出轴速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "0x606C:00"
        }));
    }
    if layout.has_tx(0x6077, 0) {
        entries.push(json!({
            "id": "em_torque_nm",
            "label": "输出轴力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "0x6077:00"
        }));
    }
    entries.push(json!({
        "id": "motor_position_rad",
        "label": "电机轴位置",
        "group": "电机轴",
        "type": "f32",
        "unit": "rad",
        "binding": "0x6064:00"
    }));
    if layout.has_tx(0x2142, 0) || layout.has_tx(0x606C, 0) {
        let binding = if layout.has_tx(0x2142, 0) {
            "0x2142:00"
        } else {
            "0x606C:00"
        };
        entries.push(json!({
            "id": "motor_velocity_rpm",
            "label": "电机轴速度",
            "group": "电机轴",
            "type": "f32",
            "unit": "rpm",
            "binding": binding
        }));
    }
    if layout.has_tx(0x2143, 0) {
        entries.push(json!({
            "id": "motor_torque_nm",
            "label": "电机轴力矩",
            "group": "电机轴",
            "type": "i32",
            "unit": "N·m",
            "binding": "0x2143:00"
        }));
    }
    if layout.has_tx(0x2124, 0) {
        entries.push(json!({
            "id": "iq_a",
            "label": "电机电流",
            "group": "电流电压",
            "type": "f32",
            "unit": "A",
            "binding": "0x2124:00"
        }));
    }
    if layout.has_tx(0x2122, 0) {
        entries.push(json!({
            "id": "bus_voltage_v",
            "label": "母线电压",
            "group": "电流电压",
            "type": "f32",
            "unit": "V",
            "binding": "0x2122:00"
        }));
    }
    if layout.has_tx(0x2120, 0) {
        entries.push(json!({
            "id": "inverter_temp_c",
            "label": "驱动板温度",
            "group": "温度",
            "type": "f32",
            "unit": "°C",
            "binding": "0x2120:00"
        }));
    }
    if layout.has_tx(0x2121, 0) {
        entries.push(json!({
            "id": "motor_temp_c",
            "label": "电机绕组温度",
            "group": "温度",
            "type": "f32",
            "unit": "°C",
            "binding": "0x2121:00"
        }));
    }
    if layout.has_tx(0x2140, 0) {
        entries.push(json!({
            "id": "inner_encoder_counts",
            "label": "内圈编码器计数值",
            "group": "传感器",
            "type": "u32",
            "unit": "count",
            "binding": "0x2140:00"
        }));
    }
    if layout.has_tx(0x2141, 0) {
        entries.push(json!({
            "id": "outer_encoder_counts",
            "label": "外圈编码器计数值",
            "group": "传感器",
            "type": "u32",
            "unit": "count",
            "binding": "0x2141:00"
        }));
    }
    entries.extend([
        json!({
            "id": "feedback_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "0x6061:00"
        }),
        json!({
            "id": "statusword",
            "label": "状态字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "0x6041:00"
        }),
        json!({
            "id": "error_code",
            "label": "故障码",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "0x603F:00"
        }),
    ]);
    entries
}

pub(in crate::daemon) fn build_rxpdo_entries(
    layout: &YitaPdoLayout,
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    let mut entries = Vec::new();
    if layout.has_rx(0x607A, 0) {
        entries.push(json!({
            "id": "rx_output_position_rad",
            "label": "输出轴目标位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": "0x607A:00"
        }));
    }
    if layout.has_rx(0x60FF, 0) {
        entries.push(json!({
            "id": "rx_output_velocity_rad_s",
            "label": "输出轴目标速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "0x60FF:00"
        }));
    }
    if layout.has_rx(0x6071, 0) {
        entries.push(json!({
            "id": "rx_torque_nm",
            "label": "输出轴目标力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "0x6071:00"
        }));
    }
    if layout.has_rx(0x6060, 0) {
        entries.push(json!({
            "id": "rx_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "0x6060:00"
        }));
    }
    entries.push(json!({
        "id": "rx_controlword",
        "label": "控制字",
        "group": "状态",
        "type": "u16",
        "unit": "",
        "format": "hex",
        "binding": "0x6040:00"
    }));
    entries
}

pub(in crate::daemon) fn build_host_command_entries(
    mode_labels: &Map<String, Value>,
) -> Vec<Value> {
    vec![
        json!({
            "id": "cmd_output_position_rad",
            "label": "输出轴目标位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": "0x607A:00"
        }),
        json!({
            "id": "cmd_output_velocity_rad_s",
            "label": "输出轴目标速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "0x60FF:00"
        }),
        json!({
            "id": "cmd_torque_nm",
            "label": "输出轴目标力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "0x6071:00"
        }),
        json!({
            "id": "cmd_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "0x6060:00"
        }),
        json!({
            "id": "cmd_controlword",
            "label": "控制字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "0x6040:00"
        }),
    ]
}

pub(in crate::daemon) fn build_tuning_groups(sdo_entries: &[Value]) -> Vec<Value> {
    let present = |key: &str| sdo_entries.iter().any(|e| e["id"] == key);
    let mut groups = Vec::new();

    if present("yita.2100") {
        groups.push(json!({
            "label": "位置环",
            "modes": [1, 8],
            "keys": ["yita.2100"],
            "anchors": {
                "yita.2100": 50.0
            }
        }));
    } else if present("yita.2105") {
        groups.push(json!({
            "label": "位置环",
            "modes": [1, 8],
            "keys": ["yita.2105"],
            "anchors": {
                "yita.2105": 50.0
            }
        }));
    }

    let vel_keys: Vec<&str> = ["yita.2101", "yita.2102"]
        .into_iter()
        .filter(|k| present(k))
        .collect();
    if !vel_keys.is_empty() {
        groups.push(json!({
            "label": "速度环",
            "modes": [1, 3, 8, 9],
            "keys": vel_keys,
            "anchors": {
                "yita.2101": 5.0,
                "yita.2102": 1.0
            }
        }));
    } else {
        let cur_vel_keys: Vec<&str> = ["yita.2106", "yita.2107"]
            .into_iter()
            .filter(|k| present(k))
            .collect();
        if !cur_vel_keys.is_empty() {
            groups.push(json!({
                "label": "速度环",
                "modes": [1, 3, 8, 9],
                "keys": cur_vel_keys,
                "anchors": {
                    "yita.2106": 5.0,
                    "yita.2107": 1.0
                }
            }));
        }
    }

    let pd_loop: Vec<&str> = ["yita.2103", "yita.2104"]
        .into_iter()
        .filter(|k| present(k))
        .collect();
    if !pd_loop.is_empty() {
        groups.push(json!({
            "label": "PD 环",
            "modes": [-128],
            "keys": pd_loop,
            "anchors": {
                "yita.2103": 50.0,
                "yita.2104": 1.0
            }
        }));
    }

    let ff_keys: Vec<&str> = ["yita.2110", "yita.2111", "yita.2112"]
        .into_iter()
        .filter(|k| present(k))
        .collect();
    if !ff_keys.is_empty() {
        groups.push(json!({
            "label": "前馈参数",
            "modes": [1, 3, 4, 8, 9, 10],
            "keys": ff_keys
        }));
    }
    groups
}

pub(in crate::daemon) fn build_workflows(info: &YitaDeviceInfo) -> Vec<Value> {
    let mut workflows = Vec::new();
    if info.encoder_cal_supported {
        workflows.push(json!({
            "id": "encoder_calibration",
            "title": "编码器校准",
            "subtitle": "失能下通过 CoE 0x2155 启动方向辨识与编码器内部非线性自校准, 完成后自动保存至 Flash",
            "actionLabel": "校准",
            "reActionLabel": "重新校准",
            "completedLabel": "已校准",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": super::CAL_MASK_ENCODER,
            "requiresConfirm": false
        }));
    }
    if info.electrical_cal_supported {
        workflows.push(json!({
            "id": "electrical_zero",
            "title": "电角度零位校准",
            "subtitle": "正反转各一圈采样电周期零偏均值并保存至 Flash (0x2156, 需先完成编码器校准)",
            "actionLabel": "校准",
            "reActionLabel": "重新校准",
            "completedLabel": "已校准",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": super::CAL_MASK_ELECTRICAL_ZERO,
            "requiresConfirm": false
        }));
    }
    if info.position_zero_supported {
        workflows.push(json!({
            "id": "position_zero",
            "title": "输出轴位置置零",
            "subtitle": "失能下将当前输出轴机械角度记为零点并保存至 Flash (0x2157=1)",
            "actionLabel": "置零",
            "reActionLabel": "重新置零",
            "completedLabel": "已置零",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": super::CAL_MASK_POSITION_ZERO,
            "requiresConfirm": false
        }));
    }
    if info.app_cmd_supported {
        workflows.push(json!({
            "id": "yita_friction_id",
            "title": "摩擦辨识",
            "subtitle": "辨识静摩擦与 Stribeck 曲线并自动写入冷机/热机槽 (0x2000=0x1025/0x1026)",
            "actionLabel": "辨识",
            "reActionLabel": "重新辨识",
            "completedLabel": "已辨识",
            "completedChannel": "txpdo.completed_calibrations",
            "completedMask": super::CAL_MASK_FRICTION_COLD | super::CAL_MASK_FRICTION_HOT,
            "requiresConfirm": false,
            "variants": [
                {
                    "id": "cold",
                    "label": "常温辨识 (<45 °C)",
                    "completedMask": super::CAL_MASK_FRICTION_COLD
                },
                {
                    "id": "hot",
                    "label": "高温升温辨识 (85 °C)",
                    "completedMask": super::CAL_MASK_FRICTION_HOT
                }
            ]
        }));
    }
    workflows
}

pub(in crate::daemon) fn build_scope_profile(
    info: &YitaDeviceInfo,
    layout: &YitaPdoLayout,
) -> Value {
    let mut channels = vec![
        json!({ "id": "output_position_rad", "label": "Tx 输出轴位置", "group": "TxPDO · 输出轴", "unit": "rad", "axisGroup": "angle", "color": "#8B5CF6", "defaultVisible": false, "dashed": false }),
    ];
    if layout.has_tx(0x606C, 0) {
        channels.push(json!({ "id": "output_velocity_rad_s", "label": "Tx 输出轴速度", "group": "TxPDO · 输出轴", "unit": "rad/s", "axisGroup": "velocity", "color": "#10B981", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x6077, 0) {
        channels.push(json!({ "id": "em_torque_nm", "label": "Tx 输出轴力矩", "group": "TxPDO · 输出轴", "unit": "N·m", "axisGroup": "torque", "color": "#D946EF", "defaultVisible": false, "dashed": false }));
    }
    channels.push(json!({ "id": "motor_position_rad", "label": "Tx 电机轴位置", "group": "TxPDO · 电机轴", "unit": "rad", "axisGroup": "angle", "color": "#EC4899", "defaultVisible": false, "dashed": false }));
    if layout.has_tx(0x2142, 0) || layout.has_tx(0x606C, 0) {
        channels.push(json!({ "id": "motor_velocity_rpm", "label": "Tx 电机轴速度", "group": "TxPDO · 电机轴", "unit": "rpm", "axisGroup": "rpm", "color": "#14B8A6", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x2143, 0) {
        channels.push(json!({ "id": "motor_torque_nm", "label": "Tx 电机轴力矩", "group": "TxPDO · 电机轴", "unit": "N·m", "axisGroup": "torque", "color": "#EF4444", "defaultVisible": false, "dashed": false }));
    }
    let has_current = layout.has_tx(0x2124, 0);
    if has_current {
        channels.push(json!({ "id": "iq_a", "label": "Tx 电机电流", "group": "TxPDO · 电流电压", "unit": "A", "axisGroup": "current", "color": "#0EA5E9", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x2122, 0) {
        channels.push(json!({ "id": "bus_voltage_v", "label": "Tx 母线电压", "group": "TxPDO · 电流电压", "unit": "V", "axisGroup": "voltage", "color": "#EAB308", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x2120, 0) {
        channels.push(json!({ "id": "inverter_temp_c", "label": "Tx 驱动板温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#94A3B8", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x2121, 0) {
        channels.push(json!({ "id": "motor_temp_c", "label": "Tx 电机绕组温度", "group": "TxPDO · 温度", "unit": "°C", "axisGroup": "temp", "color": "#FB7185", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x2140, 0) {
        channels.push(json!({ "id": "inner_encoder_counts", "label": "Tx 内圈编码器计数值", "group": "TxPDO · 传感器", "unit": "count", "color": "#6366F1", "defaultVisible": false, "dashed": false }));
    }
    if layout.has_tx(0x2141, 0) {
        channels.push(json!({ "id": "outer_encoder_counts", "label": "Tx 外圈编码器计数值", "group": "TxPDO · 传感器", "unit": "count", "color": "#818CF8", "defaultVisible": false, "dashed": false }));
    }
    channels.extend([
        json!({ "id": "rx_output_position_rad", "label": "Rx 输出轴位置", "group": "RxPDO · 实际接收", "unit": "rad", "axisGroup": "angle", "color": "#A78BFA", "defaultVisible": false, "dashed": true }),
    ]);
    if layout.has_rx(0x60FF, 0) {
        channels.push(json!({ "id": "rx_output_velocity_rad_s", "label": "Rx 输出轴速度", "group": "RxPDO · 实际接收", "unit": "rad/s", "axisGroup": "velocity", "color": "#34D399", "defaultVisible": false, "dashed": true }));
    }
    if layout.has_rx(0x6071, 0) {
        channels.push(json!({ "id": "rx_torque_nm", "label": "Rx 输出轴力矩", "group": "RxPDO · 实际接收", "unit": "N·m", "axisGroup": "torque", "color": "#F97316", "defaultVisible": false, "dashed": true }));
    }
    channels.extend([
        json!({ "id": "cmd_output_position_rad", "label": "下发 输出轴位置", "group": "工作台 · 下发指令", "unit": "rad", "axisGroup": "angle", "color": "#C084FC", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_output_velocity_rad_s", "label": "下发 输出轴速度", "group": "工作台 · 下发指令", "unit": "rad/s", "axisGroup": "velocity", "color": "#6EE7B7", "defaultVisible": false, "dashed": true }),
        json!({ "id": "cmd_torque_nm", "label": "下发 输出轴力矩", "group": "工作台 · 下发指令", "unit": "N·m", "axisGroup": "torque", "color": "#FB923C", "defaultVisible": false, "dashed": true }),
        json!({ "id": "valid_flags", "label": "有效标志", "unit": "", "hidden": true }),
        json!({ "id": "completed_calibrations", "label": "已校准掩码", "unit": "", "hidden": true }),
        json!({ "id": "calibration_progress", "label": "校准进度", "unit": "%", "hidden": true }),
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
        "output_position_rad"
    };
    json!({
        "schema": "rtscope-profile/v1",
        "name": format!("YITA · {}", info.display_model()),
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
