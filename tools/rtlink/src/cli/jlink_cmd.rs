use super::{
    explicit_jlink_probe, find_option, flash_cmd::read_memory_to_vec, has_flag, parse_u32,
    required_option, resolve_jlink_probe, resolve_jlink_target,
};
use crate::{
    flash::jlink_executable,
    jlink::{ffi::Jlink, list_probes, symbols},
};
use serde_json::{Value, json};
use std::path::Path;

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub(crate) fn run(
    args: &[String],
    progress: Option<&(dyn Fn(&str) + Send + Sync)>,
) -> Result<Value, String> {
    let subcommand = args.first().map(String::as_str).unwrap_or("probes");
    match subcommand {
        "probes" => {
            let active_sessions: Vec<_> = crate::session_share::list_active_sessions()
                .into_iter()
                .filter(|s| s.identity.transport == "jlink")
                .collect();
            let probes: Vec<u32> = if !active_sessions.is_empty() {
                active_sessions
                    .iter()
                    .filter_map(|s| s.identity.probe)
                    .collect()
            } else {
                list_probes()
            };
            Ok(json!({
                "available": crate::jlink::capability().available,
                "executable": jlink_executable().map(|path| path.display().to_string()),
                "probes": probes,
                "activeSessions": active_sessions.iter().map(|s| json!({
                    "probe": s.identity.probe,
                    "owner": s.owner,
                    "pid": s.pid,
                    "sharedRead": s.allow_shared_reads
                })).collect::<Vec<_>>()
            }))
        }
        "symbols" => {
            let elf_path = required_option(&args[1..], "--elf")?;
            let filter = find_option(&args[1..], "--filter").map(|text| text.to_ascii_lowercase());
            let limit = match find_option(&args[1..], "--limit") {
                Some(raw) => parse_u32(&raw, "--limit")? as usize,
                None => 200,
            };
            let loaded = symbols::load(Path::new(&elf_path))?;
            let mut matched = Vec::new();
            let mut total_matched = 0usize;
            for variable in &loaded.variables {
                if let Some(needle) = &filter
                    && !variable.name.to_ascii_lowercase().contains(needle)
                {
                    continue;
                }
                total_matched += 1;
                if matched.len() < limit {
                    let build_id = variable.image.as_ref().map(|image| encode_hex(&image.build));
                    let core = variable.image.as_ref().map(|image| image.core);
                    matched.push(json!({
                        "name": variable.name,
                        "address": format!("0x{:08X}", variable.address),
                        "type": variable.scalar.label(),
                        "bytes": variable.scalar.size(),
                        "littleEndian": variable.little_endian,
                        "core": core,
                        "buildId": build_id
                    }));
                }
            }
            Ok(json!({
                "elf": elf_path,
                "totalVariables": loaded.variables.len(),
                "omittedVariables": loaded.omitted,
                "matchedVariables": total_matched,
                "returned": matched.len(),
                "variables": matched
            }))
        }
        "read-mem" => {
            let rest = &args[1..];
            let address = parse_u32(&required_option(rest, "--address")?, "--address")?;
            let byte_count = parse_u32(&required_option(rest, "--bytes")?, "--bytes")?;
            let target = resolve_jlink_target(rest)?;
            let explicit_probe = explicit_jlink_probe(rest)?;
            let (probe, data) = if let Some(active) =
                crate::session_share::find_jlink_session(explicit_probe)?
            {
                let serial = active.identity.probe.unwrap_or(0);
                let bytes = crate::session_share::read_memory_shared(
                    &active,
                    address,
                    byte_count,
                    progress,
                )?;
                (serial, bytes)
            } else {
                let probe = resolve_jlink_probe(rest)?;
                let speed_khz = match find_option(rest, "--speed-khz") {
                    Some(raw) => parse_u32(&raw, "--speed-khz")?,
                    None => 12_000,
                };
                let jlink = Jlink::open_target(Some(probe), speed_khz, target)?;
                let bytes = read_memory_to_vec(&jlink, address, byte_count, progress)?;
                (probe, bytes)
            };
            if let Some(output_path) = find_option(rest, "--output") {
                if let Some(parent) = Path::new(&output_path).parent()
                    && !parent.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
                }
                std::fs::write(&output_path, &data).map_err(|error| error.to_string())?;
            }
            let preview_len = data.len().min(4096);
            let mut response = json!({
                "probe": probe,
                "device": target.device(),
                "address": format!("0x{:08X}", address),
                "bytes": data.len(),
                "truncatedPreview": data.len() > preview_len,
                "hex": encode_hex(&data[..preview_len])
            });
            if has_flag(rest, "--words") {
                let words: Vec<String> = data[..preview_len - (preview_len % 4)]
                    .chunks_exact(4)
                    .map(|chunk| {
                        format!(
                            "0x{:08X}",
                            u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]])
                        )
                    })
                    .collect();
                response["wordsLe"] = json!(words);
            }
            if let Some(output_path) = find_option(rest, "--output") {
                response["output"] = json!(output_path);
            }
            Ok(response)
        }
        _ => Err(format!(
            "未知 jlink 子命令“{subcommand}”。可选：probes、symbols、read-mem。"
        )),
    }
}
