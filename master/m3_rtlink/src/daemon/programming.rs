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

struct FlashingGuard<'a>(&'a Mutex<RtlinkDaemonState>);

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
        jlink_speed_khz: state.jlink_speed_khz,
        jlink_device: state.jlink_device.clone(),
        debug_iface: state.current_debug_interface(),
        overwrite_parameters,
        clear_calibration,
        clear_logs,
    })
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
        "检测 J-Link 调试器",
    ));
    let probes = list_probes();
    let serial = if prep.jlink_probe == "auto" {
        match probes.as_slice() {
            [serial] => *serial,
            [] => return Err("请连接 J-Link 调试器并确认目标板供电后再执行烧录".into()),
            _ => return Err("检测到多台 J-Link, 请明确选择调试器".into()),
        }
    } else {
        prep.jlink_probe
            .parse::<u32>()
            .map_err(|_| "J-Link 调试器序列号无效")?
    };
    if let Some(expected) = params.get("expectedImage")
        && expected["probe"] != serial
    {
        return Err("J-Link 调试器已变化, 请重新确认烧录".into());
    }
    let erase_regions = firmware.erase_regions(prep.clear_calibration, prep.clear_logs);
    let opts = FlashOptions {
        probe: Some(serial),
        speed_khz: prep.jlink_speed_khz,
        device: prep.jlink_device.clone(),
        transport: Some(prep.debug_iface),
        address: Some(firmware.address),
        protected_regions: firmware.protected.clone(),
        erase_regions,
    };
    let result = flash_checked_with_event(&prep.file, opts, Some(&firmware.digest), &|ev| {
        if ev.stage != FlashProgressStage::Done {
            progress(ev);
        }
    })
    .and_then(|_| {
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
            })
    });
    if let Err(e) = result {
        return Err(e);
    }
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
                "{} 固件及工程参数已写入并校验完成 (J-Link S/N {serial})",
                prep.profile.name
            ),
        ),
        (true, false) => (
            format!("固件和工程参数均已校验 (已清空{cleared_text})"),
            format!(
                "{} 固件及工程参数已写入并校验完成, 已清空{cleared_text} (J-Link S/N {serial})",
                prep.profile.name
            ),
        ),
        (false, true) => (
            "固件已校验 (已保留设备参数区)".to_owned(),
            format!(
                "{} 固件已写入并校验完成, 已保留设备原有参数区 (J-Link S/N {serial})",
                prep.profile.name
            ),
        ),
        (false, false) => (
            format!("固件已校验 (已保留设备参数区, 已清空{cleared_text})"),
            format!(
                "{} 固件已写入并校验完成, 已保留设备原有参数区, 已清空{cleared_text} (J-Link S/N {serial})",
                prep.profile.name
            ),
        ),
    };
    let done_event = FlashProgressEvent::new(FlashProgressStage::Done, Some((1, 1)), done_detail);
    Ok((serial, done_event, message))
}

pub(super) fn flash(
    state: &mut RtlinkDaemonState,
    params: &Value,
    progress: Progress<'_>,
) -> Result<Value, String> {
    if !state.device_capabilities().can_update_transfer {
        return Err("当前设备不支持固件升级".into());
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
    let (_, done_event, message) = match outcome {
        Ok(ok) => ok,
        Err(e) => {
            state.push_log("error", LogSource::Flash, &e);
            return Err(e);
        }
    };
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
    shared: &Mutex<RtlinkDaemonState>,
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
    let (_, done_event, message) = match outcome {
        Ok(ok) => ok,
        Err(e) => {
            state.push_log("error", LogSource::Flash, &e);
            return Err(e);
        }
    };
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
    connected_serial: Option<u32>,
    jlink_speed_khz: u32,
    jlink_device: String,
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
    if state.transport != "jlink" {
        return Err("擦除 Flash 备份分区需要选择 J-Link 连接方式".into());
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
        connected_serial,
        jlink_speed_khz: state.jlink_speed_khz,
        jlink_device: state.jlink_device.clone(),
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
        "检测 J-Link 调试器",
    ));
    let serial = if prep.jlink_probe == "auto" {
        if let Some(serial) = prep.connected_serial {
            serial
        } else {
            let probes = list_probes();
            match probes.as_slice() {
                [serial] => *serial,
                [] => return Err("请连接 J-Link 调试器并确认目标板供电后再执行擦除".into()),
                _ => return Err("检测到多台 J-Link, 请明确选择调试器".into()),
            }
        }
    } else {
        prep.jlink_probe
            .parse::<u32>()
            .map_err(|_| "J-Link 调试器序列号无效")?
    };
    let opts = FlashOptions {
        probe: Some(serial),
        speed_khz: prep.jlink_speed_khz,
        device: prep.jlink_device.clone(),
        transport: Some(prep.debug_iface),
        address: Some(prep.address),
        protected_regions: prep.protected.clone(),
        erase_regions: Vec::new(),
    };
    erase_with_event(opts, Some((prep.address, prep.end)), &|ev| {
        if ev.stage != FlashProgressStage::Done {
            progress(ev);
        }
    })?;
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
    shared: &Mutex<RtlinkDaemonState>,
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
