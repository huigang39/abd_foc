use super::{
    FSA_FAST_PORT, FsaDiscoveredDevice, FsaEndpoint, compare_dotted_versions,
    discover_outbound_ipv4, ota_http::EphemeralOtaHttpServer, parse_root_json_to_device,
    probe_fsa_device, trim_c_json_bytes, verify_fsa_v3_ota_image,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cmp::Ordering,
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

pub const DEFAULT_FSA_COS_BASE_URL: &str = "http://fsa-1302548221.cos.ap-shanghai.myqcloud.com";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsaV2OtaTarget {
    Comm,
    Driver,
}

impl FsaV2OtaTarget {
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "comm" | "esp32" | "communication" | "firmware" => Ok(Self::Comm),
            "driver" | "drv" | "stm32" | "motor" => Ok(Self::Driver),
            other => Err(format!(
                "FSA v2 具有通信芯片与驱动芯片两个独立升级目标, 请明确指定 otaTarget 为 \"comm\" 或 \"driver\" (当前: \"{other}\")"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Comm => "comm",
            Self::Driver => "driver",
        }
    }

    pub fn chip_label(self) -> &'static str {
        match self {
            Self::Comm => "通信芯片 (ESP32)",
            Self::Driver => "驱动芯片 (STM32)",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsaOtaVersionOption {
    pub value: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub channel: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub companion_version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsaCloudVersionCatalog {
    pub base_url: String,
    pub v3_versions: Vec<FsaOtaVersionOption>,
    pub v2_comm_versions: Vec<FsaOtaVersionOption>,
    pub v2_driver_versions: Vec<FsaOtaVersionOption>,
}

pub fn ota_base_url() -> String {
    if let Ok(raw) = std::env::var("RTLINK_FSA_OTA_BASE_URL") {
        let trimmed = raw.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    DEFAULT_FSA_COS_BASE_URL.to_owned()
}

fn system_curl() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(root) = std::env::var_os("SystemRoot") {
            let candidate = PathBuf::from(root).join("System32").join("curl.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
        PathBuf::from("curl.exe")
    }
    #[cfg(not(windows))]
    {
        for candidate in ["/usr/bin/curl", "/bin/curl"] {
            let path = PathBuf::from(candidate);
            if path.is_file() {
                return path;
            }
        }
        PathBuf::from("curl")
    }
}

pub fn http_get_bytes(url: &str, timeout_secs: u64) -> Result<Vec<u8>, String> {
    if let Some(local_raw) = url.strip_prefix("file://") {
        let clean = local_raw.trim_start_matches('/');
        let path = if cfg!(windows) && clean.as_bytes().get(1) == Some(&b':') {
            PathBuf::from(clean)
        } else {
            PathBuf::from(local_raw)
        };
        return std::fs::read(&path)
            .map_err(|e| format!("读取本地 OTA 资源 {} 失败: {e}", path.display()));
    }
    let max_time = timeout_secs.max(3).to_string();
    let mut cmd = Command::new(system_curl());
    cmd.args([
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=http,https",
        "--connect-timeout",
        "8",
        "--max-time",
        &max_time,
        url,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("调用系统 curl 拉取 {url} 失败: {e}"))?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        return Err(if detail.is_empty() {
            format!("拉取云端 OTA 资源失败 ({url}): HTTP 状态异常")
        } else {
            format!("拉取云端 OTA 资源失败 ({url}): {detail}")
        });
    }
    Ok(out.stdout)
}

fn clean_version_token(raw: &str) -> String {
    raw.trim().trim_start_matches(['v', 'V']).trim().to_owned()
}

pub fn parse_cloud_version_catalog(
    base_url: &str,
    assistant_json: Option<&Value>,
    tool2_json: Option<&Value>,
    ota_config_json: Option<&Value>,
) -> FsaCloudVersionCatalog {
    let mut v3_map: BTreeMap<String, FsaOtaVersionOption> = BTreeMap::new();
    let mut v2_comm_map: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    let mut v2_drv_map: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();

    for doc in [assistant_json, tool2_json].into_iter().flatten() {
        if let Some(arr) = doc.get("V3_FSA_version").and_then(Value::as_array) {
            for item in arr {
                let ver = clean_version_token(item.as_str().unwrap_or(""));
                if !ver.is_empty() {
                    v3_map
                        .entry(ver.clone())
                        .or_insert_with(|| FsaOtaVersionOption {
                            label: format!("v{ver} (MCU 固件)"),
                            value: ver,
                            channel: "release".into(),
                            companion_version: String::new(),
                        });
                }
            }
        }
    }

    if let Some(arr) = assistant_json
        .and_then(|d| d.get("FSA_version"))
        .and_then(Value::as_array)
    {
        for pair in arr {
            let comm = clean_version_token(
                pair.get("comm_version")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            let drv = clean_version_token(
                pair.get("drv_version")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            );
            if !comm.is_empty() {
                let entry = v2_comm_map
                    .entry(comm.clone())
                    .or_insert_with(|| (drv.clone(), Vec::new()));
                if entry.0.is_empty() && !drv.is_empty() {
                    entry.0 = drv.clone();
                }
                if !drv.is_empty() {
                    let tag = format!("配套驱动 v{drv}");
                    if !entry.1.contains(&tag) {
                        entry.1.push(tag);
                    }
                }
            }
            if !drv.is_empty() {
                let entry = v2_drv_map
                    .entry(drv)
                    .or_insert_with(|| (comm.clone(), Vec::new()));
                if entry.0.is_empty() && !comm.is_empty() {
                    entry.0 = comm.clone();
                }
                if !comm.is_empty() {
                    let tag = format!("配套通信 v{comm}");
                    if !entry.1.contains(&tag) {
                        entry.1.push(tag);
                    }
                }
            }
        }
    }

    if let Some(cfg) = ota_config_json.and_then(Value::as_object) {
        for (channel_key, channel_label) in [
            ("factory", "生产版"),
            ("devel", "开发版"),
            ("test", "测试版"),
            ("other", "其他版"),
        ] {
            let Some(sec) = cfg.get(channel_key).and_then(Value::as_object) else {
                continue;
            };
            if let Some(comm_ver) = sec
                .get("fsa_comm")
                .and_then(|v| v.get("version"))
                .and_then(Value::as_str)
            {
                let ver = clean_version_token(comm_ver);
                if !ver.is_empty() {
                    let entry = v2_comm_map
                        .entry(ver)
                        .or_insert_with(|| (String::new(), Vec::new()));
                    let badge = channel_label.to_owned();
                    if !entry.1.contains(&badge) {
                        entry.1.push(badge);
                    }
                }
            }
            if let Some(drv_ver) = sec
                .get("fsa_driver")
                .and_then(|v| v.get("version"))
                .and_then(Value::as_str)
            {
                let ver = clean_version_token(drv_ver);
                if !ver.is_empty() {
                    let entry = v2_drv_map
                        .entry(ver)
                        .or_insert_with(|| (String::new(), Vec::new()));
                    let badge = channel_label.to_owned();
                    if !entry.1.contains(&badge) {
                        entry.1.push(badge);
                    }
                }
            }
        }
    }

    let mut v3_versions: Vec<FsaOtaVersionOption> = v3_map.into_values().collect();
    v3_versions.sort_by(|a, b| compare_dotted_versions(&b.value, &a.value));

    let mut v2_comm_versions: Vec<FsaOtaVersionOption> = v2_comm_map
        .into_iter()
        .map(|(ver, (companion, notes))| {
            let suffix = if notes.is_empty() {
                "通信芯片".to_owned()
            } else {
                notes.join(" / ")
            };
            FsaOtaVersionOption {
                label: format!("v{ver} ({suffix})"),
                value: ver,
                channel: "comm".into(),
                companion_version: companion,
            }
        })
        .collect();
    v2_comm_versions.sort_by(|a, b| compare_dotted_versions(&b.value, &a.value));

    let mut v2_driver_versions: Vec<FsaOtaVersionOption> = v2_drv_map
        .into_iter()
        .map(|(ver, (companion, notes))| {
            let suffix = if notes.is_empty() {
                "驱动芯片".to_owned()
            } else {
                notes.join(" / ")
            };
            FsaOtaVersionOption {
                label: format!("v{ver} ({suffix})"),
                value: ver,
                channel: "driver".into(),
                companion_version: companion,
            }
        })
        .collect();
    v2_driver_versions.sort_by(|a, b| compare_dotted_versions(&b.value, &a.value));

    FsaCloudVersionCatalog {
        base_url: base_url.to_owned(),
        v3_versions,
        v2_comm_versions,
        v2_driver_versions,
    }
}

pub fn fetch_cloud_version_catalog_from(base_url: &str) -> Result<FsaCloudVersionCatalog, String> {
    let base = base_url.trim().trim_end_matches('/');
    let mut errors = Vec::new();

    let assistant_json =
        match http_get_bytes(&format!("{base}/tool/FSA_Assistant/root_data.json"), 12).and_then(
            |bytes| {
                serde_json::from_slice::<Value>(&bytes)
                    .map_err(|e| format!("解析 root_data.json 失败: {e}"))
            },
        ) {
            Ok(root) => {
                if let Some(ts) = root
                    .get("FSA_Assistant_version")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let url = format!("{base}/tool/FSA_Assistant/FSA_Assistant_version_{ts}.json");
                    match http_get_bytes(&url, 12).and_then(|b| {
                        serde_json::from_slice::<Value>(&b)
                            .map_err(|e| format!("解析 FSA_Assistant_version_{ts}.json 失败: {e}"))
                    }) {
                        Ok(doc) => Some(doc),
                        Err(e) => {
                            errors.push(e);
                            None
                        }
                    }
                } else {
                    None
                }
            }
            Err(e) => {
                errors.push(e);
                None
            }
        };

    let tool2_json = match http_get_bytes(
        &format!("{base}/tool/FSA_TOOL2/FSA_TOOL2_version.json"),
        12,
    )
    .and_then(|b| {
        serde_json::from_slice::<Value>(&b)
            .map_err(|e| format!("解析 FSA_TOOL2_version.json 失败: {e}"))
    }) {
        Ok(doc) => Some(doc),
        Err(e) => {
            errors.push(e);
            None
        }
    };

    let ota_config_json =
        match http_get_bytes(&format!("{base}/ota_config.json"), 12).and_then(|b| {
            serde_json::from_slice::<Value>(&b)
                .map_err(|e| format!("解析 ota_config.json 失败: {e}"))
        }) {
            Ok(doc) => Some(doc),
            Err(e) => {
                errors.push(e);
                None
            }
        };

    if assistant_json.is_none() && tool2_json.is_none() && ota_config_json.is_none() {
        return Err(format!(
            "无法从 OTA 服务器 ({base}) 拉取版本列表: {}",
            errors.join("; ")
        ));
    }

    let catalog = parse_cloud_version_catalog(
        base,
        assistant_json.as_ref(),
        tool2_json.as_ref(),
        ota_config_json.as_ref(),
    );
    if catalog.v3_versions.is_empty()
        && catalog.v2_comm_versions.is_empty()
        && catalog.v2_driver_versions.is_empty()
    {
        return Err(format!("OTA 服务器 ({base}) 返回的版本列表为空"));
    }
    Ok(catalog)
}

pub fn fetch_cloud_version_catalog() -> Result<FsaCloudVersionCatalog, String> {
    fetch_cloud_version_catalog_from(&ota_base_url())
}

pub fn validate_v2_upgrade_order(
    target: FsaV2OtaTarget,
    curr_comm: &str,
    curr_drv: &str,
    goal_version_or_channel: &str,
) -> Result<(), String> {
    let goal = clean_version_token(goal_version_or_channel);
    if matches!(
        goal.to_ascii_lowercase().as_str(),
        "" | "factory" | "devel" | "test" | "cloud"
    ) {
        return Ok(());
    }
    if curr_comm.trim().is_empty() || curr_drv.trim().is_empty() {
        return Ok(());
    }
    match target {
        FsaV2OtaTarget::Driver => {
            if compare_dotted_versions(curr_comm, "0.3.0.0") == Ordering::Less
                && compare_dotted_versions(curr_drv, "0.2.0.0") == Ordering::Less
                && compare_dotted_versions(&goal, "0.2.0.0") != Ordering::Less
            {
                return Err(format!(
                    "跨代升级顺序保护: 当前通信芯片版本 ({curr_comm}) < 0.3.0.0 且驱动芯片版本 ({curr_drv}) < 0.2.0.0, 升级驱动芯片至 v{goal} 前必须先升级通信芯片 (ESP32) 至 0.3.0.0 及以上版本"
                ));
            }
        }
        FsaV2OtaTarget::Comm => {
            if compare_dotted_versions(curr_comm, "0.3.0.0") != Ordering::Less
                && compare_dotted_versions(curr_drv, "0.2.0.0") != Ordering::Less
                && compare_dotted_versions(&goal, "0.3.0.0") == Ordering::Less
            {
                return Err(format!(
                    "跨代降级顺序保护: 当前通信芯片版本 ({curr_comm}) >= 0.3.0.0 且驱动芯片版本 ({curr_drv}) >= 0.2.0.0, 降级通信芯片至 v{goal} 前必须先降级驱动芯片 (STM32) 至 0.2.0.0 以下版本"
                ));
            }
        }
    }
    Ok(())
}

fn v2_ota_req_target_and_prop(
    target: FsaV2OtaTarget,
    version_or_channel: &str,
) -> (String, String) {
    let trimmed = version_or_channel.trim();
    let lower = trimmed.to_ascii_lowercase();
    match (target, lower.as_str()) {
        (FsaV2OtaTarget::Comm, "factory") => ("/ota".into(), String::new()),
        (FsaV2OtaTarget::Comm, "devel") => ("/ota_devel".into(), String::new()),
        (FsaV2OtaTarget::Comm, "test") => ("/ota_test".into(), String::new()),
        (FsaV2OtaTarget::Comm, "cloud") => ("/ota_cloud".into(), String::new()),
        (FsaV2OtaTarget::Comm, _) => ("/ota_custom".into(), clean_version_token(trimmed)),
        (FsaV2OtaTarget::Driver, "factory") => ("/ota_driver".into(), String::new()),
        (FsaV2OtaTarget::Driver, "devel") => ("/ota_driver_devel".into(), String::new()),
        (FsaV2OtaTarget::Driver, "test") => ("/ota_driver_test".into(), String::new()),
        (FsaV2OtaTarget::Driver, "cloud") => ("/ota_driver_cloud".into(), String::new()),
        (FsaV2OtaTarget::Driver, _) => ("/ota_driver_custom".into(), clean_version_token(trimmed)),
    }
}

fn send_udp_json_once(
    sock: &UdpSocket,
    addr: SocketAddrV4,
    payload: &Value,
    timeout: Duration,
) -> Result<Value, String> {
    let _ = sock.set_read_timeout(Some(timeout.max(Duration::from_millis(50))));
    let bytes = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
    sock.send_to(&bytes, SocketAddr::V4(addr))
        .map_err(|e| format!("UDP 发送至 {addr} 失败: {e}"))?;
    let mut buf = [0u8; 2048];
    let deadline = Instant::now() + timeout.max(Duration::from_millis(50));
    while Instant::now() < deadline {
        match sock.recv_from(&mut buf) {
            Ok((n, _)) if n > 0 => {
                let slice = trim_c_json_bytes(&buf[..n]);
                if let Ok(val) = serde_json::from_slice::<Value>(slice) {
                    return Ok(val);
                }
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            Err(e) => return Err(format!("UDP 接收失败: {e}")),
        }
    }
    Err(format!("等待 {addr} JSON 响应超时"))
}

pub fn execute_fsa_v2_ota(
    host: &str,
    target: FsaV2OtaTarget,
    version_or_channel: &str,
    timeout: Duration,
    on_progress: &mut dyn FnMut(&str, usize, usize, &str),
) -> Result<FsaDiscoveredDevice, String> {
    let endpoint = FsaEndpoint::parse(host)?;
    let requested = version_or_channel.trim();
    if requested.is_empty() {
        return Err(format!(
            "请先选择要升级的 FSA v2 {} 版本",
            target.chip_label()
        ));
    }

    on_progress(
        "prepare",
        0,
        100,
        &format!(
            "正在连接 {} 查询双芯片当前版本...",
            endpoint.canonical_host()
        ),
    );
    let initial = probe_fsa_device(endpoint, Duration::from_millis(800))?;
    validate_v2_upgrade_order(
        target,
        &initial.firmware_version,
        &initial.driver_version,
        requested,
    )?;

    let bind_ip = if endpoint.ip.is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
        .map_err(|e| format!("绑定 FSA v2 OTA UDP 套接字失败: {e}"))?;

    on_progress(
        "prepare",
        10,
        100,
        &format!(
            "正在安全失能执行器并暂停实时订阅 (当前通信 {}, 驱动 {})...",
            initial.firmware_version, initial.driver_version
        ),
    );
    let _ = sock.send_to(&[0x02u8], SocketAddr::V4(endpoint.fast_addr()));
    if endpoint.ports.fast != FSA_FAST_PORT && endpoint.ip.is_loopback() {
        let _ = sock.send_to(&[0x02u8], SocketAddr::V4(endpoint.fast_addr()));
    }
    let _ = send_udp_json_once(
        &sock,
        endpoint.ctrl_addr(),
        &json!({
            "property": "CTRL_SET_SERVO_OFF",
            "method": "SET",
            "reqTarget": "/control_word",
            "reply_enable": true,
            "control_word": 0x06
        }),
        Duration::from_millis(250),
    );
    let _ = send_udp_json_once(
        &sock,
        endpoint.comm_addr(),
        &json!({
            "property": "COMM_SET_SUBSCRIBE",
            "method": "SET",
            "reqTarget": "/subscribe",
            "reply_enable": true,
            "port": endpoint.ports.subs,
            "enable": 0,
            "position": 0,
            "velocity": 0,
            "current": 0,
            "torque": 0,
            "error": 0,
            "error_ext2": 0,
            "error_ext3": 0,
            "error_ext4": 0,
            "error_ext5": 0,
            "error_ext6": 0,
            "error_ext7": 0,
            "error_ext8": 0
        }),
        Duration::from_millis(250),
    );

    let (req_target, prop) = v2_ota_req_target_and_prop(target, requested);
    let expected_ver = (!prop.is_empty()).then(|| prop.clone());
    on_progress(
        "program",
        20,
        100,
        &format!(
            "已向 {} 下发 {} OTA 指令 ({req_target} -> {})...",
            endpoint.canonical_host(),
            target.chip_label(),
            if prop.is_empty() { requested } else { &prop }
        ),
    );
    let trigger_payload = json!({
        "method": "SET",
        "reqTarget": req_target,
        "property": prop
    });
    let _ = send_udp_json_once(
        &sock,
        endpoint.comm_addr(),
        &trigger_payload,
        Duration::from_millis(800),
    );

    let started = Instant::now();
    let total_wait = timeout.max(Duration::from_secs(5));
    let mut saw_updating = false;
    let mut saw_offline = false;
    let mut pct = 25usize;

    while started.elapsed() < total_wait {
        thread::sleep(Duration::from_millis(120));
        let query = send_udp_json_once(
            &sock,
            endpoint.comm_addr(),
            &json!({
                "property": "COMM_GET_ROOT",
                "method": "GET",
                "reqTarget": "/"
            }),
            Duration::from_millis(350),
        );
        match query {
            Ok(val) => {
                let Some(dev) = parse_root_json_to_device(endpoint, &val) else {
                    continue;
                };
                let status = match target {
                    FsaV2OtaTarget::Comm => dev.ota_status.as_str(),
                    FsaV2OtaTarget::Driver => dev.ota_driver_status.as_str(),
                };
                if status.contains("FAILED") {
                    return Err(format!(
                        "FSA v2 {} OTA 升级失败: 设备返回状态 {status}",
                        target.chip_label()
                    ));
                }
                if status.contains("UPDATING") || status.contains("DOWNLOAD_OK") {
                    saw_updating = true;
                    pct = (pct + 5).min(88);
                    on_progress(
                        "program",
                        pct,
                        100,
                        &format!("{} 正在下载并刷写固件 ({status})...", target.chip_label()),
                    );
                    continue;
                }
                let active_ver = match target {
                    FsaV2OtaTarget::Comm => dev.firmware_version.as_str(),
                    FsaV2OtaTarget::Driver => dev.driver_version.as_str(),
                };
                let version_matched = match expected_ver.as_deref() {
                    Some(exp) => {
                        active_ver == exp
                            && (saw_updating
                                || saw_offline
                                || status.contains("UPDATE_OK")
                                || match target {
                                    FsaV2OtaTarget::Comm => initial.firmware_version != exp,
                                    FsaV2OtaTarget::Driver => initial.driver_version != exp,
                                })
                    }
                    None => saw_updating || saw_offline || status.contains("UPDATE_OK"),
                };
                if version_matched {
                    on_progress(
                        "verify",
                        100,
                        100,
                        &format!(
                            "FSA v2 {} 升级完成: 当前通信 {}, 驱动 {}",
                            target.chip_label(),
                            dev.firmware_version,
                            dev.driver_version
                        ),
                    );
                    return Ok(dev);
                }
            }
            Err(_) => {
                saw_offline = true;
                pct = pct.max(85).min(95);
                on_progress(
                    "verify",
                    pct,
                    100,
                    &format!("{} 正在重启并校验新固件...", target.chip_label()),
                );
            }
        }
    }

    Err(format!(
        "等待 FSA v2 {} OTA 升级完成超时 ({} s)",
        target.chip_label(),
        total_wait.as_secs()
    ))
}

pub fn execute_fsa_v3_ota(
    host: &str,
    version: Option<&str>,
    local_file: Option<&Path>,
    timeout: Duration,
    on_progress: &mut dyn FnMut(&str, usize, usize, &str),
) -> Result<FsaDiscoveredDevice, String> {
    let endpoint = FsaEndpoint::parse(host)?;
    let explicit_file = local_file.filter(|p| !p.as_os_str().is_empty());
    let clean_ver = version.map(clean_version_token).filter(|s| !s.is_empty());

    let (fw_bytes, expected_version, source_desc) = if let Some(path) = explicit_file {
        on_progress(
            "prepare",
            0,
            100,
            &format!("正在读取本地 FSA v3 OTA 固件 {}...", path.display()),
        );
        let bytes = std::fs::read(path)
            .map_err(|e| format!("无法读取本地 FSA v3 固件文件 {}: {e}", path.display()))?;
        (bytes, None, path.display().to_string())
    } else if let Some(ver) = clean_ver {
        let base = ota_base_url();
        let url = format!("{base}/v3/fsav3_ota_v{ver}.bin");
        on_progress(
            "prepare",
            5,
            100,
            &format!("正在从云端服务器下载 FSA v3 固件 v{ver}..."),
        );
        let bytes = http_get_bytes(&url, 90)?;
        (bytes, Some(ver.clone()), format!("v{ver}"))
    } else {
        return Err("请先选择云端 FSA v3 固件版本或指定本地 .bin 固件文件".into());
    };

    let crc = verify_fsa_v3_ota_image(&fw_bytes)?;
    let total_bytes = fw_bytes.len();
    on_progress(
        "prepare",
        15,
        100,
        &format!(
            "固件 CRC32 校验通过 (0x{crc:08X}, {} KB), 正在连接执行器 {}...",
            total_bytes / 1024,
            endpoint.canonical_host()
        ),
    );

    let initial = probe_fsa_device(endpoint, Duration::from_millis(800))?;
    super::fsa_v3::send_v3_safe_pre_ota(endpoint)?;

    let local_ip = discover_outbound_ipv4(endpoint.ip, endpoint.ports.comm)?;
    let payload_arc = Arc::new(fw_bytes);
    let server = EphemeralOtaHttpServer::start(
        local_ip,
        "/fsav3_ota.bin",
        payload_arc,
        Arc::new(|_sent, _total| {}),
    )?;
    let ota_url = server.url();

    let bind_ip = if endpoint.ip.is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        Ipv4Addr::UNSPECIFIED
    };
    let comm_sock = UdpSocket::bind(SocketAddrV4::new(bind_ip, 0))
        .map_err(|e| format!("绑定 FSA v3 OTA UDP 套接字失败: {e}"))?;

    let custom_req = json!({
        "method": "SET",
        "reqTarget": "/custom",
        "cnt": "    0",
        "ota_mcu_fw": ota_url
    });
    let accepted_custom = send_udp_json_once(
        &comm_sock,
        endpoint.comm_addr(),
        &custom_req,
        Duration::from_millis(600),
    )
    .ok()
    .and_then(|v| v.get("ota_mcu_fw").and_then(Value::as_bool))
    .unwrap_or(false);

    if !accepted_custom {
        let legacy_req = json!({
            "method": "SET",
            "reqTarget": "/ota_custom",
            "property": ota_url
        });
        let _ = send_udp_json_once(
            &comm_sock,
            endpoint.comm_addr(),
            &legacy_req,
            Duration::from_millis(600),
        );
    }

    on_progress(
        "program",
        0,
        total_bytes,
        &format!("等待执行器通过局域网拉取固件 ({source_desc})..."),
    );

    let dl_deadline = Instant::now()
        + timeout
            .min(Duration::from_secs(90))
            .max(Duration::from_secs(4));
    let mut last_reported = 0usize;
    while Instant::now() < dl_deadline {
        let sent = server.bytes_sent();
        if sent != last_reported {
            last_reported = sent;
            on_progress(
                "program",
                sent,
                total_bytes,
                &format!(
                    "正在向 FSA v3 执行器传输固件 ({} / {} B)...",
                    sent, total_bytes
                ),
            );
        }
        if server.is_download_completed() {
            break;
        }
        thread::sleep(Duration::from_millis(30));
    }

    if !server.is_download_completed() {
        return Err(format!(
            "FSA v3 执行器未在限定时间内完成固件拉取 (已传输 {} / {} B)",
            server.bytes_sent(),
            total_bytes
        ));
    }

    on_progress(
        "verify",
        total_bytes,
        total_bytes,
        "固件传输完成, 等待执行器 CRC32 校验与 Bootloader 复位刷写...",
    );
    thread::sleep(Duration::from_millis(250));
    drop(server);

    let verify_deadline = Instant::now() + timeout.max(Duration::from_secs(5));
    let mut saw_offline = false;
    let mut polls_after_dl = 0u32;
    while Instant::now() < verify_deadline {
        thread::sleep(Duration::from_millis(150));
        polls_after_dl += 1;
        match probe_fsa_device(endpoint, Duration::from_millis(300)) {
            Ok(dev) => {
                if let Some(exp) = expected_version.as_deref() {
                    if dev.firmware_version == exp
                        && (saw_offline || initial.firmware_version != exp || polls_after_dl >= 2)
                    {
                        on_progress(
                            "verify",
                            total_bytes,
                            total_bytes,
                            &format!("FSA v3 MCU 固件升级完成: v{}", dev.firmware_version),
                        );
                        return Ok(dev);
                    }
                } else if saw_offline || polls_after_dl >= 3 {
                    on_progress(
                        "verify",
                        total_bytes,
                        total_bytes,
                        &format!(
                            "FSA v3 本地固件升级完成: 当前版本 v{}",
                            dev.firmware_version
                        ),
                    );
                    return Ok(dev);
                }
            }
            Err(_) => {
                saw_offline = true;
            }
        }
    }

    Err("等待 FSA v3 执行器复位刷写并重新上线超时".into())
}
