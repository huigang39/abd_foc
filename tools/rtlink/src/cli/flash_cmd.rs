use super::{
    collect_options, explicit_jlink_probe, find_option, has_flag, parse_u32, required_option,
    resolve_jlink_probe, resolve_jlink_target,
};
use crate::{
    flash::{FlashOptions, flash_with_progress, jlink_executable, read_image},
    jlink::ffi::Jlink,
};
use crate::platforms::DebugInterface;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{ops::Range, path::{Path, PathBuf}};

const CHUNK_BYTES: usize = 65_536;
const STM32H745_LOW_PROTECTED: Range<u32> = 0x0800_0000..0x0808_0000;
const STM32H745_HIGH_PROTECTED: Range<u32> = 0x080E_0000..0x0820_0000;

fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn parse_range(spec: &str) -> Result<Range<u32>, String> {
    let (start_raw, end_raw) = spec
        .split_once(':')
        .or_else(|| spec.split_once(".."))
        .ok_or_else(|| format!("保护区间“{spec}”格式无效，应为 0xSTART:0xEND。"))?;
    let start = parse_u32(start_raw, "保护起始地址")?;
    let end = parse_u32(end_raw, "保护结束地址")?;
    if end <= start {
        return Err(format!("保护区间“{spec}”结束地址必须大于起始地址。"));
    }
    Ok(start..end)
}

fn extract_build_report(
    report_path: &Path,
) -> Result<(PathBuf, Option<String>, Option<String>, Vec<Range<u32>>), String> {
    let bytes = std::fs::read(report_path)
        .map_err(|error| format!("无法读取构建报告 {}：{error}", report_path.display()))?;
    let report: Value =
        serde_json::from_slice(&bytes).map_err(|error| format!("构建报告 JSON 无效：{error}"))?;
    let hex_path = report["artifacts"]
        .as_array()
        .and_then(|artifacts| {
            artifacts
                .iter()
                .find(|item| item["kind"] == "hex")
                .or_else(|| artifacts.iter().find(|item| item["kind"] == "bin"))
        })
        .and_then(|item| item["path"].as_str())
        .map(PathBuf::from)
        .ok_or_else(|| "构建报告中未找到 hex 或 bin 固件产物。".to_owned())?;
    let build_id = report["identity"]["buildId"].as_str().map(str::to_owned);
    let mcu = report["mcu"]
        .as_str()
        .or_else(|| report["manifest"]["mcu"].as_str())
        .map(str::to_owned);
    let mut protected = Vec::new();
    if let Some(layout) = report["flashLayout"].as_object() {
        for key in ["bootloader", "parameters", "parameterBackup"] {
            if let (Some(addr), Some(size)) = (
                layout.get(key).and_then(|item| item["address"].as_u64()),
                layout
                    .get(key)
                    .and_then(|item| item["maxBytes"].as_u64().or_else(|| item["bytes"].as_u64())),
            ) && size > 0
                && let (Ok(start), Ok(end)) = (u32::try_from(addr), u32::try_from(addr + size))
            {
                protected.push(start..end);
            }
        }
    }
    Ok((hex_path, build_id, mcu, protected))
}

fn inspect_file(args: &[String]) -> Result<Value, String> {
    let path_str = find_option(args, "--file")
        .or_else(|| find_option(args, "--build-report"))
        .ok_or_else(|| "请通过 --file <fw.hex|fw.bin|manifest.json> 指定文件。".to_owned())?;
    let path = PathBuf::from(&path_str);
    let address = match find_option(args, "--address") {
        Some(raw) => Some(parse_u32(&raw, "--address")?),
        None => None,
    };
    let is_json = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    let (firmware_path, build_id, report_mcu, report_protected) = if is_json {
        extract_build_report(&path)?
    } else {
        (path.clone(), None, None, Vec::new())
    };
    let image = read_image(&firmware_path, address)?;
    let total_bytes: usize = image.segments.iter().map(|segment| segment.bytes.len()).sum();
    Ok(json!({
        "file": firmware_path.display().to_string(),
        "format": if image.binary { "bin" } else { "hex" },
        "fileSha256": sha256_hex(&image.bytes),
        "totalPayloadBytes": total_bytes,
        "buildId": build_id,
        "mcu": report_mcu,
        "protectedRegionsFromReport": report_protected.iter().map(|range| json!({
            "start": format!("0x{:08X}", range.start),
            "end": format!("0x{:08X}", range.end)
        })).collect::<Vec<_>>(),
        "segments": image.segments.iter().map(|segment| json!({
            "address": format!("0x{:08X}", segment.address),
            "endAddress": format!("0x{:08X}", segment.address as u64 + segment.bytes.len() as u64),
            "bytes": segment.bytes.len(),
            "sha256": sha256_hex(&segment.bytes)
        })).collect::<Vec<_>>()
    }))
}

pub(crate) fn read_memory_to_vec(
    jlink: &Jlink,
    base_address: u32,
    total_bytes: u32,
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Vec<u8>, String> {
    if total_bytes == 0 || total_bytes > 64 * 1024 * 1024 {
        return Err("读取字节数须在 1 字节～64 MiB 之间。".into());
    }
    base_address
        .checked_add(total_bytes - 1)
        .ok_or("读取地址范围溢出 32 位地址空间。")?;
    let mut output = vec![0u8; total_bytes as usize];
    let mut offset = 0usize;
    while offset < output.len() {
        let chunk = (output.len() - offset).min(CHUNK_BYTES);
        let current_address = base_address + offset as u32;
        jlink.read(current_address, &mut output[offset..offset + chunk])?;
        offset += chunk;
        if let Some(report) = progress
            && (offset == output.len() || offset % (256 * 1024) == 0)
        {
            report(&format!(
                "[读取] 0x{:08X} ({}KB/{}KB)",
                current_address,
                offset / 1024,
                output.len() / 1024
            ));
        }
    }
    Ok(output)
}

fn backup_flash(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let output_path = PathBuf::from(required_option(args, "--output")?);
    let target = resolve_jlink_target(args)?;
    let default_base = target
        .definition()
        .map_or(0x0800_0000, |definition| definition.debug.image_address);
    let address = match find_option(args, "--address") {
        Some(raw) => parse_u32(&raw, "--address")?,
        None => default_base,
    };
    let total_bytes = match find_option(args, "--bytes") {
        Some(raw) => parse_u32(&raw, "--bytes")?,
        None => 0x0020_0000,
    };
    let (probe, data) =
        if let Some(active) = crate::session_share::find_jlink_session(explicit_jlink_probe(args)?)? {
            let serial = active.identity.probe.unwrap_or(0);
            let bytes = crate::session_share::read_memory_shared(
                &active,
                address,
                total_bytes,
                progress,
            )?;
            (serial, bytes)
        } else {
            let probe = resolve_jlink_probe(args)?;
            let speed_khz = match find_option(args, "--speed-khz") {
                Some(raw) => parse_u32(&raw, "--speed-khz")?,
                None => 12_000,
            };
            let jlink = Jlink::open_target(Some(probe), speed_khz, target)?;
            let bytes = read_memory_to_vec(&jlink, address, total_bytes, progress)?;
            (probe, bytes)
        };
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&output_path, &data).map_err(|error| error.to_string())?;
    Ok(json!({
        "status": "backed_up",
        "probe": probe,
        "device": target.device(),
        "address": format!("0x{:08X}", address),
        "bytes": data.len(),
        "sha256": sha256_hex(&data),
        "output": output_path.display().to_string()
    }))
}

fn verify_flash(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let file_arg = find_option(args, "--file")
        .or_else(|| find_option(args, "--build-report"))
        .ok_or_else(|| "请通过 --file 或 --build-report 指定待校验固件。".to_owned())?;
    let input_path = PathBuf::from(&file_arg);
    let (firmware_path, build_id, _, _) = if input_path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        extract_build_report(&input_path)?
    } else {
        (input_path, None, None, Vec::new())
    };
    let address = match find_option(args, "--address") {
        Some(raw) => Some(parse_u32(&raw, "--address")?),
        None => None,
    };
    let image = read_image(&firmware_path, address)?;
    let target = resolve_jlink_target(args)?;
    let shared_active = crate::session_share::find_jlink_session(explicit_jlink_probe(args)?)?;
    let (probe, direct_jlink) = if let Some(active) = &shared_active {
        (active.identity.probe.unwrap_or(0), None)
    } else {
        let probe = resolve_jlink_probe(args)?;
        let speed_khz = match find_option(args, "--speed-khz") {
            Some(raw) => parse_u32(&raw, "--speed-khz")?,
            None => 12_000,
        };
        (
            probe,
            Some(Jlink::open_target(Some(probe), speed_khz, target)?),
        )
    };
    let mut segment_reports = Vec::new();
    let mut all_matched = true;
    for segment in &image.segments {
        let actual = if let Some(active) = &shared_active {
            crate::session_share::read_memory_shared(
                active,
                segment.address,
                segment.bytes.len() as u32,
                progress,
            )?
        } else {
            read_memory_to_vec(
                direct_jlink.as_ref().unwrap(),
                segment.address,
                segment.bytes.len() as u32,
                progress,
            )?
        };
        let mismatch = segment
            .bytes
            .iter()
            .zip(actual.iter())
            .enumerate()
            .find(|(_, (expected_byte, actual_byte))| expected_byte != actual_byte);
        if let Some((offset, (expected_byte, actual_byte))) = mismatch {
            all_matched = false;
            segment_reports.push(json!({
                "address": format!("0x{:08X}", segment.address),
                "bytes": segment.bytes.len(),
                "matched": false,
                "firstMismatchAddress": format!("0x{:08X}", segment.address + offset as u32),
                "expectedByte": format!("0x{:02X}", expected_byte),
                "actualByte": format!("0x{:02X}", actual_byte)
            }));
        } else {
            segment_reports.push(json!({
                "address": format!("0x{:08X}", segment.address),
                "bytes": segment.bytes.len(),
                "matched": true,
                "sha256": sha256_hex(&actual)
            }));
        }
    }
    if !all_matched {
        return Err(serde_json::to_string(&json!({
            "verified": false,
            "probe": probe,
            "device": target.device(),
            "buildId": build_id,
            "segments": segment_reports
        }))
        .map_err(|error| error.to_string())?);
    }
    Ok(json!({
        "status": "verified",
        "verified": true,
        "probe": probe,
        "device": target.device(),
        "buildId": build_id,
        "segments": segment_reports
    }))
}

fn write_flash(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let (firmware_path, build_id, report_mcu, mut protected_regions) =
        if let Some(report) = find_option(args, "--build-report") {
            extract_build_report(Path::new(&report))?
        } else {
            (
                PathBuf::from(required_option(args, "--file")?),
                None,
                None,
                Vec::new(),
            )
        };
    let explicit_probe = explicit_jlink_probe(args)?;
    if let Some(active) = crate::session_share::find_jlink_session(explicit_probe)? {
        eprintln!(
            "\x1b[33m[警告] 设备 ({}) 已被 {} (PID {}) 连接, 正在请求其失能并暂时释放 J-Link, 烧录完成后对方将自动重连\x1b[0m",
            active.identity.source_label, active.owner, active.pid
        );
        crate::session_share::request_release_for_flash(&active, "rtlink flash write")?;
    }
    let probe = resolve_jlink_probe(args)?;
    let speed_khz = match find_option(args, "--speed-khz") {
        Some(raw) => parse_u32(&raw, "--speed-khz")?,
        None => 4000,
    };
    let flash_identity = crate::session_share::SessionIdentity::jlink(
        Some(probe),
        speed_khz,
        report_mcu.as_deref().unwrap_or("MCU"),
    );
    crate::session_share::ensure_exclusive_access(&flash_identity)?;
    let _flash_guard = crate::session_share::SessionShareHost::start(
        flash_identity,
        "rtlink flash write",
        false,
    )
    .ok();
    let address = match find_option(args, "--address") {
        Some(raw) => Some(parse_u32(&raw, "--address")?),
        None => None,
    };
    let target = if find_option(args, "--mcu").is_some() {
        Some(resolve_jlink_target(args)?)
    } else if let Some(mcu_name) = &report_mcu {
        let candidate = crate::jlink::Target::for_mcu(mcu_name);
        candidate.definition().map(|_| candidate)
    } else {
        Some(crate::jlink::Target::default())
    };
    let device = find_option(args, "--device").unwrap_or_else(|| {
        target
            .and_then(|item| item.definition())
            .map_or_else(|| "STM32H745II".into(), |def| def.debug.device.clone())
    });
    let transport = match find_option(args, "--interface") {
        Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "swd" => Some(DebugInterface::Swd),
            "jtag" => Some(DebugInterface::Jtag),
            _ => return Err("烧录调试接口仅支持 swd 或 jtag。".into()),
        },
        None => target
            .and_then(|item| item.definition())
            .map(|def| def.debug.interface),
    };
    if has_flag(args, "--cm7-only") {
        protected_regions.push(STM32H745_LOW_PROTECTED);
        protected_regions.push(STM32H745_HIGH_PROTECTED);
    }
    for spec in collect_options(args, "--protect") {
        protected_regions.push(parse_range(&spec)?);
    }

    let image = read_image(&firmware_path, address)?;
    let backup_summary = if let Some(backup_file) = find_option(args, "--backup") {
        let jlink_target = target.unwrap_or_default();
        let backup_address = match find_option(args, "--backup-address") {
            Some(raw) => parse_u32(&raw, "--backup-address")?,
            None => jlink_target
                .definition()
                .map_or(0x0800_0000, |def| def.debug.image_address),
        };
        let backup_bytes = match find_option(args, "--backup-bytes") {
            Some(raw) => parse_u32(&raw, "--backup-bytes")?,
            None => 0x0020_0000,
        };
        let jlink = Jlink::open_target(Some(probe), speed_khz.max(12_000), jlink_target)?;
        let bytes = read_memory_to_vec(&jlink, backup_address, backup_bytes, progress)?;
        drop(jlink);
        let backup_path = PathBuf::from(&backup_file);
        if let Some(parent) = backup_path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        std::fs::write(&backup_path, &bytes).map_err(|error| error.to_string())?;
        Some(json!({
            "path": backup_path.display().to_string(),
            "address": format!("0x{:08X}", backup_address),
            "bytes": bytes.len(),
            "sha256": sha256_hex(&bytes)
        }))
    } else {
        None
    };

    let options = FlashOptions {
        probe: Some(probe),
        speed_khz,
        device: device.clone(),
        transport,
        address,
        protected_regions: protected_regions.clone(),
    };
    fn silent(_: &str) {}
    let callback: &(dyn Fn(&str) + Send + Sync) = progress.unwrap_or(&silent);
    let log_path = flash_with_progress(&firmware_path, options, callback)?;
    Ok(json!({
        "status": "flashed",
        "probe": probe,
        "device": device,
        "speedKhz": speed_khz,
        "file": firmware_path.display().to_string(),
        "buildId": build_id,
        "jlinkExecutable": jlink_executable().map(|path| path.display().to_string()),
        "log": log_path.display().to_string(),
        "backup": backup_summary,
        "protectedRegions": protected_regions.iter().map(|range| json!({
            "start": format!("0x{:08X}", range.start),
            "end": format!("0x{:08X}", range.end)
        })).collect::<Vec<_>>(),
        "segments": image.segments.iter().map(|segment| json!({
            "address": format!("0x{:08X}", segment.address),
            "bytes": segment.bytes.len(),
            "sha256": sha256_hex(&segment.bytes)
        })).collect::<Vec<_>>()
    }))
}

pub(crate) fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("write");
    if subcommand.starts_with('-') {
        return write_flash(args, progress);
    }
    match subcommand {
        "inspect" | "image-info" => inspect_file(&args[1..]),
        "write" | "program" => write_flash(&args[1..], progress),
        "backup" | "dump" => backup_flash(&args[1..], progress),
        "verify" => verify_flash(&args[1..], progress),
        _ => Err(format!(
            "未知 flash 子命令“{subcommand}”。可选：inspect、write、backup、verify。"
        )),
    }
}
