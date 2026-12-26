pub mod foc;
pub(crate) mod generic;
pub(crate) mod hpm;
pub mod sdk;
pub use crate::engine::process;
pub(crate) use crate::engine::{incremental, workers};
mod progress;
mod stm32;
pub mod toolchains;

use object::{Object, ObjectSection};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

pub(crate) struct ElfLoadSegment {
    pub(crate) file_offset: u64,
    pub(crate) load_address: u64,
    pub(crate) file_size: u64,
}

pub(crate) fn elf32_load_segments(elf_bytes: &[u8]) -> Result<Vec<ElfLoadSegment>, String> {
    if elf_bytes.get(..6) != Some(&[0x7f, b'E', b'L', b'F', 1, 1]) {
        return Err(crate::terminal::tr(
            "Expected a 32-bit little-endian ELF image",
            "需要 ELF32 小端固件",
        )
        .into());
    }
    let u16_at = |offset: usize| -> Result<usize, String> {
        let end = offset.checked_add(2).ok_or_else(|| {
            crate::terminal::tr("ELF header truncated", "ELF 文件头不完整").to_owned()
        })?;
        let slice = elf_bytes.get(offset..end).ok_or_else(|| {
            crate::terminal::tr("ELF header truncated", "ELF 文件头不完整").to_owned()
        })?;
        Ok(u16::from_le_bytes([slice[0], slice[1]]) as usize)
    };
    let u32_at = |offset: usize| -> Result<u64, String> {
        let end = offset.checked_add(4).ok_or_else(|| {
            crate::terminal::tr("ELF program header truncated", "ELF 程序头越界").to_owned()
        })?;
        let slice = elf_bytes.get(offset..end).ok_or_else(|| {
            crate::terminal::tr("ELF program header truncated", "ELF 程序头越界").to_owned()
        })?;
        Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]) as u64)
    };
    let phoff = u32_at(28)? as usize;
    let phsize = u16_at(42)?;
    let phcount = u16_at(44)?;
    if phsize < 32 {
        return Err(
            crate::terminal::tr("Invalid ELF program header size", "ELF 程序头大小无效").into(),
        );
    }
    let mut segments = Vec::with_capacity(phcount);
    for index in 0..phcount {
        let start = index
            .checked_mul(phsize)
            .and_then(|n| phoff.checked_add(n))
            .ok_or_else(|| {
                crate::terminal::tr("ELF program header offset overflow", "ELF 程序头偏移溢出")
                    .to_owned()
            })?;
        if u32_at(start)? != 1 {
            continue;
        }
        segments.push(ElfLoadSegment {
            file_offset: u32_at(start + 4)?,
            load_address: u32_at(start + 12)?,
            file_size: u32_at(start + 16)?,
        });
    }
    Ok(segments)
}

pub(crate) fn elf32_flash_ranges(
    segments: &[ElfLoadSegment],
    object: &object::File<'_>,
    flash_base: u64,
    flash_bytes: u64,
) -> Vec<Value> {
    let flash_end = flash_base.saturating_add(flash_bytes);
    let mut flash_ranges = Vec::new();
    for section in object.sections() {
        if !matches!(section.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & 2 != 0) {
            continue;
        }
        let Some((offset, size)) = section.file_range() else {
            continue;
        };
        if size == 0 {
            continue;
        }
        let Some(section_end) = offset.checked_add(size) else {
            continue;
        };
        for seg in segments {
            let Some(seg_end) = seg.file_offset.checked_add(seg.file_size) else {
                continue;
            };
            if offset < seg.file_offset || section_end > seg_end {
                continue;
            }
            if let Some(load) = seg.load_address.checked_add(offset - seg.file_offset)
                && let Some(load_end) = load.checked_add(size)
                && load >= flash_base
                && load_end <= flash_end
            {
                flash_ranges.push(json!({"address": load, "bytes": size}));
            }
            break;
        }
    }
    flash_ranges
}

fn artifact(path: &Path, kind: &str, extra: Value) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let mut v = json!({"kind":kind,"path":path,"size":bytes.len(),"sha256":sha256(&bytes)});
    if let Some(fields) = extra.as_object() {
        for (k, value) in fields {
            v[k] = value.clone();
        }
    }
    Ok(v)
}

pub(crate) fn text(path: &Path) -> String {
    let value = path.to_string_lossy();

    #[cfg(windows)]
    {
        if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        if let Some(local) = value.strip_prefix(r"\\?\") {
            return local.to_owned();
        }
    }
    value.into_owned()
}
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn format_size(bytes: usize) -> String {
    if bytes >= 1_000_000 {
        let mb = bytes as f64 / 1_000_000.0;
        let text = format!("{mb:.2}");
        format!("{}MB", text.trim_end_matches('0').trim_end_matches('.'))
    } else if bytes >= 10_000 {
        format!("{}KB", (bytes + 500) / 1_000)
    } else if bytes >= 1_000 {
        let kb = bytes as f64 / 1_000.0;
        let text = format!("{kb:.1}");
        format!("{}KB", text.trim_end_matches('0').trim_end_matches('.'))
    } else {
        format!("{bytes}B")
    }
}
pub use crate::engine::hex::encode_hex;

pub fn compile(
    workspace: &Path,
    assets: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    crate::compiler_foc::compile(workspace, assets, root, manifest, project, false, progress)
}
