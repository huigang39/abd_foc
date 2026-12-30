#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NicRealtimeReport {
    pub warnings: Vec<String>,
}

pub fn inspect_nic_realtime(interface: &str) -> NicRealtimeReport {
    #[cfg(target_os = "windows")]
    {
        inspect_windows_nic(interface)
    }
    #[cfg(target_os = "linux")]
    {
        inspect_linux_nic(interface)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let _ = interface;
        NicRealtimeReport::default()
    }
}

#[cfg(target_os = "linux")]
fn inspect_linux_nic(interface: &str) -> NicRealtimeReport {
    use std::fs;
    use std::path::Path;

    let mut warnings = Vec::new();
    let trimmed = interface.trim();
    if trimmed.is_empty() {
        return NicRealtimeReport { warnings };
    }
    let base = Path::new("/sys/class/net").join(trimmed);
    if let Ok(pm) = fs::read_to_string(base.join("device/power/control"))
        && pm.trim() == "auto"
    {
        warnings.push(format!(
            "网卡 {trimmed} 开启了 PCIe 运行时节能 (power/control=auto), 高频周期控制建议切换为 on 以消除休眠唤醒抖动"
        ));
    }
    NicRealtimeReport { warnings }
}

#[cfg(any(target_os = "windows", test))]
fn extract_guid(interface: &str) -> Option<String> {
    let start = interface.find('{')?;
    let end = interface[start..].find('}')? + start;
    let g = &interface[start..=end];
    (g.len() == 38).then(|| g.to_ascii_uppercase())
}

#[cfg(any(target_os = "windows", test))]
fn collect_windows_nic_flags(
    mut read_val: impl FnMut(&str) -> Option<String>,
) -> Vec<&'static str> {
    let mut flags = Vec::new();
    if read_val("*InterruptModeration").as_deref() == Some("1") {
        flags.push("中断节流 (*InterruptModeration=Enabled)");
    }
    if read_val("*EEE").as_deref() == Some("1")
        || read_val("EEELinkAdvertisement").as_deref() == Some("1")
        || read_val("AdvancedEEE").as_deref() == Some("1")
    {
        flags.push("节能以太网 (*EEE=Enabled)");
    }
    if read_val("PowerSavingMode").as_deref() == Some("1") {
        flags.push("省电模式 (PowerSavingMode=Enabled)");
    }
    if read_val("EnableGreenEthernet").as_deref() == Some("1") {
        flags.push("环保节能 (EnableGreenEthernet=Enabled)");
    }
    if read_val("*SelectiveSuspend").as_deref() == Some("1") {
        flags.push("选择性暂停 (*SelectiveSuspend=Enabled)");
    }
    flags
}

#[cfg(target_os = "windows")]
fn inspect_windows_nic(interface: &str) -> NicRealtimeReport {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
        RegQueryValueExW,
    };

    let mut warnings = Vec::new();
    let Some(target_guid) = extract_guid(interface) else {
        return NicRealtimeReport { warnings };
    };

    let class_path: Vec<u16> =
        "SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e972-e325-11ce-bfc1-08002be10318}\0"
            .encode_utf16()
            .collect();
    let mut class_key: HKEY = std::ptr::null_mut();
    let open_ok = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            class_path.as_ptr(),
            0,
            KEY_READ,
            &mut class_key,
        )
    };
    if open_ok != ERROR_SUCCESS || class_key.is_null() {
        return NicRealtimeReport { warnings };
    }

    let read_reg_str = |k: HKEY, name: &str| -> Option<String> {
        let mut wname: Vec<u16> = name.encode_utf16().collect();
        wname.push(0);
        let mut ty: u32 = 0;
        let mut buf = [0u16; 128];
        let mut bytes = (buf.len() * 2) as u32;
        let st = unsafe {
            RegQueryValueExW(
                k,
                wname.as_ptr(),
                std::ptr::null(),
                &mut ty,
                buf.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if st != ERROR_SUCCESS || ty != REG_SZ || bytes < 2 {
            return None;
        }
        let u16_len = (bytes as usize / 2).min(buf.len());
        let end = buf[..u16_len]
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(u16_len);
        Some(String::from_utf16_lossy(&buf[..end]).trim().to_owned())
    };

    for idx in 0..256u32 {
        let mut sub_name = [0u16; 64];
        let mut sub_len = sub_name.len() as u32;
        let st = unsafe {
            RegEnumKeyExW(
                class_key,
                idx,
                sub_name.as_mut_ptr(),
                &mut sub_len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if st != ERROR_SUCCESS {
            break;
        }
        sub_name[sub_len as usize] = 0;
        let mut sub_key: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(class_key, sub_name.as_ptr(), 0, KEY_READ, &mut sub_key) }
            != ERROR_SUCCESS
            || sub_key.is_null()
        {
            continue;
        }
        let matched = read_reg_str(sub_key, "NetCfgInstanceId")
            .is_some_and(|id| id.eq_ignore_ascii_case(&target_guid));
        if matched {
            let flags = collect_windows_nic_flags(|name| read_reg_str(sub_key, name));
            if !flags.is_empty() {
                warnings.push(format!(
                    "当前 EtherCAT 网卡开启了 {}, 可能引起 50 us - 25 ms 收包延迟抖动; 建议在网卡高级属性中将其关闭",
                    flags.join(" 与 ")
                ));
            }
            unsafe {
                let _ = RegCloseKey(sub_key);
            }
            break;
        }
        unsafe {
            let _ = RegCloseKey(sub_key);
        }
    }

    unsafe {
        let _ = RegCloseKey(class_key);
    }
    NicRealtimeReport { warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_interface_returns_clean_report() {
        let report = inspect_nic_realtime("");
        assert!(report.warnings.is_empty());
        assert_eq!(
            extract_guid(r"\Device\NPF_{0ecad68b-4dd4-4544-a307-b68e62d45222}"),
            Some("{0ECAD68B-4DD4-4544-A307-B68E62D45222}".to_owned())
        );
        assert_eq!(extract_guid("en0"), None);
        assert!(!super::super::backend_label().is_empty());
    }

    #[test]
    fn detects_realtek_power_saving_and_green_ethernet_flags() {
        let flags = collect_windows_nic_flags(|key| match key {
            "*InterruptModeration" | "*EEE" | "AdvancedEEE" => Some("0".to_owned()),
            "PowerSavingMode" | "EnableGreenEthernet" => Some("1".to_owned()),
            _ => None,
        });
        assert_eq!(
            flags,
            vec![
                "省电模式 (PowerSavingMode=Enabled)",
                "环保节能 (EnableGreenEthernet=Enabled)",
            ]
        );
    }
}
