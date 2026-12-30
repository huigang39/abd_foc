use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebuggerProbeInfo {
    pub id: String,
    pub kind: String,
    pub product: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial: Option<u32>,
    pub serial_text: String,
}

impl DebuggerProbeInfo {
    pub fn jlink(serial: u32, raw_product: &str) -> Self {
        let product = clean_jlink_product_name(raw_product);
        let serial_text = serial.to_string();
        Self {
            id: serial_text.clone(),
            kind: "jlink".into(),
            product,
            serial: Some(serial),
            serial_text,
        }
    }

    pub fn usb_other(kind: &str, product: &str, serial_text: &str) -> Self {
        let clean_sn = serial_text.trim();
        let id = if clean_sn.is_empty() {
            kind.to_owned()
        } else {
            format!("{kind}:{clean_sn}")
        };
        Self {
            id,
            kind: kind.to_owned(),
            product: product.trim().to_owned(),
            serial: None,
            serial_text: clean_sn.to_owned(),
        }
    }

    pub fn display_label(&self) -> String {
        if self.serial_text.is_empty() {
            self.product.clone()
        } else {
            format!("{} · {}", self.product, self.serial_text)
        }
    }

    pub fn to_option_json(&self) -> Value {
        json!({
            "value": self.id,
            "label": self.display_label(),
            "note": "USB",
            "kind": self.kind,
            "product": self.product
        })
    }
}

pub fn clean_jlink_product_name(raw: &str) -> String {
    let trimmed = raw
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .trim();
    if trimmed.is_empty() {
        return "J-Link".into();
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.contains("STLINK") || upper.contains("ST-LINK") {
        if upper.contains("OB") || upper.starts_with("J-LINK") {
            return "J-Link OB (ST-Link)".into();
        }
        return "ST-Link".into();
    }
    if upper.starts_with("J-LINK OB") {
        return "J-Link OB".into();
    }
    trimmed.to_owned()
}

pub(super) fn classify_usb_vid_pid(vid: u16, pid: u16) -> Option<(&'static str, &'static str)> {
    match (vid, pid) {
        (0x1366, _) => Some(("jlink", "J-Link")),
        (0x0483, 0x3744) => Some(("stlink", "ST-Link")),
        (0x0483, 0x3748) => Some(("stlink", "ST-Link/V2")),
        (0x0483, 0x374B | 0x3752) => Some(("stlink", "ST-Link/V2-1")),
        (0x0483, 0x374D | 0x374E | 0x374F | 0x3753 | 0x3754) => Some(("stlink", "ST-Link/V3")),
        (0x0D28, 0x0204) => Some(("cmsis_dap", "DAPLink")),
        (0xC251, _) => Some(("cmsis_dap", "ULINK / CMSIS-DAP")),
        (0x1FC9, 0x0090 | 0x0132 | 0x0143) => Some(("cmsis_dap", "MCU-Link")),
        (0x1A86, 0x8010 | 0x8012) => Some(("cmsis_dap", "WCH-Link")),
        (0x28E9, 0x058F) => Some(("cmsis_dap", "GD-Link")),
        _ => None,
    }
}

fn clean_usb_serial(raw: &str) -> String {
    let s = raw.trim();
    if s.contains('&') {
        return String::new();
    }
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

#[cfg(windows)]
pub(super) fn list_os_usb_debuggers() -> Vec<DebuggerProbeInfo> {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::{
        Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS},
        System::Registry::{
            HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumValueW, RegOpenKeyExW,
        },
    };

    fn wide_null(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn parse_instance_id(instance: &str) -> Option<(u16, u16, String)> {
        let mut parts = instance.split('\\');
        let bus = parts.next()?;
        if !bus.eq_ignore_ascii_case("USB") {
            return None;
        }
        let hw = parts.next()?;
        let serial_part = parts.next().unwrap_or("");
        let upper = hw.to_ascii_uppercase();
        if upper.contains("&MI_") {
            return None;
        }
        let vid_idx = upper.find("VID_")?;
        let pid_idx = upper.find("PID_")?;
        let vid = u16::from_str_radix(upper.get(vid_idx + 4..vid_idx + 8)?, 16).ok()?;
        let pid = u16::from_str_radix(upper.get(pid_idx + 4..pid_idx + 8)?, 16).ok()?;
        Some((vid, pid, clean_usb_serial(serial_part)))
    }

    let mut out: Vec<DebuggerProbeInfo> = Vec::new();
    for service in ["usbccgp", "WINUSB", "STTub30", "stlink_winusb", "HidUsb"] {
        let subkey = wide_null(&format!(
            r"SYSTEM\CurrentControlSet\Services\{service}\Enum"
        ));
        let mut hkey: HKEY = ptr::null_mut();
        let status =
            unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if status != ERROR_SUCCESS {
            continue;
        }
        let mut index = 0u32;
        loop {
            let mut name_buf = [0u16; 64];
            let mut name_len = name_buf.len() as u32;
            let mut data_buf = [0u16; 256];
            let mut data_bytes = (data_buf.len() * 2) as u32;
            let mut val_type = 0u32;
            let ret = unsafe {
                RegEnumValueW(
                    hkey,
                    index,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    ptr::null(),
                    &mut val_type,
                    data_buf.as_mut_ptr() as *mut u8,
                    &mut data_bytes,
                )
            };
            if ret == ERROR_NO_MORE_ITEMS {
                break;
            }
            index += 1;
            if ret != ERROR_SUCCESS || val_type != REG_SZ {
                continue;
            }
            let val_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            if !val_name.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let u16_len = (data_bytes as usize / 2).min(data_buf.len());
            let mut slice = &data_buf[..u16_len];
            while slice.last() == Some(&0) {
                slice = &slice[..slice.len() - 1];
            }
            let instance = String::from_utf16_lossy(slice);
            let Some((vid, pid, serial_str)) = parse_instance_id(&instance) else {
                continue;
            };
            let Some((kind, product)) = classify_usb_vid_pid(vid, pid) else {
                continue;
            };
            let info = if kind == "jlink" {
                let trimmed_zero = serial_str.trim_start_matches('0');
                let num_str = if trimmed_zero.is_empty() {
                    "0"
                } else {
                    trimmed_zero
                };
                if let Ok(sn) = num_str.parse::<u32>()
                    && sn > 0
                {
                    DebuggerProbeInfo::jlink(sn, product)
                } else {
                    continue;
                }
            } else {
                DebuggerProbeInfo::usb_other(kind, product, &serial_str)
            };
            if !out.iter().any(|existing| existing.id == info.id) {
                out.push(info);
            }
        }
        unsafe {
            RegCloseKey(hkey);
        }
    }
    out
}

#[cfg(target_os = "linux")]
pub(super) fn list_os_usb_debuggers() -> Vec<DebuggerProbeInfo> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir("/sys/bus/usb/devices") else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(vid_s) = std::fs::read_to_string(p.join("idVendor")) else {
            continue;
        };
        let Ok(pid_s) = std::fs::read_to_string(p.join("idProduct")) else {
            continue;
        };
        let Ok(vid) = u16::from_str_radix(vid_s.trim(), 16) else {
            continue;
        };
        let Ok(pid) = u16::from_str_radix(pid_s.trim(), 16) else {
            continue;
        };
        let serial_raw = std::fs::read_to_string(p.join("serial")).unwrap_or_default();
        let prod_raw = std::fs::read_to_string(p.join("product")).unwrap_or_default();
        let serial_str = clean_usb_serial(&serial_raw);
        let classified = classify_usb_vid_pid(vid, pid).or_else(|| {
            let upper = prod_raw.to_ascii_uppercase();
            if upper.contains("CMSIS-DAP") || upper.contains("DAPLINK") {
                Some(("cmsis_dap", "CMSIS-DAP"))
            } else if upper.contains("ST-LINK") || upper.contains("STLINK") {
                Some(("stlink", "ST-Link"))
            } else {
                None
            }
        });
        let Some((kind, default_prod)) = classified else {
            continue;
        };
        let info = if kind == "jlink" {
            let trimmed_zero = serial_str.trim_start_matches('0');
            if let Ok(sn) = trimmed_zero.parse::<u32>()
                && sn > 0
            {
                DebuggerProbeInfo::jlink(
                    sn,
                    if prod_raw.trim().is_empty() {
                        default_prod
                    } else {
                        prod_raw.trim()
                    },
                )
            } else {
                continue;
            }
        } else {
            DebuggerProbeInfo::usb_other(kind, default_prod, &serial_str)
        };
        if !out.iter().any(|existing| existing.id == info.id) {
            out.push(info);
        }
    }
    out
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(super) fn list_os_usb_debuggers() -> Vec<DebuggerProbeInfo> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_jlink_and_stlink_product_labels() {
        assert_eq!(
            DebuggerProbeInfo::jlink(609021416, "J-Link Pro").display_label(),
            "J-Link Pro · 609021416"
        );
        assert_eq!(
            DebuggerProbeInfo::jlink(175070328, "").display_label(),
            "J-Link · 175070328"
        );
        assert_eq!(
            DebuggerProbeInfo::jlink(123456, "J-Link OB-STM32F072-128KB-CortexM").display_label(),
            "J-Link OB · 123456"
        );
        assert_eq!(
            DebuggerProbeInfo::jlink(777888, "J-Link STLink V21").display_label(),
            "J-Link OB (ST-Link) · 777888"
        );
        assert_eq!(
            DebuggerProbeInfo::usb_other("stlink", "ST-Link/V2-1", "066FFF55").display_label(),
            "ST-Link/V2-1 · 066FFF55"
        );
        assert_eq!(
            classify_usb_vid_pid(0x0483, 0x374B),
            Some(("stlink", "ST-Link/V2-1"))
        );
        assert_eq!(
            classify_usb_vid_pid(0x0483, 0x374E),
            Some(("stlink", "ST-Link/V3"))
        );
        assert_eq!(
            classify_usb_vid_pid(0x0D28, 0x0204),
            Some(("cmsis_dap", "DAPLink"))
        );
    }
}
