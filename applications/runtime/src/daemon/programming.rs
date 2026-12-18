use super::*;
use crate::jlink::flash::{FlashOptions, Segment, flash_checked_with_progress, read_image};
use std::ops::Range;

type Progress<'a> = &'a (dyn Fn(&str) + Send + Sync);

struct Firmware {
    digest: String,
    build: [u8; 32],
    entry: u32,
    identity: u32,
    address: u32,
    boot_vector: Option<u32>,
    protected: Vec<Range<u32>>,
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
            &fs::read(&path).map_err(|_| "缺少固件构建清单，请重新编译当前工程")?,
        )
        .map_err(|_| "固件构建清单无效，请重新编译当前工程")?;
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
            .ok_or("缺少工程配置标识，请重新编译当前工程")?;
        if manifest["status"] != "built"
            || manifest["firmwareReady"] != true
            || manifest["profile"] != profile.name
            || manifest["projectFingerprint"] != fingerprint
        {
            return Err("固件与当前工程配置不一致，请重新编译后再烧录".into());
        }
        let artifact = manifest["artifacts"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|a| {
                matches!(a["kind"].as_str(), Some("hex" | "bin"))
                    && a["path"]
                        .as_str()
                        .is_some_and(|p| Path::new(p).file_name() == file.file_name())
            })
            .ok_or("所选固件不在当前工程的构建清单中")?;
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
            || parameters::address(profile).is_none()
            || connection
                .mailbox
                .as_ref()
                .is_none_or(|m| m.protocol != "seqlock-v4")
            || (artifact["kind"] == "bin" && number(&artifact["loadAddress"])? != address)
        {
            return Err("固件地址或邮箱与当前工程不匹配，请重新编译".into());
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
            return Err("外部引导向量表与工程不一致，未开始烧录。请全量编译后重试".into());
        }
        let mut protected = profile.protected_ranges()?;
        for id in ["parameters", "motion-calibration", "fault-records"] {
            protected.push(region(&layout["backup"][id])?);
        }
        for part in layout["preserved"].as_array().into_iter().flatten() {
            protected.push(region(part)?);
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
        })
    }

    fn check_vectors(&self, vector: u32, segments: &[Segment]) -> Result<(), String> {
        // Check the actual HEX/BIN before connecting to a probe. The loader
        // fetches the initial stack and handler from the secondary table.
        let header = |address: u32| {
            segments.iter().find_map(|segment| {
                let index = address.checked_sub(segment.address)? as usize;
                segment.bytes.get(index..index.checked_add(8)?)
            })
        };
        if let Some(primary) = header(self.address)
            && header(vector) == Some(primary)
            && parameters::word(primary, 1) == self.entry
            && self.entry & 1 == 1
        {
            let stack = parameters::word(primary, 0);
            if stack.is_multiple_of(8) && (0x2000_0001..=0x2001_FFC0).contains(&stack) {
                return Ok(());
            }
        }
        Err(format!("0x{vector:08X} 启动向量缺失或与主向量不符，未开始烧录。请全量编译"))
    }

    fn check_identity(&self, data: &[u8; 64]) -> Result<u32, String> {
        use parameters::word;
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
                "读回复位入口 0x{actual:08X}，本次应为 0x{:08X}。请检查引导向量表 0x{:08X}",
                self.entry, self.boot_vector.unwrap_or(self.address)
            ));
        }
        if data[16..48] != self.build {
            return Err("复位入口匹配，但启动标识与本次构建版本不一致".into());
        }
        Ok(boot)
    }

    fn provision(
        &self,
        state: &mut RtlinkDaemonState,
        serial: u32,
        progress: Progress<'_>,
    ) -> Result<(), String> {
        progress("[参数 0/4] 等待新固件启动并核对标识");
        let (probe, _) = tuning::open_device_with_attach_tuned(
            Some(serial),
            state.jlink_speed_khz,
            &state.jlink_device,
            state.current_debug_interface(),
            state.profile.connection.live_attach.clone(),
        )?;
        let read = |addr, out: &mut [u8]| probe.read(addr, out);
        let base = parameters::address(&state.profile).ok_or("缺少参数邮箱")?;
        let start = Instant::now();
        let boot = loop {
            let mut id = [0; 64];
            let result = read(self.identity, &mut id)
                .and_then(|_| self.check_identity(&id))
                .and_then(|boot| {
                    let header = parameters::read_header(base, read)?;
                    if parameters::word(&header, 2) != boot {
                        return Err("参数服务尚未就绪".into());
                    }
                    Ok(boot)
                });
            match result {
                Ok(value) => break value,
                Err(e) if start.elapsed() >= Duration::from_secs(6) => return Err(e),
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        };
        state.install_flash_parameters(boot, read, |a, b| probe.write(a, b), progress)
    }
}

fn image_path(state: &RtlinkDaemonState, params: &Value) -> PathBuf {
    let path = PathBuf::from(
        params["path"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| {
                (!state.firmware_file.trim().is_empty()).then_some(state.firmware_file.as_str())
            })
            .unwrap_or(&state.elf_path),
    );
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("elf"))
    {
        for name in ["foc.hex", "firmware.hex", "rv32.bin", "firmware.bin"] {
            let candidate = path.with_file_name(name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    path
}

pub(super) fn flash(
    state: &mut RtlinkDaemonState,
    params: &Value,
    progress: Progress<'_>,
) -> Result<Value, String> {
    if state.connected {
        return Err("请先断开设备在线连接，再执行固件烧录".into());
    }
    progress("[准备] 核对当前工程与构建清单");
    if let Some(fingerprint) = params.get("projectFingerprint")
        && fingerprint.as_str() != state.profile.project_fingerprint.as_deref()
    {
        return Err("当前工程配置已修改，请重新编译后再烧录".into());
    }
    let file = image_path(state, params);
    if !file.is_file() {
        return Err("请先编译并选择当前工程的固件文件 (.hex / .bin)".into());
    }
    let firmware = Firmware::load(&state.profile, &file)?;
    if let Some(expected) = params.get("expectedImage")
        && (expected["digest"] != firmware.digest || expected["device"] != state.jlink_device)
    {
        return Err("固件或目标芯片已变化，请重新确认烧录".into());
    }
    progress("[探针] 检测 J-Link 探针");
    let probes = list_probes();
    let serial = if state.jlink_probe == "auto" {
        match probes.as_slice() {
            [serial] => *serial,
            [] => return Err("请连接 J-Link 调试器并确认目标板供电后再执行烧录".into()),
            _ => return Err("检测到多台 J-Link，请明确选择烧录探针".into()),
        }
    } else {
        state
            .jlink_probe
            .parse::<u32>()
            .map_err(|_| "J-Link 探针序列号无效")?
    };
    if let Some(expected) = params.get("expectedImage")
        && expected["probe"] != serial.to_string()
    {
        return Err("J-Link 探针已变化，请重新确认烧录".into());
    }
    let opts = FlashOptions {
        probe: Some(serial),
        speed_khz: state.jlink_speed_khz,
        device: state.jlink_device.clone(),
        transport: Some(state.current_debug_interface()),
        address: Some(firmware.address),
        protected_regions: firmware.protected.clone(),
    };
    state.firmware_file = file.display().to_string();
    let result = flash_checked_with_progress(&file, opts, Some(&firmware.digest), &|line| {
        if !line.starts_with("[完成") {
            progress(line);
        }
    })
    .and_then(|_| {
        firmware
            .provision(state, serial, progress)
            .map_err(|e| format!("固件已烧录，工程参数写入或校验未完成。{e}"))
    });
    state.revision += 1;
    if let Err(e) = result {
        state.push_log("error", "flash", &e);
        return Err(e);
    }
    progress("[完成 1/1] 固件和工程参数均已校验");
    let message = format!(
        "{} 固件及工程参数已写入并校验完成（J-Link S/N {serial}）",
        state.profile.name
    );
    state.push_log("info", "flash", &message);
    Ok(json!({"ok":true,"message":message,"state":state.build_full_state()}))
}

#[cfg(test)]
mod tests;
