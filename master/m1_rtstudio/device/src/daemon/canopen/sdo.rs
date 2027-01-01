use crate::{
    profile::parse_object_index,
    transport::canfd::{CanBusIo, canopen::CanopenMaster},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
enum CoType {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
}

impl CoType {
    fn decode(self, b: &[u8]) -> Option<f64> {
        match self {
            Self::U8 if !b.is_empty() => Some(f64::from(b[0])),
            Self::I8 if !b.is_empty() => Some(f64::from(b[0] as i8)),
            Self::U16 if b.len() >= 2 => Some(f64::from(u16::from_le_bytes([b[0], b[1]]))),
            Self::I16 if b.len() >= 2 => Some(f64::from(i16::from_le_bytes([b[0], b[1]]))),
            Self::U32 if b.len() >= 4 => {
                Some(f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])))
            }
            Self::I32 if b.len() >= 4 => {
                Some(f64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])))
            }
            _ => None,
        }
    }

    fn encode(self, val: f64) -> Result<Vec<u8>, String> {
        if !val.is_finite() {
            return Err("参数数值无效".into());
        }
        let r = val.round();
        Ok(match self {
            Self::U8 => vec![r.clamp(0.0, f64::from(u8::MAX)) as u8],
            Self::I8 => vec![(r.clamp(f64::from(i8::MIN), f64::from(i8::MAX)) as i8) as u8],
            Self::U16 => (r.clamp(0.0, f64::from(u16::MAX)) as u16)
                .to_le_bytes()
                .to_vec(),
            Self::I16 => (r.clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16)
                .to_le_bytes()
                .to_vec(),
            Self::U32 => (r.clamp(0.0, f64::from(u32::MAX)) as u32)
                .to_le_bytes()
                .to_vec(),
            Self::I32 => (r.clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32)
                .to_le_bytes()
                .to_vec(),
        })
    }
}

struct CoSdoSpec {
    id: &'static str,
    index: u16,
    subindex: u8,
    label: &'static str,
    page: &'static str,
    group: &'static str,
    layer: &'static str,
    unit: &'static str,
    ty: CoType,
    min: f64,
    max: f64,
    writable: bool,
    requires_disabled: bool,
}

const CO_SPECS: &[CoSdoSpec] = &[
    CoSdoSpec {
        id: "co.1000_00",
        index: 0x1000,
        subindex: 0,
        label: "设备类型 (0x1000)",
        page: "通信与身份",
        group: "CiA 301 身份",
        layer: "硬件",
        unit: "",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: false,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.1017_00",
        index: 0x1017,
        subindex: 0,
        label: "心跳发送周期 (0x1017)",
        page: "通信与身份",
        group: "CiA 301 通信",
        layer: "应用",
        unit: "ms",
        ty: CoType::U16,
        min: 0.0,
        max: 65_535.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.1018_01",
        index: 0x1018,
        subindex: 1,
        label: "厂商标识 Vendor ID (0x1018:01)",
        page: "通信与身份",
        group: "CiA 301 身份",
        layer: "硬件",
        unit: "",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: false,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.1018_02",
        index: 0x1018,
        subindex: 2,
        label: "产品代码 Product Code (0x1018:02)",
        page: "通信与身份",
        group: "CiA 301 身份",
        layer: "硬件",
        unit: "",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: false,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.1001_00",
        index: 0x1001,
        subindex: 0,
        label: "错误寄存器 Error Register (0x1001)",
        page: "保护与状态",
        group: "CiA 301 状态",
        layer: "控制",
        unit: "",
        ty: CoType::U8,
        min: 0.0,
        max: 255.0,
        writable: false,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.603f_00",
        index: 0x603F,
        subindex: 0,
        label: "当前错误码 (0x603F)",
        page: "保护与状态",
        group: "CiA 402 状态",
        layer: "控制",
        unit: "",
        ty: CoType::U16,
        min: 0.0,
        max: 65_535.0,
        writable: false,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6060_00",
        index: 0x6060,
        subindex: 0,
        label: "运行模式请求 Modes of Operation (0x6060)",
        page: "保护与状态",
        group: "CiA 402 状态",
        layer: "控制",
        unit: "",
        ty: CoType::I8,
        min: -128.0,
        max: 127.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.607c_00",
        index: 0x607C,
        subindex: 0,
        label: "回零偏移量 Home Offset (0x607C)",
        page: "运动限制",
        group: "位置与换算",
        layer: "应用",
        unit: "cnt",
        ty: CoType::I32,
        min: -2_147_483_648.0,
        max: 2_147_483_647.0,
        writable: true,
        requires_disabled: true,
    },
    CoSdoSpec {
        id: "co.605a_00",
        index: 0x605A,
        subindex: 0,
        label: "急停动作代码 (0x605A)",
        page: "保护与状态",
        group: "CiA 402 保护",
        layer: "控制",
        unit: "",
        ty: CoType::I16,
        min: -32_768.0,
        max: 32_767.0,
        writable: true,
        requires_disabled: true,
    },
    CoSdoSpec {
        id: "co.6065_00",
        index: 0x6065,
        subindex: 0,
        label: "跟随误差窗口 (0x6065)",
        page: "保护与状态",
        group: "CiA 402 保护",
        layer: "控制",
        unit: "count",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6072_00",
        index: 0x6072,
        subindex: 0,
        label: "最大转矩限幅 (0x6072)",
        page: "轮廓与限幅",
        group: "CiA 402 限幅",
        layer: "控制",
        unit: "per_mille",
        ty: CoType::U16,
        min: 0.0,
        max: 5_000.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6075_00",
        index: 0x6075,
        subindex: 0,
        label: "电机额定电流 (0x6075)",
        page: "轮廓与限幅",
        group: "CiA 402 电机参数",
        layer: "硬件",
        unit: "mA",
        ty: CoType::U32,
        min: 0.0,
        max: 1_000_000.0,
        writable: false,
        requires_disabled: true,
    },
    CoSdoSpec {
        id: "co.6076_00",
        index: 0x6076,
        subindex: 0,
        label: "电机额定转矩 (0x6076)",
        page: "轮廓与限幅",
        group: "CiA 402 电机参数",
        layer: "硬件",
        unit: "mN*m",
        ty: CoType::U32,
        min: 0.0,
        max: 10_000_000.0,
        writable: false,
        requires_disabled: true,
    },
    CoSdoSpec {
        id: "co.607f_00",
        index: 0x607F,
        subindex: 0,
        label: "最大轮廓速度 (0x607F)",
        page: "轮廓与限幅",
        group: "CiA 402 轮廓",
        layer: "应用",
        unit: "count/s",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6080_00",
        index: 0x6080,
        subindex: 0,
        label: "电机最高转速 (0x6080)",
        page: "轮廓与限幅",
        group: "CiA 402 限幅",
        layer: "应用",
        unit: "rpm",
        ty: CoType::U32,
        min: 0.0,
        max: 1_000_000.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6081_00",
        index: 0x6081,
        subindex: 0,
        label: "轮廓目标速度 (0x6081)",
        page: "轮廓与限幅",
        group: "CiA 402 轮廓",
        layer: "应用",
        unit: "count/s",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6083_00",
        index: 0x6083,
        subindex: 0,
        label: "轮廓加速度 (0x6083)",
        page: "轮廓与限幅",
        group: "CiA 402 轮廓",
        layer: "应用",
        unit: "count/s^2",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6084_00",
        index: 0x6084,
        subindex: 0,
        label: "轮廓减速度 (0x6084)",
        page: "轮廓与限幅",
        group: "CiA 402 轮廓",
        layer: "应用",
        unit: "count/s^2",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6085_00",
        index: 0x6085,
        subindex: 0,
        label: "急停减速度 (0x6085)",
        page: "轮廓与限幅",
        group: "CiA 402 轮廓",
        layer: "应用",
        unit: "count/s^2",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: true,
        requires_disabled: false,
    },
    CoSdoSpec {
        id: "co.6502_00",
        index: 0x6502,
        subindex: 0,
        label: "支持的运行模式掩码 (0x6502)",
        page: "保护与状态",
        group: "CiA 402 状态",
        layer: "硬件",
        unit: "",
        ty: CoType::U32,
        min: 0.0,
        max: 4_294_967_295.0,
        writable: false,
        requires_disabled: false,
    },
];

fn format_co_entry(spec: &CoSdoSpec, val: f64, saved: Option<f64>) -> Value {
    let val_json = json!(val.round() as i64);
    let saved_json = saved.map_or(Value::Null, |sv| json!(sv.round() as i64));
    let modified = spec.writable && !saved_json.is_null() && saved_json != val_json;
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
        "type": "i32",
        "unit": spec.unit,
        "step": 1.0,
        "options": Value::Null,
        "integer": true,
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

#[derive(Default)]
pub(in crate::daemon) struct CanopenSdoState {
    pub(in crate::daemon) entries: Vec<Value>,
    saved_values: BTreeMap<String, f64>,
    pub(in crate::daemon) generation: u64,
    pub(in crate::daemon) failed: bool,
}

impl CanopenSdoState {
    pub(in crate::daemon) fn refresh(&mut self, master: &mut CanopenMaster<Box<dyn CanBusIo>>) {
        let mut staged = Vec::new();
        self.saved_values.clear();
        let timeout = Duration::from_millis(45);
        for spec in CO_SPECS {
            if let Ok(bytes) = master.sdo_upload(spec.index, spec.subindex, timeout)
                && let Some(val) = spec.ty.decode(&bytes)
            {
                if spec.writable {
                    self.saved_values.insert(spec.id.to_owned(), val);
                }
                staged.push(format_co_entry(spec, val, spec.writable.then_some(val)));
            }
        }
        self.failed = staged.is_empty();
        self.entries = staged;
        self.generation = self.generation.wrapping_add(1);
    }

    pub(in crate::daemon) fn write(
        &mut self,
        master: &mut CanopenMaster<Box<dyn CanBusIo>>,
        key: &str,
        value: f64,
        enabled: bool,
    ) -> Result<String, String> {
        if let Some(spec) = CO_SPECS.iter().find(|s| s.id == key) {
            if !spec.writable {
                return Err(format!("参数 {} 为只读对象", spec.label));
            }
            if spec.requires_disabled && enabled {
                return Err(format!("修改 {} 前请先失能从站", spec.label));
            }
            if !(spec.min..=spec.max).contains(&value) {
                return Err(format!(
                    "参数 {} 超出范围 [{}, {}]",
                    spec.label, spec.min, spec.max
                ));
            }
            let bytes = spec.ty.encode(value)?;
            master.sdo_download(
                spec.index,
                spec.subindex,
                &bytes,
                Duration::from_millis(120),
            )?;
            if let Some(slot) = self.entries.iter_mut().find(|e| e["id"] == spec.id) {
                let next = json!(value.round() as i64);
                slot["value"] = next.clone();
                if !slot["savedValue"].is_null() {
                    slot["modified"] = json!(slot["savedValue"] != next);
                }
            }
            self.generation = self.generation.wrapping_add(1);
            return Ok(format!("已写入 {} = {}", spec.label, value.round() as i64));
        }

        if let Ok((idx, sub)) = parse_object_index(key) {
            let raw = (value
                .round()
                .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32)
                .to_le_bytes();
            master.sdo_download(idx, sub, &raw, Duration::from_millis(120))?;
            self.generation = self.generation.wrapping_add(1);
            return Ok(format!(
                "已写入 CoE 0x{idx:04X}:0x{sub:02X} = {}",
                value.round() as i64
            ));
        }

        Err(format!("未知 CANopen SDO 参数标识: {key}"))
    }

    pub(in crate::daemon) fn save(
        &mut self,
        master: &mut CanopenMaster<Box<dyn CanBusIo>>,
        enabled: bool,
    ) -> Result<String, String> {
        if enabled {
            return Err("执行 CANopen 0x1010:01 掉电保存前请先失能从站".into());
        }
        master.sdo_save_parameters()?;
        for entry in &mut self.entries {
            if entry["writable"] == true {
                entry["savedValue"] = entry["value"].clone();
                entry["modified"] = json!(false);
            }
        }
        self.generation = self.generation.wrapping_add(1);
        Ok("已执行 CANopen 参数掉电保存 (0x1010:01 = \"save\")".into())
    }

    pub(in crate::daemon) fn restore(
        &mut self,
        master: &mut CanopenMaster<Box<dyn CanBusIo>>,
        enabled: bool,
    ) -> Result<String, String> {
        if enabled {
            return Err("执行 CANopen 0x1011:01 恢复出厂参数前请先失能从站".into());
        }
        master.sdo_restore_parameters()?;
        self.refresh(master);
        Ok("已恢复 CANopen 出厂参数默认值 (0x1011:01 = \"load\")".into())
    }
}
