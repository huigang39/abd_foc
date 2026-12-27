use crate::transport::ethercat::native;
use std::ffi::CStr;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub friendly_name: String,
    pub description: String,
    pub link_up: Option<bool>,
}

impl Adapter {
    pub fn display_name(&self) -> String {
        let friendly = self.friendly_name.trim();
        let desc = self.description.trim();
        match (friendly.is_empty(), desc.is_empty()) {
            (false, false) if friendly.eq_ignore_ascii_case(desc) => desc.to_owned(),
            (false, false) => format!("{friendly} · {desc}"),
            (true, false) => desc.to_owned(),
            (false, true) => friendly.to_owned(),
            (true, true) => self.name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RawAdapter {
    name: String,
    description: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct OsAdapterMeta {
    friendly_name: String,
    description: String,
    is_hardware: bool,
    is_wired_ethernet: bool,
    link_up: Option<bool>,
}

pub fn adapters() -> Result<Vec<Adapter>, String> {
    if !super::available() {
        return Err("请安装 Npcap 后重启程序".into());
    }
    let mut rows: Vec<native::Adapter> = (0..64).map(|_| unsafe { std::mem::zeroed() }).collect();
    let count = unsafe { native::ethercat_adapters(rows.as_mut_ptr(), rows.len() as i32) };
    let raw: Vec<RawAdapter> = rows
        .iter()
        .take(count.max(0) as usize)
        .map(|row| RawAdapter {
            name: unsafe { CStr::from_ptr(row.name.as_ptr()) }
                .to_string_lossy()
                .trim()
                .to_owned(),
            description: unsafe { CStr::from_ptr(row.description.as_ptr()) }
                .to_string_lossy()
                .trim()
                .to_owned(),
        })
        .filter(|row| !row.name.is_empty())
        .collect();

    Ok(filter_and_enrich_adapters(raw, platform_adapter_metadata()))
}

fn filter_and_enrich_adapters(
    raw: Vec<RawAdapter>,
    os_meta: Option<std::collections::HashMap<String, OsAdapterMeta>>,
) -> Vec<Adapter> {
    let mut out = Vec::new();
    for item in raw {
        if is_windows_npf_name(&item.name) && extract_windows_guid(&item.name).is_none() {
            continue;
        }
        let lookup_key = extract_windows_guid(&item.name).unwrap_or_else(|| item.name.clone());
        let meta = os_meta.as_ref().and_then(|map| map.get(&lookup_key));

        let (friendly_name, description, link_up) = if let Some(meta) = meta {
            if !meta.is_hardware || !meta.is_wired_ethernet {
                continue;
            }
            let desc = if meta.description.trim().is_empty() {
                item.description.clone()
            } else {
                meta.description.trim().to_owned()
            };
            (meta.friendly_name.trim().to_owned(), desc, meta.link_up)
        } else {
            (String::new(), item.description.clone(), None)
        };

        if is_obviously_non_ethercat(&item.name, &friendly_name, &description) {
            continue;
        }

        out.push(Adapter {
            name: item.name,
            friendly_name,
            description,
            link_up,
        });
    }

    out.sort_by(|a, b| {
        let rank = |link_up: Option<bool>| match link_up {
            Some(true) => 0u8,
            Some(false) => 1u8,
            None => 2u8,
        };
        rank(a.link_up)
            .cmp(&rank(b.link_up))
            .then_with(|| a.display_name().cmp(&b.display_name()))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

fn is_windows_npf_name(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with(r"\device\npf_")
}

fn extract_windows_guid(name: &str) -> Option<String> {
    let start = name.find('{')?;
    let end = name[start..].find('}')? + start;
    let guid = &name[start..=end];
    if guid.len() == 38 {
        Some(guid.to_ascii_uppercase())
    } else {
        None
    }
}

fn is_obviously_non_ethercat(name: &str, friendly_name: &str, description: &str) -> bool {
    let lower_name = name.trim().to_ascii_lowercase();
    if lower_name.is_empty() {
        return true;
    }

    const EXACT_NAMES: &[&str] = &[
        "lo",
        "lo0",
        "any",
        "nflog",
        "nfqueue",
        "dbus-system",
        "dbus-session",
        "bluetooth-monitor",
        "bluetooth0",
        "randpkt",
        "ciscodump",
        "etwdump",
        "udpdump",
        "sshdump",
    ];
    if EXACT_NAMES.contains(&lower_name.as_str()) || lower_name.contains("loopback") {
        return true;
    }

    if !lower_name.starts_with(r"\device\") {
        const NON_ETHERCAT_PREFIXES: &[&str] = &[
            "wlan",
            "wlp",
            "wlo",
            "wlx",
            "wwan",
            "wwp",
            "docker",
            "veth",
            "virbr",
            "vmnet",
            "vboxnet",
            "br-",
            "tun",
            "tap",
            "utun",
            "wg",
            "tailscale",
            "zt",
            "awdl",
            "llw",
            "anpi",
            "gif",
            "stf",
            "bridge",
            "pktap",
            "ipsec",
            "xhc",
        ];
        if NON_ETHERCAT_PREFIXES
            .iter()
            .any(|prefix| lower_name.starts_with(prefix))
        {
            return true;
        }
        if lower_name
            .strip_prefix("ap")
            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
        {
            return true;
        }
    }

    let combined = format!(
        "{}\n{}",
        friendly_name.trim().to_ascii_lowercase(),
        description.trim().to_ascii_lowercase()
    );
    const NON_ETHERCAT_KEYWORDS: &[&str] = &[
        "loopback",
        "wi-fi",
        "wifi",
        "wireless",
        "wlan",
        "802.11",
        "bluetooth",
        "蓝牙",
        "personal area network",
        "mobile broadband",
        "wwan",
        "cellular",
        "wan miniport",
        "hyper-v",
        "vethernet",
        "vswitch",
        "virtual switch",
        "virtual adapter",
        "virtual ethernet",
        "virtualbox",
        "vmware",
        "vboxnet",
        "tap-windows",
        "tap-provider",
        "wintun",
        "wireguard",
        "tailscale",
        "zerotier",
        "openvpn",
        "anyconnect",
        "fortinet",
        "sangfor",
        "teredo",
        "isatap",
        "6to4",
        "ip-https",
        "kernel debug",
        "内核调试",
        "pseudo-interface",
        "km-test",
        "ndiswan",
        "pppoe",
        "l2tp",
        "pptp",
        "sstp",
        "ikev2",
        "clash",
        "mihomo",
        "sing-box",
        "metacubex",
        "softether",
        "hamachi",
        "radmin vpn",
        "nordlynx",
        "mullvad",
        "protonvpn",
    ];
    NON_ETHERCAT_KEYWORDS.iter().any(|kw| combined.contains(kw))
}

#[cfg(target_os = "windows")]
fn platform_adapter_metadata() -> Option<std::collections::HashMap<String, OsAdapterMeta>> {
    use std::collections::HashMap;
    use windows_sys::Win32::Foundation::NO_ERROR;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIfTable2, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_FASTETHER,
        IF_TYPE_GIGABITETHERNET, MIB_IF_TABLE2,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::{
        IfOperStatusUp, MediaConnectStateConnected, NdisMedium802_3, NdisPhysicalMedium802_3,
        NdisPhysicalMediumUnspecified,
    };

    struct TableGuard(*mut MIB_IF_TABLE2);
    impl Drop for TableGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { FreeMibTable(self.0.cast()) };
            }
        }
    }

    let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
    let status = unsafe { GetIfTable2(&mut table) };
    if status != NO_ERROR || table.is_null() {
        return None;
    }
    let _guard = TableGuard(table);

    let count = unsafe { (*table).NumEntries } as usize;
    let rows = unsafe { std::slice::from_raw_parts((*table).Table.as_ptr(), count) };
    let mut map = HashMap::with_capacity(count);
    for row in rows {
        let flags = row.InterfaceAndOperStatusFlags._bitfield;
        let is_filter = (flags & 0x02) != 0;
        if is_filter {
            continue;
        }
        let is_hardware = (flags & 0x01) != 0;
        let is_ethernet_type = matches!(
            row.Type,
            IF_TYPE_ETHERNET_CSMACD | IF_TYPE_FASTETHER | IF_TYPE_GIGABITETHERNET
        );
        let is_ethernet_medium = row.MediaType == NdisMedium802_3
            && (row.PhysicalMediumType == NdisPhysicalMedium802_3
                || row.PhysicalMediumType == NdisPhysicalMediumUnspecified);
        let link_up = Some(
            row.MediaConnectState == MediaConnectStateConnected || row.OperStatus == IfOperStatusUp,
        );
        let g = row.InterfaceGuid;
        let guid = format!(
            "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
            g.data1,
            g.data2,
            g.data3,
            g.data4[0],
            g.data4[1],
            g.data4[2],
            g.data4[3],
            g.data4[4],
            g.data4[5],
            g.data4[6],
            g.data4[7],
        );
        map.insert(
            guid,
            OsAdapterMeta {
                friendly_name: utf16_nul_to_string(&row.Alias),
                description: utf16_nul_to_string(&row.Description),
                is_hardware,
                is_wired_ethernet: is_ethernet_type && is_ethernet_medium,
                link_up,
            },
        );
    }
    Some(map)
}

#[cfg(target_os = "windows")]
fn utf16_nul_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_owned()
}

#[cfg(target_os = "linux")]
fn platform_adapter_metadata() -> Option<std::collections::HashMap<String, OsAdapterMeta>> {
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;

    let net_dir = Path::new("/sys/class/net");
    let entries = fs::read_dir(net_dir).ok()?;
    let mut map = HashMap::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let base = entry.path();
        let is_hardware = base.join("device").exists();
        let arphrd_ether = fs::read_to_string(base.join("type"))
            .ok()
            .is_some_and(|s| s.trim() == "1");
        let is_wireless = base.join("wireless").exists()
            || fs::read_to_string(base.join("uevent"))
                .ok()
                .is_some_and(|u| u.contains("DEVTYPE=wlan"));
        let link_up = fs::read_to_string(base.join("carrier"))
            .ok()
            .and_then(|s| match s.trim() {
                "1" => Some(true),
                "0" => Some(false),
                _ => None,
            });
        map.insert(
            name.clone(),
            OsAdapterMeta {
                friendly_name: name,
                description: String::new(),
                is_hardware,
                is_wired_ethernet: arphrd_ether && !is_wireless,
                link_up,
            },
        );
    }
    Some(map)
}

#[cfg(target_os = "macos")]
fn platform_adapter_metadata() -> Option<std::collections::HashMap<String, OsAdapterMeta>> {
    use std::collections::HashMap;

    let mut addrs: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut addrs) } != 0 || addrs.is_null() {
        return None;
    }
    let mut map: HashMap<String, OsAdapterMeta> = HashMap::new();
    let mut cur = addrs;
    while !cur.is_null() {
        let ifa = unsafe { &*cur };
        if !ifa.ifa_name.is_null() {
            let name = unsafe { CStr::from_ptr(ifa.ifa_name) }
                .to_string_lossy()
                .into_owned();
            let flags = ifa.ifa_flags as i32;
            let is_loopback = (flags & libc::IFF_LOOPBACK) != 0;
            let is_pointopoint = (flags & libc::IFF_POINTOPOINT) != 0;
            let is_up_running = (flags & libc::IFF_UP) != 0 && (flags & libc::IFF_RUNNING) != 0;
            let is_af_link = !ifa.ifa_addr.is_null()
                && unsafe { (*ifa.ifa_addr).sa_family as i32 } == libc::AF_LINK;
            if is_af_link && !is_loopback && !is_pointopoint {
                let wired_candidate = name.starts_with("en");
                map.insert(
                    name.clone(),
                    OsAdapterMeta {
                        friendly_name: name,
                        description: String::new(),
                        is_hardware: wired_candidate,
                        is_wired_ethernet: wired_candidate,
                        link_up: Some(is_up_running),
                    },
                );
            }
        }
        cur = ifa.ifa_next;
    }
    unsafe {
        libc::freeifaddrs(addrs);
    }
    Some(map)
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn platform_adapter_metadata() -> Option<std::collections::HashMap<String, OsAdapterMeta>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn raw(name: &str, description: &str) -> RawAdapter {
        RawAdapter {
            name: name.into(),
            description: description.into(),
        }
    }

    fn meta(
        friendly_name: &str,
        description: &str,
        is_hardware: bool,
        is_wired_ethernet: bool,
        link_up: Option<bool>,
    ) -> OsAdapterMeta {
        OsAdapterMeta {
            friendly_name: friendly_name.into(),
            description: description.into(),
            is_hardware,
            is_wired_ethernet,
            link_up,
        }
    }

    #[test]
    fn windows_filters_non_ethercat_and_formats_names() {
        let raws = vec![
            raw(
                r"\Device\NPF_{6D5D8FBC-1DDD-410E-8EDD-5207DA28BC14}",
                "WAN Miniport (Network Monitor)",
            ),
            raw(
                r"\Device\NPF_{DFB2D5AD-6E87-47D7-B25E-EF557930F594}",
                "Intel(R) Wi-Fi 6 AX201 160MHz",
            ),
            raw(
                r"\Device\NPF_{0B19CC45-C096-4010-9858-EA51C920CA19}",
                "Bluetooth Device (Personal Area Network)",
            ),
            raw(
                r"\Device\NPF_{D84CB1DD-1F4E-4E72-952E-227DD7303A36}",
                "Hyper-V Virtual Ethernet Adapter #3",
            ),
            raw(
                r"\Device\NPF_Loopback",
                "Adapter for loopback traffic capture",
            ),
            raw(
                r"\Device\NPF_{B36BFC28-444A-415E-A413-A8618AAB7D81}",
                "TAP-Windows Adapter V9 #2",
            ),
            raw(
                r"\Device\NPF_{11111111-2222-3333-4444-555555555555}",
                "Realtek USB GbE Family Controller",
            ),
            raw(
                r"\Device\NPF_{0ECAD68B-4DD4-4544-A307-B68E62D45222}",
                "Realtek Gaming 2.5GbE Family Controller",
            ),
        ];

        let mut os_meta = HashMap::new();
        os_meta.insert(
            "{6D5D8FBC-1DDD-410E-8EDD-5207DA28BC14}".into(),
            meta(
                "本地连接* 8",
                "WAN Miniport (Network Monitor)",
                false,
                true,
                Some(false),
            ),
        );
        os_meta.insert(
            "{DFB2D5AD-6E87-47D7-B25E-EF557930F594}".into(),
            meta(
                "WLAN",
                "Intel(R) Wi-Fi 6 AX201 160MHz",
                true,
                false,
                Some(true),
            ),
        );
        os_meta.insert(
            "{0B19CC45-C096-4010-9858-EA51C920CA19}".into(),
            meta(
                "蓝牙网络连接",
                "Bluetooth Device (Personal Area Network)",
                false,
                false,
                Some(false),
            ),
        );
        os_meta.insert(
            "{D84CB1DD-1F4E-4E72-952E-227DD7303A36}".into(),
            meta(
                "vEthernet (DEBUG)",
                "Hyper-V Virtual Ethernet Adapter #3",
                false,
                true,
                Some(true),
            ),
        );
        os_meta.insert(
            "{B36BFC28-444A-415E-A413-A8618AAB7D81}".into(),
            meta(
                "以太网 3",
                "TAP-Windows Adapter V9 #2",
                false,
                true,
                Some(false),
            ),
        );
        os_meta.insert(
            "{11111111-2222-3333-4444-555555555555}".into(),
            meta(
                "以太网 2",
                "Realtek USB GbE Family Controller",
                true,
                true,
                Some(false),
            ),
        );
        os_meta.insert(
            "{0ECAD68B-4DD4-4544-A307-B68E62D45222}".into(),
            meta(
                "以太网",
                "Realtek Gaming 2.5GbE Family Controller",
                true,
                true,
                Some(true),
            ),
        );

        let adapters = filter_and_enrich_adapters(raws, Some(os_meta));
        assert_eq!(adapters.len(), 2);
        assert_eq!(
            adapters[0].display_name(),
            "以太网 · Realtek Gaming 2.5GbE Family Controller"
        );
        assert_eq!(adapters[0].link_up, Some(true));
        assert_eq!(
            adapters[1].display_name(),
            "以太网 2 · Realtek USB GbE Family Controller"
        );
        assert_eq!(adapters[1].link_up, Some(false));
    }

    #[test]
    fn fallback_keyword_filter_excludes_obvious_non_ethercat_interfaces() {
        let raws = vec![
            raw("lo", "Loopback"),
            raw("wlan0", "Intel Wi-Fi"),
            raw("docker0", "Docker Bridge"),
            raw("veth1234", ""),
            raw("tailscale0", ""),
            raw("enp3s0", "Intel I225-V"),
            raw(
                r"\Device\NPF_Loopback",
                "Adapter for loopback traffic capture",
            ),
            raw(
                r"\Device\NPF_{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}",
                "VMware Virtual Ethernet Adapter for VMnet8",
            ),
            raw(
                r"\Device\NPF_{12345678-1234-1234-1234-1234567890AB}",
                "ASIX AX88179 USB 3.0 to Gigabit Ethernet Adapter",
            ),
        ];

        let adapters = filter_and_enrich_adapters(raws, None);
        let names: Vec<_> = adapters.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                r"\Device\NPF_{12345678-1234-1234-1234-1234567890AB}",
                "enp3s0",
            ]
        );
    }

    #[test]
    fn display_name_handles_missing_or_duplicate_fields() {
        let a = Adapter {
            name: "enp3s0".into(),
            friendly_name: "enp3s0".into(),
            description: "enp3s0".into(),
            link_up: None,
        };
        assert_eq!(a.display_name(), "enp3s0");

        let b = Adapter {
            name: r"\Device\NPF_{0ECAD68B-4DD4-4544-A307-B68E62D45222}".into(),
            friendly_name: String::new(),
            description: "Realtek Gaming 2.5GbE Family Controller".into(),
            link_up: Some(true),
        };
        assert_eq!(b.display_name(), "Realtek Gaming 2.5GbE Family Controller");

        let c = Adapter {
            name: "eth0".into(),
            friendly_name: String::new(),
            description: String::new(),
            link_up: None,
        };
        assert_eq!(c.display_name(), "eth0");
    }
}
