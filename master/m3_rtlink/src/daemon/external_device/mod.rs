pub(in crate::daemon) mod ld_torque;
pub(in crate::daemon) mod smh_torque;
#[cfg(test)]
mod tests;

use crate::serial::{SerialConfig, SerialParity, SerialPort, SerialStopBits, SerialStream};
use rt_shared::contracts::DeviceCapabilities;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

pub(in crate::daemon) const DEFAULT_SERIAL_DEVICE_ID: &str = "ld_torque";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalDeviceSettings {
    pub device_id: String,
    pub port: String,
    pub baud_rate: u32,
    pub data_bits: u8,
    pub parity: SerialParity,
    pub stop_bits: SerialStopBits,
    pub address: u8,
}

impl Default for ExternalDeviceSettings {
    fn default() -> Self {
        let desc = descriptor(DEFAULT_SERIAL_DEVICE_ID).unwrap_or(&CATALOG[0]);
        Self {
            device_id: desc.id.to_owned(),
            port: String::new(),
            baud_rate: desc.default_baud_rate,
            data_bits: desc.default_data_bits,
            parity: desc.default_parity,
            stop_bits: desc.default_stop_bits,
            address: desc.default_address,
        }
    }
}

impl ExternalDeviceSettings {
    pub fn serial_config(&self) -> SerialConfig {
        SerialConfig {
            baud_rate: self.baud_rate,
            data_bits: self.data_bits,
            parity: self.parity,
            stop_bits: self.stop_bits,
        }
    }

    pub fn apply_device_defaults(&mut self, device_id: &str) {
        if let Some(desc) = descriptor(device_id) {
            self.device_id = desc.id.to_owned();
            self.baud_rate = desc.default_baud_rate;
            self.data_bits = desc.default_data_bits;
            self.parity = desc.default_parity;
            self.stop_bits = desc.default_stop_bits;
            self.address = desc.default_address;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::daemon) struct DeviceDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub note: &'static str,
    pub transports: &'static [&'static str],
    pub default_baud_rate: u32,
    pub default_data_bits: u8,
    pub default_parity: SerialParity,
    pub default_stop_bits: SerialStopBits,
    pub default_address: u8,
    pub uses_address: bool,
    pub can_store_sdo: bool,
    pub can_restore_sdo: bool,
    pub can_update_transfer: bool,
}

pub(in crate::daemon) const CATALOG: &[DeviceDescriptor] = &[
    DeviceDescriptor {
        id: "ld_torque",
        label: "蓝点",
        category: "sensor",
        note: "力矩传感器",
        transports: &["serial"],
        default_baud_rate: 256_000,
        default_data_bits: 8,
        default_parity: SerialParity::None,
        default_stop_bits: SerialStopBits::One,
        default_address: 1,
        uses_address: true,
        can_store_sdo: false,
        can_restore_sdo: false,
        can_update_transfer: false,
    },
    DeviceDescriptor {
        id: "smh_torque",
        label: "三木禾",
        category: "sensor",
        note: "力矩传感器",
        transports: &["serial"],
        default_baud_rate: 2_500_000,
        default_data_bits: 8,
        default_parity: SerialParity::None,
        default_stop_bits: SerialStopBits::One,
        default_address: 1,
        uses_address: false,
        can_store_sdo: false,
        can_restore_sdo: false,
        can_update_transfer: false,
    },
];

pub(in crate::daemon) fn descriptor(id: &str) -> Option<&'static DeviceDescriptor> {
    CATALOG.iter().find(|item| item.id == id)
}

pub(in crate::daemon) fn device_options(transport: &str) -> Vec<Value> {
    CATALOG
        .iter()
        .filter(|item| item.transports.contains(&transport))
        .map(|item| {
            json!({
                "value": item.id,
                "label": item.label,
                "note": item.note
            })
        })
        .collect()
}

pub(in crate::daemon) struct DeviceSample {
    pub time_s: f64,
    pub txpdo: BTreeMap<String, f64>,
    pub rxpdo_actual: BTreeMap<String, f64>,
}

#[derive(Default)]
pub(in crate::daemon) struct DeviceTickOutput {
    pub samples: Vec<DeviceSample>,
    pub logs: Vec<(&'static str, crate::daemon::LogSource, String)>,
    pub metadata_changed: bool,
    pub disconnected: Option<String>,
}

pub(in crate::daemon) struct ActionResult {
    pub message: String,
    pub samples: Vec<DeviceSample>,
}

pub(in crate::daemon) struct ExternalDevicePreview {
    pub capabilities: Value,
    pub txpdo_entries: Vec<Value>,
    pub rxpdo_entries: Vec<Value>,
    pub host_command_entries: Vec<Value>,
    pub sdo_entries: Vec<Value>,
    pub panel: Value,
    pub diagnostic_profile: Value,
    pub status_summary: Value,
    pub scope_profile: Value,
}

pub(in crate::daemon) trait ExternalDevice: Send {
    fn descriptor(&self) -> &'static DeviceDescriptor;
    fn connection_summary(&self) -> String;
    fn tick(&mut self, now: Instant, now_s: f64) -> DeviceTickOutput;
    fn close(&mut self);
    fn txpdo_entries(&self) -> Vec<Value>;
    fn rxpdo_entries(&self) -> Vec<Value>;
    fn host_command_entries(&self) -> Vec<Value>;
    fn txpdo_values(&self) -> BTreeMap<String, f64>;
    fn rxpdo_actual_values(&self) -> BTreeMap<String, f64>;
    fn host_command_values(&self) -> BTreeMap<String, f64>;
    fn sdo_entries(&self) -> Vec<Value>;
    fn sdo_generation(&self) -> u64;
    fn refresh_sdo(&mut self) -> Result<String, String>;
    fn write_sdo(&mut self, key: &str, value: &Value) -> Result<String, String>;
    fn save_sdo(&mut self) -> Result<String, String> {
        Err("当前设备不支持参数掉电保存".into())
    }
    fn restore_sdo(&mut self) -> Result<String, String> {
        Err("当前设备不支持恢复出厂默认值".into())
    }
    fn perform_action(&mut self, action: &str, params: &Value) -> Result<ActionResult, String>;
    fn exchange(&mut self, action: &str, params: &Value) -> Result<ActionResult, String> {
        self.perform_action(action, params)
    }
    fn transfer_update(
        &mut self,
        _image_path: &Path,
        _progress: &(dyn Fn(&str) + Send + Sync),
    ) -> Result<String, String> {
        Err("当前外部设备不支持固件升级".into())
    }
    fn channel_unit(&self, key: &str) -> String {
        self.txpdo_entries()
            .into_iter()
            .chain(self.rxpdo_entries())
            .find(|entry| entry["id"].as_str() == Some(key))
            .and_then(|entry| entry["unit"].as_str().map(str::to_owned))
            .unwrap_or_default()
    }
    fn panel_snapshot(&self, actual_sample_hz: f64) -> Value;
    fn status_summary(&self) -> Value;
    fn diagnostic_profile(&self) -> Value;
    fn diagnostics_snapshot(&self) -> Value;
    fn scope_profile(&self) -> Value;
    fn poll_interval(&self) -> Duration {
        Duration::from_millis(2)
    }
}

pub(in crate::daemon) fn preview_for(settings: &ExternalDeviceSettings) -> ExternalDevicePreview {
    match settings.device_id.as_str() {
        "smh_torque" => smh_torque::preview(settings),
        "ld_torque" => ld_torque::preview(settings),
        _ => ld_torque::preview(settings),
    }
}

pub(in crate::daemon) fn probe_serial_device_auto(
    settings: &ExternalDeviceSettings,
) -> Option<&'static DeviceDescriptor> {
    let port_name = settings.port.trim();
    if port_name.is_empty() {
        return None;
    }
    let timeout = Duration::from_millis(80);
    let mut candidates: Vec<(&'static DeviceDescriptor, SerialConfig, u8)> = Vec::new();
    if let Some(cur) = descriptor(&settings.device_id) {
        candidates.push((cur, settings.serial_config(), settings.address));
    }
    for desc in CATALOG {
        let default_cfg = SerialConfig {
            baud_rate: desc.default_baud_rate,
            data_bits: desc.default_data_bits,
            parity: desc.default_parity,
            stop_bits: desc.default_stop_bits,
        };
        if !candidates
            .iter()
            .any(|(d, cfg, _)| d.id == desc.id && *cfg == default_cfg)
        {
            candidates.push((desc, default_cfg, desc.default_address));
        }
    }
    for (desc, cfg, addr) in candidates {
        let Ok(mut port) = SerialPort::open(port_name, cfg) else {
            continue;
        };
        let matched = match desc.id {
            "ld_torque" => ld_torque::LdTorqueDevice::probe_stream(addr, &mut port, timeout),
            "smh_torque" => smh_torque::SmhTorqueDevice::probe_stream(&mut port, timeout),
            _ => false,
        };
        drop(port);
        if matched {
            return Some(desc);
        }
    }
    None
}

pub(in crate::daemon) fn open_serial_device(
    settings: &ExternalDeviceSettings,
) -> Result<Box<dyn ExternalDevice>, String> {
    if settings.port.trim().is_empty() {
        return Err("请先在\"连接设置\"中选择串口".into());
    }
    let port = SerialPort::open(&settings.port, settings.serial_config())?;
    open_serial_device_with_stream(settings, Box::new(port))
}

pub(in crate::daemon) fn open_serial_device_with_stream(
    settings: &ExternalDeviceSettings,
    stream: Box<dyn SerialStream>,
) -> Result<Box<dyn ExternalDevice>, String> {
    match settings.device_id.as_str() {
        "ld_torque" => Ok(Box::new(ld_torque::LdTorqueDevice::connect(
            settings.clone(),
            stream,
        )?)),
        "smh_torque" => Ok(Box::new(smh_torque::SmhTorqueDevice::connect(
            settings.clone(),
            stream,
        )?)),
        other => Err(format!("不支持的串口设备型号: {other}")),
    }
}

pub(in crate::daemon) fn device_capabilities(desc: &DeviceDescriptor) -> DeviceCapabilities {
    let is_actuator = desc.category == "actuator";
    DeviceCapabilities {
        can_pdo_read: true,
        can_pdo_write: is_actuator,
        can_sdo_read: true,
        can_sdo_write: true,
        can_sdo_save: desc.can_store_sdo,
        can_sdo_restore: desc.can_restore_sdo,
        can_update_transfer: desc.can_update_transfer,
        is_external: true,
    }
}

pub(in crate::daemon) fn joint_device_capabilities() -> DeviceCapabilities {
    DeviceCapabilities {
        can_pdo_read: true,
        can_pdo_write: true,
        can_sdo_read: true,
        can_sdo_write: true,
        can_sdo_save: true,
        can_sdo_restore: true,
        can_update_transfer: true,
        is_external: false,
    }
}

pub(in crate::daemon) fn tchl_device_capabilities() -> DeviceCapabilities {
    DeviceCapabilities {
        can_pdo_read: true,
        can_pdo_write: true,
        can_sdo_read: true,
        can_sdo_write: true,
        can_sdo_save: true,
        can_sdo_restore: true,
        can_update_transfer: false,
        is_external: true,
    }
}

pub(in crate::daemon) fn huayan_device_capabilities() -> DeviceCapabilities {
    DeviceCapabilities {
        can_pdo_read: true,
        can_pdo_write: true,
        can_sdo_read: true,
        can_sdo_write: true,
        can_sdo_save: true,
        can_sdo_restore: false,
        can_update_transfer: false,
        is_external: true,
    }
}

pub(in crate::daemon) fn yita_device_capabilities(
    can_save: bool,
    can_restore: bool,
) -> DeviceCapabilities {
    DeviceCapabilities {
        can_pdo_read: true,
        can_pdo_write: true,
        can_sdo_read: true,
        can_sdo_write: true,
        can_sdo_save: can_save,
        can_sdo_restore: can_restore,
        can_update_transfer: false,
        is_external: true,
    }
}

pub(in crate::daemon) fn capabilities_json(desc: &DeviceDescriptor) -> Value {
    let caps = device_capabilities(desc);
    json!({
        "kind": desc.category,
        "deviceId": desc.id,
        "label": desc.label,
        "isJoint": desc.category == "joint",
        "isExternal": caps.is_external,
        "canEnable": caps.can_pdo_write,
        "canMotion": caps.can_pdo_write,
        "canCalibrate": false,
        "canGravity": false,
        "canMidi": false,
        "canPdoRead": caps.can_pdo_read,
        "canPdoWrite": caps.can_pdo_write,
        "canSdoRead": caps.can_sdo_read,
        "canSdoWrite": caps.can_sdo_write,
        "canSdoSave": caps.can_sdo_save,
        "canSdoRestore": caps.can_sdo_restore,
        "canStoreSdo": caps.can_sdo_save,
        "canRestoreSdo": caps.can_sdo_restore,
        "canUpdateTransfer": caps.can_update_transfer,
        "supportsSdo": caps.can_sdo_read,
        "supportsPdo": caps.can_pdo_read
    })
}

pub(in crate::daemon) fn joint_capabilities_json(caps: &DeviceCapabilities) -> Value {
    json!({
        "kind": "joint",
        "deviceId": "joint_module",
        "label": "通用设备",
        "isJoint": true,
        "isExternal": caps.is_external,
        "canEnable": caps.can_pdo_write,
        "canMotion": caps.can_pdo_write,
        "canCalibrate": true,
        "canGravity": true,
        "canMidi": true,
        "canPdoRead": caps.can_pdo_read,
        "canPdoWrite": caps.can_pdo_write,
        "canSdoRead": caps.can_sdo_read,
        "canSdoWrite": caps.can_sdo_write,
        "canSdoSave": caps.can_sdo_save,
        "canSdoRestore": caps.can_sdo_restore,
        "canStoreSdo": caps.can_sdo_save,
        "canRestoreSdo": caps.can_sdo_restore,
        "canUpdateTransfer": caps.can_update_transfer,
        "supportsSdo": caps.can_sdo_read,
        "supportsPdo": caps.can_pdo_read
    })
}

pub(in crate::daemon) fn tchl_capabilities_json() -> Value {
    let caps = tchl_device_capabilities();
    json!({
        "kind": "actuator",
        "deviceId": "tchl_ethercat",
        "label": "外部执行器 (TCHL)",
        "isJoint": true,
        "isExternal": true,
        "canEnable": true,
        "canMotion": true,
        "canCalibrate": false,
        "canGravity": true,
        "canMidi": false,
        "canPdoRead": caps.can_pdo_read,
        "canPdoWrite": caps.can_pdo_write,
        "canSdoRead": caps.can_sdo_read,
        "canSdoWrite": caps.can_sdo_write,
        "canSdoSave": caps.can_sdo_save,
        "canSdoRestore": caps.can_sdo_restore,
        "canStoreSdo": caps.can_sdo_save,
        "canRestoreSdo": caps.can_sdo_restore,
        "canUpdateTransfer": caps.can_update_transfer,
        "supportsSdo": caps.can_sdo_read,
        "supportsPdo": caps.can_pdo_read
    })
}

pub(in crate::daemon) fn huayan_capabilities_json() -> Value {
    let caps = huayan_device_capabilities();
    json!({
        "kind": "actuator",
        "deviceId": "huayan_ethercat",
        "label": "外部执行器 (华沿)",
        "isJoint": true,
        "isExternal": true,
        "canEnable": true,
        "canMotion": true,
        "canCalibrate": false,
        "canGravity": true,
        "canMidi": false,
        "canPdoRead": caps.can_pdo_read,
        "canPdoWrite": caps.can_pdo_write,
        "canSdoRead": caps.can_sdo_read,
        "canSdoWrite": caps.can_sdo_write,
        "canSdoSave": caps.can_sdo_save,
        "canSdoRestore": caps.can_sdo_restore,
        "canStoreSdo": caps.can_sdo_save,
        "canRestoreSdo": caps.can_sdo_restore,
        "canUpdateTransfer": caps.can_update_transfer,
        "supportsSdo": caps.can_sdo_read,
        "supportsPdo": caps.can_pdo_read
    })
}

pub(in crate::daemon) fn yita_capabilities_json(can_save: bool, can_restore: bool) -> Value {
    let caps = yita_device_capabilities(can_save, can_restore);
    json!({
        "kind": "actuator",
        "deviceId": "yita_ethercat",
        "label": "外部执行器 (YITA)",
        "isJoint": true,
        "isExternal": true,
        "canEnable": true,
        "canMotion": true,
        "canCalibrate": false,
        "canGravity": true,
        "canMidi": false,
        "canPdoRead": caps.can_pdo_read,
        "canPdoWrite": caps.can_pdo_write,
        "canSdoRead": caps.can_sdo_read,
        "canSdoWrite": caps.can_sdo_write,
        "canSdoSave": caps.can_sdo_save,
        "canSdoRestore": caps.can_sdo_restore,
        "canStoreSdo": caps.can_sdo_save,
        "canRestoreSdo": caps.can_sdo_restore,
        "canUpdateTransfer": caps.can_update_transfer,
        "supportsSdo": caps.can_sdo_read,
        "supportsPdo": caps.can_pdo_read
    })
}
