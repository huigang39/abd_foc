use super::*;
use crate::jlink::flash::{
    FlashOptions, FlashProgressEvent, FlashProgressStage, Segment, erase_with_event,
    flash_checked_with_event, read_image,
};
use std::ops::Range;

pub(super) type Progress<'a> = &'a (dyn Fn(&FlashProgressEvent) + Send + Sync);

struct Firmware {
    digest: String,
    build: [u8; 32],
    entry: u32,
    identity: u32,
    address: u32,
    boot_vector: Option<u32>,
    protected: Vec<Range<u32>>,
    journals: Vec<Range<u32>>,
    calibration: Range<u32>,
    logs: Range<u32>,
}

fn region(value: &Value) -> Result<Range<u32>, String> {
    let start = number(&value["address"])?;
    let size = number(&value["maxBytes"])?;
    let end = start
        .checked_add(size)
        .filter(|end| *end > start)
        .ok_or("存储分区范围无效")?;
    Ok(start..end)
}

fn number(value: &Value) -> Result<u32, String> {
    value
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| "构建清单地址或容量无效".into())
}

impl Firmware {
    fn load(profile: &DeviceProfile, file: &Path) -> Result<Self, String> {
        let path = file.with_file_name("manifest.json");
        let manifest: Value = serde_json::from_slice(
            &fs::read(&path).map_err(|_| "缺少固件构建清单, 请重新编译当前工程")?,
        )
        .map_err(|_| "固件构建清单无效, 请重新编译当前工程")?;
        let firmware = Self::from_manifest(profile, file, &manifest)?;
        if let Some(vector) = firmware.boot_vector {
            let image = read_image(file, Some(firmware.address))?;
            firmware.check_vectors(vector, &image.segments)?;
        }
        Ok(firmware)
    }

    fn from_manifest(
        profile: &DeviceProfile,
        file: &Path,
        manifest: &Value,
    ) -> Result<Self, String> {
        let fingerprint = profile
            .project_fingerprint
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or("缺少工程配置标识, 请重新编译当前工程")?;
        if manifest["status"] != "built"
            || manifest["firmwareReady"] != true
            || manifest["profile"] != profile.name
            || manifest["projectFingerprint"] != fingerprint
        {
            return Err("固件与当前工程配置不一致, 请重新编译后再烧录".into());
        }
        let artifact = manifest["artifacts"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| {
                matches!(a["kind"].as_str(), Some("hex" | "bin" | "slave-image"))
                    && a["path"]
                        .as_str()
                        .is_some_and(|p| Path::new(p).file_name() == file.file_name())
            })
            .ok_or("所选固件不在当前工程的构建清单中")?;
        if artifact["format"] == "ota-package" {
            return Err("当前文件是 OTA 升级包, J-Link 烧录请选择合并固件 slave.hex".into());
        }
        let digest = artifact["sha256"]
            .as_str()
            .filter(|s| s.len() == 64)
            .ok_or("构建清单缺少固件摘要")?;
        let id = &manifest["identity"];
        let hex = id["buildId"]
            .as_str()
            .filter(|s| s.len() == 64 && s.is_ascii())
            .ok_or("固件标识无效")?;
        let mut build = [0u8; 32];
        for (i, byte) in build.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).map_err(|_| "固件标识无效")?;
        }
        let identity = number(&id["mailboxAddress"])?;
        let address = number(&id["imageAddress"])?;
        let connection = &profile.connection;
        if Some(identity)
            != connection
                .identity_address
                .as_deref()
                .map(|v| parse_hex_or_u32(v, "identityAddress"))
                .transpose()?
            || Some(address)
                != connection
                    .flash_address
                    .as_deref()
                    .map(|v| parse_hex_or_u32(v, "flashAddress"))
                    .transpose()?
            || profile.mailbox_base_address()
                != Some(number(&manifest["operationJlink"]["address"])?)
            || sdo::address(profile).is_none()
            || connection
                .mailbox
                .as_ref()
                .is_none_or(|m| m.protocol != "seqlock-v1")
            || (matches!(artifact["kind"].as_str(), Some("bin" | "slave-image"))
                && artifact.get("loadAddress").is_some()
                && number(&artifact["loadAddress"])? != address)
        {
            return Err("固件地址或邮箱与当前工程不匹配, 请重新编译".into());
        }
        let layout = &manifest["flashLayout"];
        let boot_vector = connection
            .boot_vector_address
            .as_deref()
            .map(|v| parse_hex_or_u32(v, "bootVectorAddress"))
            .transpose()?;
        if id["bootVectorAddress"] != json!(boot_vector)
            || layout["cm7"]["bootVectorAddress"] != json!(boot_vector)
        {
            return Err("外部引导向量表与工程不一致, 未开始烧录. 请全量编译后重试".into());
        }
        let mut protected = profile.protected_ranges()?;
        let parameters = region(&layout["backup"]["parameters"])?;
        let calibration = region(&layout["backup"]["motion-calibration"])?;
        let logs = region(&layout["backup"]["fault-records"])?;
        protected.push(parameters);
        protected.push(calibration.clone());
        protected.push(logs.clone());
        for part in layout["preserved"].as_array().into_iter().flatten() {
            protected.push(region(part)?);
        }
        let mut journals = Vec::new();
        if let Some(boot) = layout.get("bootloader").and_then(Value::as_object) {
            for key in ["journalA", "journalB"] {
                if let Some(entry) = boot.get(key) {
                    journals.push(region(entry)?);
                }
            }
        }
        protected.sort_by_key(|r| (r.start, r.end));
        protected.dedup();
        Ok(Self {
            digest: digest.into(),
            build,
            entry: number(&id["resetHandler"])?,
            identity,
            address,
            boot_vector,
            protected,
            journals,
            calibration,
            logs,
        })
    }

    fn erase_regions(&self, clear_calibration: bool, clear_logs: bool) -> Vec<Range<u32>> {
        let mut ranges = self.journals.clone();
        if clear_calibration {
            ranges.push(self.calibration.clone());
        }
        if clear_logs {
            ranges.push(self.logs.clone());
        }
        ranges
    }

    fn check_vectors(&self, vector: u32, segments: &[Segment]) -> Result<(), String> {
        let header = |address: u32| {
            segments.iter().find_map(|segment| {
                let index = address.checked_sub(segment.address)? as usize;
                segment.bytes.get(index..index.checked_add(8)?)
            })
        };
        if let Some(primary) = header(self.address)
            && header(vector) == Some(primary)
            && sdo::word(primary, 1) == self.entry
            && self.entry & 1 == 1
        {
            let stack = sdo::word(primary, 0);
            if stack.is_multiple_of(8) && (0x2000_0001..=0x2001_FFC0).contains(&stack) {
                return Ok(());
            }
        }
        Err(format!(
            "0x{vector:08X} 启动向量缺失或与主向量不符, 未开始烧录. 请全量编译"
        ))
    }

    fn check_identity(&self, data: &[u8; 64]) -> Result<u32, String> {
        use sdo::word;
        let boot = word(data, 12);
        if word(data, 0) != 0x4241_5641
            || word(data, 1) != 1
            || word(data, 2) != 64
            || boot == 0
            || word(data, 13) != !boot
        {
            return Err("尚未读到有效的固件启动标识".into());
        }
        let actual = word(data, 14);
        if actual != self.entry {
            return Err(format!(
                "读回复位入口 0x{actual:08X}, 本次应为 0x{:08X}. 请检查引导向量表 0x{:08X}",
                self.entry,
                self.boot_vector.unwrap_or(self.address)
            ));
        }
        if data[16..48] != self.build {
            return Err("复位入口匹配, 但启动标识与本次构建版本不一致".into());
        }
        Ok(boot)
    }

    fn diagnose_missing_boot_identity(
        &self,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
    ) -> Option<String> {
        let loader = self.protected.iter().find(|r| r.end <= self.address)?;
        let mut head = [0u8; 8];
        read(loader.start, &mut head).ok()?;
        if head.iter().all(|&b| b == 0xFF) {
            return Some(format!(
                "尚未读到有效的固件启动标识: 引导区 0x{:08X} 为空白 (全 0xFF), 设备未烧录外部 Bootloader; 请先烧录 Bootloader, 或在\"构建 → 启动引导\"中切换为\"禁用\"后重新编译烧录",
                loader.start
            ));
        }
        None
    }

    fn verify_booted(
        &self,
        profile: &DeviceProfile,
        speed_khz: u32,
        device: &str,
        iface: DebugInterface,
        serial: u32,
        progress: Progress<'_>,
    ) -> Result<(Jlink, u32), String> {
        progress(&FlashProgressEvent::new(
            FlashProgressStage::Parameters,
            Some((0, 4)),
            "等待新固件启动并核对标识",
        ));
        let (probe, _) = tuning::open_device_with_attach_tuned(
            Some(serial),
            speed_khz,
            device,
            iface,
            profile.connection.live_attach.clone(),
        )?;
        let read = |addr, out: &mut [u8]| probe.read(addr, out);
        let base = sdo::address(profile).ok_or("缺少参数邮箱")?;
        let start = Instant::now();
        let boot = loop {
            let mut id = [0; 64];
            let result = read(self.identity, &mut id)
                .and_then(|_| self.check_identity(&id))
                .and_then(|boot| {
                    let header = sdo::read_header(base, read)?;
                    if sdo::word(&header, 2) != boot {
                        return Err("参数服务尚未就绪".into());
                    }
                    Ok(boot)
                });
            match result {
                Ok(value) => break value,
                Err(e) if start.elapsed() >= Duration::from_secs(6) => {
                    if e == "尚未读到有效的固件启动标识"
                        && let Some(detail) = self.diagnose_missing_boot_identity(read)
                    {
                        return Err(detail);
                    }
                    return Err(e);
                }
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        };
        Ok((probe, boot))
    }

    fn provision_profile(
        &self,
        profile: &DeviceProfile,
        speed_khz: u32,
        device: &str,
        iface: DebugInterface,
        serial: u32,
        overwrite_parameters: bool,
        progress: Progress<'_>,
    ) -> Result<(), String> {
        let (probe, boot) =
            self.verify_booted(profile, speed_khz, device, iface, serial, progress)?;
        if !overwrite_parameters {
            progress(&FlashProgressEvent::new(
                FlashProgressStage::Parameters,
                Some((4, 4)),
                "已跳过参数区覆盖, 保留设备原有参数",
            ));
            return Ok(());
        }
        let mut temp_state = RtlinkDaemonState::initialize_with_prefs(None, None, None);
        temp_state.profile = profile.clone();
        temp_state.install_flash_parameters(
            boot,
            |addr, out| probe.read(addr, out),
            |a, b| probe.write(a, b),
            progress,
        )
    }
}

fn image_path(state: &RtlinkDaemonState, params: &Value) -> PathBuf {
    let explicit = params["path"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            (!state.firmware_file.trim().is_empty()).then(|| PathBuf::from(&state.firmware_file))
        })
        .or_else(|| {
            let img = state
                .profile
                .firmware_image
                .as_deref()
                .filter(|s| !s.trim().is_empty())?;
            let resolved = state
                .profile
                .base_dir
                .as_ref()
                .map(|b| b.join(img))
                .unwrap_or_else(|| PathBuf::from(img));
            resolved.is_file().then_some(resolved)
        })
        .unwrap_or_else(|| PathBuf::from(&state.elf_path));
    if explicit
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("elf"))
    {
        for name in [
            rt_shared::project::SLAVE_HEX_FILE,
            rt_shared::project::SLAVE_BIN_FILE,
            "firmware.hex",
            "rv32.bin",
            "firmware.bin",
        ] {
            let candidate = explicit.with_file_name(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    explicit
}

struct FlashingGuard<'a>(&'a StateMutex);

impl Drop for FlashingGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.0.lock() {
            guard.flashing_in_progress = false;
        }
    }
}

struct PreparedFlash {
    profile: DeviceProfile,
    file: PathBuf,
    jlink_probe: String,
    jlink_probe_user_set: bool,
    jlink_speed_khz: u32,
    jlink_device: String,
    debug_iface: DebugInterface,
    overwrite_parameters: bool,
    clear_calibration: bool,
    clear_logs: bool,
}

fn prepare_jlink_flash(
    state: &mut RtlinkDaemonState,
    params: &Value,
) -> Result<PreparedFlash, String> {
    if state.flashing_in_progress {
        return Err("正在执行固件烧录或 Flash 擦除, 请稍候".into());
    }
    if state.connected {
        return Err("请先断开设备在线连接, 再执行固件烧录".into());
    }
    if state.ensemble.is_connected() {
        state.band.stop();
        state.ensemble.disconnect();
    }
    if let Some(fingerprint) = params.get("projectFingerprint")
        && fingerprint.as_str() != state.profile.project_fingerprint.as_deref()
    {
        return Err("当前工程配置已修改, 请重新编译后再烧录".into());
    }
    let file = image_path(state, params);
    let overwrite_parameters = params["overwriteParameters"]
        .as_bool()
        .unwrap_or(state.flash_overwrite_parameters);
    let clear_calibration = params["clearCalibration"]
        .as_bool()
        .unwrap_or(state.flash_clear_calibration);
    let clear_logs = params["clearLogs"]
        .as_bool()
        .unwrap_or(state.flash_clear_logs);
    Ok(PreparedFlash {
        profile: state.profile.clone(),
        file,
        jlink_probe: state.jlink_probe.clone(),
        jlink_probe_user_set: state.jlink_probe_user_set,
        jlink_speed_khz: state.jlink_speed_khz,
        jlink_device: state.jlink_device.clone(),
        debug_iface: state.current_debug_interface(),
        overwrite_parameters,
        clear_calibration,
        clear_logs,
    })
}

fn is_non_jlink_probe_id(probe_id: &str) -> Option<&'static str> {
    if probe_id.starts_with("stlink:") {
        Some("ST-Link")
    } else if probe_id.starts_with("cmsis_dap:") {
        Some("CMSIS-DAP")
    } else {
        None
    }
}

fn is_dap_attach_only_error(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    (lower.contains("failed to initialize dap")
        || lower.contains("failed to initialized dap")
        || lower.contains("could not connect to the target device")
        || lower.contains("can not attach to cpu")
        || lower.contains("connect under reset failed")
        || lower.contains("无法连接目标芯片"))
        && !lower.contains("j-link>loadfile")
}

fn resolve_jlink_candidates(
    probe_setting: &str,
    probe_user_set: bool,
    connected_serial: Option<u32>,
    speed_khz: u32,
    device: &str,
    iface: DebugInterface,
    live_attach: Option<crate::jlink::LiveAttach>,
    allow_auto_probe_attach: bool,
) -> Result<(Vec<u32>, Vec<DebuggerProbeInfo>), String> {
    if let Some(kind_lbl) = is_non_jlink_probe_id(probe_setting) {
        return Err(format!(
            "当前选择的调试器为 {kind_lbl}, 固件在线烧录需使用 J-Link 调试器 (或已刷写 J-Link OB 固件的 ST-Link), 请在\"连接设置 -> 调试器\"中切换至 J-Link"
        ));
    }
    let detected = list_debugger_probes();
    let jlink_serials: Vec<u32> = detected.iter().filter_map(|p| p.serial).collect();
    if probe_setting == "auto" {
        if let Some(cs) = connected_serial {
            return Ok((vec![cs], detected));
        }
        if jlink_serials.is_empty() {
            return Err("请连接 J-Link 调试器并确认目标板供电后再执行操作".into());
        }
    }
    let parsed_selected = if probe_setting == "auto" || probe_setting.trim().is_empty() {
        None
    } else {
        Some(
            probe_setting
                .trim()
                .parse::<u32>()
                .map_err(|_| "J-Link 调试器序列号无效".to_owned())?,
        )
    };
    if jlink_serials.is_empty() {
        if let Some(s) = parsed_selected {
            return Ok((vec![s], detected));
        }
        return Err("请连接 J-Link 调试器并确认目标板供电后再执行操作".into());
    }
    if probe_user_set
        && probe_setting != "auto"
        && let Some(sel) = parsed_selected
    {
        return Ok((vec![sel], detected));
    }
    if jlink_serials.len() == 1 {
        return Ok((vec![jlink_serials[0]], detected));
    }
    if !allow_auto_probe_attach {
        return Err("检测到多台 J-Link, 请在\"连接设置 -> 调试器\"中明确选择调试器".into());
    }
    let mut attached = Vec::new();
    if !device.trim().is_empty() {
        for &sn in &jlink_serials {
            if let Ok((jl, _)) = tuning::open_device_with_attach_tuned(
                Some(sn),
                speed_khz,
                device,
                iface,
                live_attach.clone(),
            ) {
                drop(jl);
                attached.push(sn);
            }
        }
    }
    if attached.len() == 1 {
        return Ok((attached, detected));
    }
    if attached.len() > 1 {
        let names: Vec<String> = attached
            .iter()
            .map(|sn| {
                detected
                    .iter()
                    .find(|p| p.serial == Some(*sn))
                    .map(DebuggerProbeInfo::display_label)
                    .unwrap_or_else(|| format!("J-Link · {sn}"))
            })
            .collect();
        return Err(format!(
            "检测到多台调试器均已连接目标芯片 ({}), 请在\"连接设置 -> 调试器\"中明确选择要操作的调试器",
            names.join(", ")
        ));
    }
    let mut ordered = Vec::with_capacity(jlink_serials.len());
    if let Some(sel) = parsed_selected
        && jlink_serials.contains(&sel)
    {
        ordered.push(sel);
    }
    for sn in jlink_serials {
        if !ordered.contains(&sn) {
            ordered.push(sn);
        }
    }
    Ok((ordered, detected))
}

fn execute_jlink_flash(
    prep: &PreparedFlash,
    params: &Value,
    progress: Progress<'_>,
) -> Result<(u32, FlashProgressEvent, String), String> {
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Prepare,
        None,
        "核对当前工程与构建清单",
    ));
    if !prep.file.is_file() {
        return Err("请先编译并选择当前工程的固件文件 (.hex / .bin)".into());
    }
    let firmware = Firmware::load(&prep.profile, &prep.file)?;
    if let Some(expected) = params.get("expectedImage")
        && (expected["digest"] != firmware.digest || expected["device"] != prep.jlink_device)
    {
        return Err("固件或目标芯片已变化, 请重新确认烧录".into());
    }
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Probe,
        None,
        "检测调试器与目标板连接",
    ));
    let has_expected_image = params.get("expectedImage").is_some();
    let (candidates, detected_probes) = resolve_jlink_candidates(
        &prep.jlink_probe,
        prep.jlink_probe_user_set || has_expected_image,
        None,
        prep.jlink_speed_khz,
        &prep.jlink_device,
        prep.debug_iface,
        prep.profile.connection.live_attach.clone(),
        !has_expected_image,
    )?;
    let primary_serial = *candidates
        .first()
        .ok_or("请连接 J-Link 调试器并确认目标板供电后再执行烧录")?;
    if let Some(expected) = params.get("expectedImage")
        && expected["probe"] != primary_serial
    {
        return Err("J-Link 调试器已变化, 请重新确认烧录".into());
    }
    let erase_regions = firmware.erase_regions(prep.clear_calibration, prep.clear_logs);
    let mut chosen_serial = primary_serial;
    let mut last_err: Option<String> = None;
    for (idx, &candidate_serial) in candidates.iter().enumerate() {
        chosen_serial = candidate_serial;
        let opts = FlashOptions {
            probe: Some(candidate_serial),
            speed_khz: prep.jlink_speed_khz,
            device: prep.jlink_device.clone(),
            transport: Some(prep.debug_iface),
            address: Some(firmware.address),
            protected_regions: firmware.protected.clone(),
            erase_regions: erase_regions.clone(),
        };
        let flash_res = flash_checked_with_event(&prep.file, opts, Some(&firmware.digest), &|ev| {
            if ev.stage != FlashProgressStage::Done {
                progress(ev);
            }
        });
        match flash_res {
            Ok(_) => {
                last_err = None;
                break;
            }
            Err(e) => {
                let can_try_next = idx + 1 < candidates.len() && is_dap_attach_only_error(&e);
                last_err = Some(e);
                if !can_try_next {
                    break;
                }
            }
        }
    }
    if let Some(mut err) = last_err {
        let other_jlinks: Vec<String> = detected_probes
            .iter()
            .filter(|p| p.serial.is_some() && p.serial != Some(chosen_serial))
            .map(DebuggerProbeInfo::display_label)
            .collect();
        if !other_jlinks.is_empty() && is_dap_attach_only_error(&err) {
            err.push_str(&format!(
                "\n提示: 本机同时检测到其他调试器 ({}), 请在\"连接设置 -> 调试器\"中确认是否选对了连接目标板的调试器",
                other_jlinks.join(", ")
            ));
        }
        return Err(err);
    }
    let serial = chosen_serial;
    firmware
        .provision_profile(
            &prep.profile,
            prep.jlink_speed_khz,
            &prep.jlink_device,
            prep.debug_iface,
            serial,
            prep.overwrite_parameters,
            progress,
        )
        .map_err(|e| {
            if prep.overwrite_parameters {
                format!("固件已烧录, 工程参数写入或校验未完成. {e}")
            } else {
                format!("固件已烧录, 新固件启动标识校验未完成 (未覆盖参数区). {e}")
            }
        })?;
    let probe_product = detected_probes
        .iter()
        .find(|p| p.serial == Some(serial))
        .map(|p| p.product.as_str())
        .unwrap_or("J-Link");
    let mut cleared = Vec::new();
    if prep.clear_calibration {
        cleared.push("校准区");
    }
    if prep.clear_logs {
        cleared.push("日志区");
    }
    let cleared_text = cleared.join(", ");
    let (done_detail, message) = match (prep.overwrite_parameters, cleared.is_empty()) {
        (true, true) => (
            "固件和工程参数均已校验".to_owned(),
            format!(
                "{} 固件及工程参数已写入并校验完成 ({probe_product} S/N {serial})",
                prep.profile.name
            ),
        ),
        (true, false) => (
            format!("固件和工程参数均已校验 (已清空{cleared_text})"),
            format!(
                "{} 固件及工程参数已写入并校验完成, 已清空{cleared_text} ({probe_product} S/N {serial})",
                prep.profile.name
            ),
        ),
        (false, true) => (
            "固件已校验 (已保留设备参数区)".to_owned(),
            format!(
                "{} 固件已写入并校验完成, 已保留设备原有参数区 ({probe_product} S/N {serial})",
                prep.profile.name
            ),
        ),
        (false, false) => (
            format!("固件已校验 (已保留设备参数区, 已清空{cleared_text})"),
            format!(
                "{} 固件已写入并校验完成, 已保留设备原有参数区, 已清空{cleared_text} ({probe_product} S/N {serial})",
                prep.profile.name
            ),
        ),
    };
    let done_event = FlashProgressEvent::new(FlashProgressStage::Done, Some((1, 1)), done_detail);
    Ok((serial, done_event, message))
}

struct PreparedFsaOta {
    protocol: crate::transport::ethernet::EthernetProtocol,
    host: String,
    v2_target: Option<crate::transport::ethernet::ota::FsaV2OtaTarget>,
    version: Option<String>,
    local_file: Option<PathBuf>,
}

fn prepare_fsa_ethernet_ota(
    state: &mut RtlinkDaemonState,
    params: &Value,
    progress: Progress<'_>,
) -> Result<PreparedFsaOta, String> {
    if state.flashing_in_progress {
        return Err("正在执行固件升级, 请稍候".into());
    }
    let proto_str = params["protocol"]
        .as_str()
        .unwrap_or(state.ethernet_protocol.as_str());
    let protocol = crate::transport::ethernet::EthernetProtocol::parse(proto_str);
    if !protocol.is_fsa() {
        return Err("当前以太网协议不是 FSA v2/v3, 无法执行 FSA OTA 升级".into());
    }
    let mut host = params["host"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(state.ethernet_host.as_str())
        .to_owned();
    if host.trim().is_empty() {
        let discovered = crate::transport::ethernet::discover_fsa_devices(
            None,
            Some(protocol),
            Duration::from_millis(450),
        );
        state.ethernet_devices = discovered
            .iter()
            .map(|d| {
                json!({
                    "value": d.endpoint,
                    "label": d.display_label(),
                    "note": d.version_summary(),
                    "protocol": d.protocol,
                    "firmwareVersion": d.firmware_version,
                    "driverVersion": d.driver_version
                })
            })
            .collect();
        match discovered.as_slice() {
            [only] => {
                host = only.endpoint.clone();
                state.ethernet_host = host.clone();
                state.fsa_current_version = only.version_summary();
            }
            [] => {
                return Err("未检测到在线以太网执行器, 请先点击\"扫描\"或填写目标地址".into());
            }
            _ => {
                return Err(
                    "检测到多台在线以太网执行器, 请先在\"在线设备\"中选择目标设备后再执行 OTA 升级"
                        .into(),
                );
            }
        }
    }

    let (v2_target, version, local_file) = match protocol {
        crate::transport::ethernet::EthernetProtocol::FsaV2 => {
            let target_raw = params["otaTarget"]
                .as_str()
                .ok_or("FSA v2 包含通信芯片与驱动芯片两个独立升级目标, 请选择要升级的芯片 (comm 或 driver)")?;
            let target = crate::transport::ethernet::ota::FsaV2OtaTarget::parse(target_raw)?;
            let ver = params["otaVersion"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| match target {
                    crate::transport::ethernet::ota::FsaV2OtaTarget::Comm => {
                        state.fsa_v2_comm_ota_version.trim().to_owned()
                    }
                    crate::transport::ethernet::ota::FsaV2OtaTarget::Driver => {
                        state.fsa_v2_driver_ota_version.trim().to_owned()
                    }
                });
            if ver.is_empty() {
                return Err(format!(
                    "请先拉取云端版本列表并选择要升级的 FSA v2 {} 版本",
                    target.chip_label()
                ));
            }
            (Some(target), Some(ver), None)
        }
        crate::transport::ethernet::EthernetProtocol::FsaV3 => {
            let file_opt = params["file"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(PathBuf::from)
                .or_else(|| {
                    let configured = state.fsa_ota_file.trim();
                    (!configured.is_empty()).then(|| PathBuf::from(configured))
                });
            if let Some(ref f) = file_opt
                && !f.is_file()
            {
                return Err(format!("本地 FSA v3 固件文件不存在: {}", f.display()));
            }
            let ver_opt = params["otaVersion"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    let configured = state.fsa_v3_ota_version.trim();
                    (!configured.is_empty()).then(|| configured.to_owned())
                });
            if file_opt.is_none() && ver_opt.is_none() {
                return Err("请先拉取并选择云端 FSA v3 固件版本, 或选择本地 .bin 固件文件".into());
            }
            (None, ver_opt, file_opt)
        }
        crate::transport::ethernet::EthernetProtocol::Ethercat => unreachable!(),
    };

    if state.connected && state.is_drive_enabled() {
        return Err("请先失能执行器后再执行 OTA 固件升级".into());
    }
    if state.connected {
        progress(&FlashProgressEvent::new(
            FlashProgressStage::Disconnect,
            None,
            "暂停当前在线连接以进入安全 OTA 模式",
        ));
        state.end_link();
        state.finish_records();
    }

    Ok(PreparedFsaOta {
        protocol,
        host,
        v2_target,
        version,
        local_file,
    })
}

fn execute_prepared_fsa_ota(
    prep: &PreparedFsaOta,
    progress: Progress<'_>,
) -> Result<(crate::transport::ethernet::FsaDiscoveredDevice, String), String> {
    let mut emit = |stage_name: &str, done: usize, total: usize, detail: &str| {
        let stage = match stage_name {
            "prepare" => FlashProgressStage::Prepare,
            "verify" => FlashProgressStage::Verify,
            _ => FlashProgressStage::Program,
        };
        let units = (total > 0).then_some((done as u64, total as u64));
        progress(&FlashProgressEvent::new(stage, units, detail));
    };

    match prep.protocol {
        crate::transport::ethernet::EthernetProtocol::FsaV2 => {
            let target = prep.v2_target.ok_or("缺少 FSA v2 OTA 芯片目标")?;
            let ver = prep
                .version
                .as_deref()
                .ok_or("缺少 FSA v2 OTA 目标版本号")?;
            let dev = crate::transport::ethernet::ota::execute_fsa_v2_ota(
                &prep.host,
                target,
                ver,
                Duration::from_secs(180),
                &mut emit,
            )?;
            let msg = format!(
                "FSA v2 {} OTA 升级完成 ({})",
                target.chip_label(),
                dev.version_summary()
            );
            Ok((dev, msg))
        }
        crate::transport::ethernet::EthernetProtocol::FsaV3 => {
            let dev = crate::transport::ethernet::ota::execute_fsa_v3_ota(
                &prep.host,
                prep.version.as_deref(),
                prep.local_file.as_deref(),
                Duration::from_secs(180),
                &mut emit,
            )?;
            let msg = format!("FSA v3 MCU 固件 OTA 升级完成 ({})", dev.version_summary());
            Ok((dev, msg))
        }
        crate::transport::ethernet::EthernetProtocol::Ethercat => {
            Err("不支持的 FSA OTA 协议".into())
        }
    }
}

pub(super) fn flash(
    state: &mut RtlinkDaemonState,
    params: &Value,
    progress: Progress<'_>,
) -> Result<Value, String> {
    if !state.device_capabilities().can_update_transfer {
        return Err("当前设备不支持固件升级".into());
    }
    if state.transport == "ethernet"
        && matches!(state.ethernet_protocol.as_str(), "fsa_v3" | "fsa_v2")
    {
        let prep = prepare_fsa_ethernet_ota(state, params, progress)?;
        let (dev, message) = match execute_prepared_fsa_ota(&prep, progress) {
            Ok(ok) => ok,
            Err(e) => {
                state.push_log("error", LogSource::Flash, &e);
                return Err(e);
            }
        };
        state.fsa_current_version = dev.version_summary();
        progress(&FlashProgressEvent::new(
            FlashProgressStage::Done,
            Some((1, 1)),
            &message,
        ));
        state.push_log("info", LogSource::Flash, &message);
        state.revision += 1;
        return Ok(json!({
            "ok": true,
            "message": message,
            "device": dev,
            "state": state.build_full_state()
        }));
    }
    if state.external_device.is_some() {
        let file = image_path(state, params);
        if !file.is_file() {
            return Err("请选择有效的升级镜像文件".into());
        }
        let Some(mut dev) = state.external_device.take() else {
            return Err("当前外部设备未连接".into());
        };
        let res = dev.transfer_update(&file, &|line| {
            progress(&FlashProgressEvent::new(
                FlashProgressStage::Program,
                None,
                line,
            ));
        });
        state.external_device = Some(dev);
        let message = res?;
        state.push_log("info", LogSource::Flash, &message);
        state.revision += 1;
        return Ok(json!({
            "ok": true,
            "message": message,
            "state": state.build_full_state()
        }));
    }
    let prep = prepare_jlink_flash(state, params)?;
    if prep.file.is_file() {
        state.firmware_file = prep.file.display().to_string();
    }
    let outcome = execute_jlink_flash(&prep, params, progress);
    state.reset_link_commands();
    state.last_mbox_feedback = None;
    state.mbox_storage_busy = false;
    state.sdo.reset();
    state.revision += 1;
    let (flashed_serial, done_event, message) = match outcome {
        Ok(ok) => ok,
        Err(e) => {
            state.push_log("error", LogSource::Flash, &e);
            return Err(e);
        }
    };
    state.jlink_probe = flashed_serial.to_string();
    if let Some((uid_addr, uid_bytes)) = state.fallback_uid_spec()
        && let Ok((probe_jl, _)) = tuning::open_device_with_attach_tuned(
            Some(flashed_serial),
            prep.jlink_speed_khz,
            &prep.jlink_device,
            prep.debug_iface,
            prep.profile.connection.live_attach.clone(),
        )
    {
        let mut buf = vec![0u8; uid_bytes];
        if probe_jl.read(uid_addr, &mut buf).is_ok()
            && let Some(uid) = identify::format_uid_bytes(&buf)
        {
            let db_path = state.records_db_path();
            let model = state.project_model_key();
            identify::save_binding(&db_path, &uid, &model, &uid, None, false, "debugger");
        }
    }
    progress(&done_event);
    state.push_log("info", LogSource::Flash, &message);
    Ok(json!({
        "ok": true,
        "overwriteParameters": prep.overwrite_parameters,
        "clearCalibration": prep.clear_calibration,
        "clearLogs": prep.clear_logs,
        "message": message,
        "state": state.build_full_state()
    }))
}

pub(super) fn flash_shared(
    shared: &StateMutex,
    params: &Value,
    progress: Progress<'_>,
) -> Result<Value, String> {
    let prep = {
        let mut state = shared.lock().map_err(|_| "通信服务状态不可用")?;
        actions::check_assistant_context(&state, "update.transfer", params)?;
        if state.fault_reset.is_some() {
            return Err("正在清除故障, 请等待设备确认".into());
        }
        if !state.device_capabilities().can_update_transfer {
            return Err("当前设备不支持固件升级".into());
        }
        if state.transport == "ethernet"
            && matches!(state.ethernet_protocol.as_str(), "fsa_v3" | "fsa_v2")
        {
            let prep = prepare_fsa_ethernet_ota(&mut state, params, progress)?;
            state.flashing_in_progress = true;
            drop(state);
            let _guard = FlashingGuard(shared);
            let outcome = execute_prepared_fsa_ota(&prep, progress);
            let mut state = shared.lock().map_err(|_| "通信服务状态不可用")?;
            state.flashing_in_progress = false;
            state.revision += 1;
            let (dev, message) = match outcome {
                Ok(ok) => ok,
                Err(e) => {
                    state.push_log("error", LogSource::Flash, &e);
                    return Err(e);
                }
            };
            state.fsa_current_version = dev.version_summary();
            progress(&FlashProgressEvent::new(
                FlashProgressStage::Done,
                Some((1, 1)),
                &message,
            ));
            state.push_log("info", LogSource::Flash, &message);
            return Ok(json!({
                "ok": true,
                "message": message,
                "device": dev,
                "state": state.build_full_state()
            }));
        }
        if state.external_device.is_some() {
            return flash(&mut state, params, progress);
        }
        let prep = prepare_jlink_flash(&mut state, params)?;
        if prep.file.is_file() {
            state.firmware_file = prep.file.display().to_string();
        }
        state.flashing_in_progress = true;
        prep
    };
    let _guard = FlashingGuard(shared);
    let outcome = execute_jlink_flash(&prep, params, progress);
    let mut state = shared.lock().map_err(|_| "通信服务状态不可用")?;
    state.flashing_in_progress = false;
    state.reset_link_commands();
    state.last_mbox_feedback = None;
    state.mbox_storage_busy = false;
    state.sdo.reset();
    state.revision += 1;
    let (flashed_serial, done_event, message) = match outcome {
        Ok(ok) => ok,
        Err(e) => {
            state.push_log("error", LogSource::Flash, &e);
            return Err(e);
        }
    };
    state.jlink_probe = flashed_serial.to_string();
    if let Some((uid_addr, uid_bytes)) = state.fallback_uid_spec()
        && let Ok((probe_jl, _)) = tuning::open_device_with_attach_tuned(
            Some(flashed_serial),
            prep.jlink_speed_khz,
            &prep.jlink_device,
            prep.debug_iface,
            prep.profile.connection.live_attach.clone(),
        )
    {
        let mut buf = vec![0u8; uid_bytes];
        if probe_jl.read(uid_addr, &mut buf).is_ok()
            && let Some(uid) = identify::format_uid_bytes(&buf)
        {
            let db_path = state.records_db_path();
            let model = state.project_model_key();
            identify::save_binding(&db_path, &uid, &model, &uid, None, false, "debugger");
        }
    }
    progress(&done_event);
    state.push_log("info", LogSource::Flash, &message);
    Ok(json!({
        "ok": true,
        "overwriteParameters": prep.overwrite_parameters,
        "clearCalibration": prep.clear_calibration,
        "clearLogs": prep.clear_logs,
        "message": message,
        "state": state.build_full_state()
    }))
}

fn backup_region_spec(index: u64) -> Result<(&'static str, &'static str), String> {
    match index {
        0 => Ok(("parameters", "参数区")),
        1 => Ok(("motion-calibration", "校准区")),
        2 => Ok(("fault-records", "日志区")),
        _ => Err("无效的备份分区".into()),
    }
}

fn manifest_backup_region(state: &RtlinkDaemonState, key: &str) -> Result<(u32, u32), String> {
    let file = image_path(state, &Value::Null);
    let path = file.with_file_name("manifest.json");
    let manifest: Value = serde_json::from_slice(
        &fs::read(&path).map_err(|_| "未获取到设备分区地址, 请先编译或连接设备后再擦除")?,
    )
    .map_err(|_| "固件构建清单无效, 请重新编译当前工程")?;
    let range = region(&manifest["flashLayout"]["backup"][key])?;
    Ok((range.start, range.end - range.start))
}

fn protected_for_backup_erase(
    ranges: Vec<Range<u32>>,
    address: u32,
    capacity: u32,
) -> Result<Vec<Range<u32>>, String> {
    let target_end = address
        .checked_add(capacity)
        .filter(|&end| end > address)
        .ok_or("分区擦除结束地址溢出")?;
    Ok(ranges
        .into_iter()
        .filter(|r| !(r.start == address && r.end == target_end))
        .collect())
}

struct PreparedEraseBackup {
    region_index: u64,
    label: &'static str,
    address: u32,
    end: u32,
    capacity: u32,
    protected: Vec<Range<u32>>,
    jlink_probe: String,
    jlink_probe_user_set: bool,
    connected_serial: Option<u32>,
    jlink_speed_khz: u32,
    jlink_device: String,
    live_attach: Option<crate::jlink::LiveAttach>,
    debug_iface: DebugInterface,
    was_connected: bool,
}

fn prepare_erase_backup(
    state: &mut RtlinkDaemonState,
    params: &Value,
    progress: Progress<'_>,
) -> Result<PreparedEraseBackup, String> {
    if state.flashing_in_progress {
        return Err("正在执行固件烧录或 Flash 擦除, 请稍候".into());
    }
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Prepare,
        None,
        "核对备份分区范围",
    ));
    let region_index = params["region"].as_u64().ok_or("请指定要擦除的备份分区")?;
    let (key, label) = backup_region_spec(region_index)?;
    if state.transport != "debugger" {
        return Err("擦除 Flash 备份分区需要选择调试器连接方式".into());
    }
    if state.connected && (state.is_drive_enabled() || state.feedback_calibrating()) {
        return Err("请先失能电机并停止校准后再擦除分区".into());
    }
    if state.ensemble.is_connected() {
        state.band.stop();
        state.ensemble.disconnect();
    }
    let (address, capacity) = match state.diagnostics.storage_region(key) {
        Some(live) => live,
        None => manifest_backup_region(state, key)?,
    };
    let end = address
        .checked_add(capacity - 1)
        .ok_or("分区擦除结束地址溢出")?;
    let protected =
        protected_for_backup_erase(state.profile.protected_ranges()?, address, capacity)?;
    let connected_serial = state.live_jlink.as_ref().and_then(Jlink::serial);
    let was_connected = state.connected;
    if was_connected {
        progress(&FlashProgressEvent::new(
            FlashProgressStage::Disconnect,
            None,
            "断开设备在线连接",
        ));
        state.end_link();
        state.mbox_release_requested = true;
        let mut live = state.live_jlink.take();
        state.release_jlink(&mut live);
    }
    Ok(PreparedEraseBackup {
        region_index,
        label,
        address,
        end,
        capacity,
        protected,
        jlink_probe: state.jlink_probe.clone(),
        jlink_probe_user_set: state.jlink_probe_user_set,
        connected_serial,
        jlink_speed_khz: state.jlink_speed_khz,
        jlink_device: state.jlink_device.clone(),
        live_attach: state.profile.connection.live_attach.clone(),
        debug_iface: state.current_debug_interface(),
        was_connected,
    })
}

fn execute_erase_backup(prep: &PreparedEraseBackup, progress: Progress<'_>) -> Result<(), String> {
    if prep.was_connected {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Probe,
        None,
        "检测调试器与目标板连接",
    ));
    let (candidates, _) = resolve_jlink_candidates(
        &prep.jlink_probe,
        prep.jlink_probe_user_set || prep.connected_serial.is_some(),
        prep.connected_serial,
        prep.jlink_speed_khz,
        &prep.jlink_device,
        prep.debug_iface,
        prep.live_attach.clone(),
        prep.jlink_probe != "auto",
    )?;
    let mut last_err = None;
    for (idx, &serial) in candidates.iter().enumerate() {
        let opts = FlashOptions {
            probe: Some(serial),
            speed_khz: prep.jlink_speed_khz,
            device: prep.jlink_device.clone(),
            transport: Some(prep.debug_iface),
            address: Some(prep.address),
            protected_regions: prep.protected.clone(),
            erase_regions: Vec::new(),
        };
        match erase_with_event(opts, Some((prep.address, prep.end)), &|ev| {
            if ev.stage != FlashProgressStage::Done {
                progress(ev);
            }
        }) {
            Ok(_) => {
                last_err = None;
                break;
            }
            Err(e) => {
                let can_try_next = idx + 1 < candidates.len() && is_dap_attach_only_error(&e);
                last_err = Some(e);
                if !can_try_next {
                    break;
                }
            }
        }
    }
    if let Some(e) = last_err {
        return Err(e);
    }
    std::thread::sleep(std::time::Duration::from_millis(150));
    Ok(())
}

fn finalize_erase_backup(
    state: &mut RtlinkDaemonState,
    prep: &PreparedEraseBackup,
    outcome: Result<(), String>,
    progress: Progress<'_>,
) -> Result<Value, String> {
    state.revision += 1;
    if let Err(e) = outcome {
        state.push_log(
            "error",
            LogSource::Flash,
            format!("擦除{}失败: {e}", prep.label),
        );
        return Err(e);
    }
    progress(&FlashProgressEvent::new(
        FlashProgressStage::Done,
        Some((1, 1)),
        "分区擦除完成",
    ));
    let message = format!(
        "已擦除{} (0x{:08X}~0x{:08X}, {} KiB)",
        prep.label,
        prep.address,
        prep.end,
        prep.capacity / 1024
    );
    state.push_log("info", LogSource::Flash, &message);
    Ok(json!({
        "ok": true,
        "region": prep.region_index,
        "label": prep.label,
        "address": prep.address,
        "bytes": prep.capacity,
        "message": message,
        "state": state.build_full_state()
    }))
}

pub(super) fn erase_backup(
    state: &mut RtlinkDaemonState,
    params: &Value,
    progress: Progress<'_>,
) -> Result<Value, String> {
    let prep = prepare_erase_backup(state, params, progress)?;
    let outcome = execute_erase_backup(&prep, progress);
    finalize_erase_backup(state, &prep, outcome, progress)
}

pub(super) fn erase_backup_shared(
    shared: &StateMutex,
    params: &Value,
    progress: Progress<'_>,
) -> Result<Value, String> {
    let prep = {
        let mut state = shared.lock().map_err(|_| "通信服务状态不可用")?;
        actions::check_assistant_context(&state, "device.erase_backup", params)?;
        if state.fault_reset.is_some() {
            return Err("正在清除故障, 请等待设备确认".into());
        }
        let prep = prepare_erase_backup(&mut state, params, progress)?;
        state.flashing_in_progress = true;
        prep
    };
    let _guard = FlashingGuard(shared);
    let outcome = execute_erase_backup(&prep, progress);
    let mut state = shared.lock().map_err(|_| "通信服务状态不可用")?;
    state.flashing_in_progress = false;
    finalize_erase_backup(&mut state, &prep, outcome, progress)
}

#[cfg(test)]
mod tests;
