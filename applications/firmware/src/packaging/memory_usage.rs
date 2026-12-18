use object::{Object, ObjectSection, SectionFlags, elf};
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, ops::Range, path::Path};

fn span(start: u64, bytes: u64) -> Option<Range<u64>> {
    (bytes > 0).then_some(start..start.checked_add(bytes)?)
}

fn hex(text: &str) -> Option<u64> {
    u64::from_str_radix(
        text.strip_prefix("0x")
            .or_else(|| text.strip_prefix("0X"))?,
        16,
    )
    .ok()
}

fn execution_region(line: &str) -> Option<(&str, Range<u64>)> {
    let (name, info) = line.strip_prefix("Execution Region ")?.split_once('(')?;
    let mut base = None;
    let mut capacity = None;
    for field in info.trim_end_matches(')').split(',') {
        let Some((key, value)) = field.trim().split_once(':') else {
            continue;
        };
        match key {
            "Base" | "Exec base" | "Exec Base" => base = hex(value.trim()),
            "Max" => capacity = hex(value.trim()),
            _ => {}
        }
    }
    let bytes = capacity?;
    if bytes == u64::from(u32::MAX) || bytes == u64::MAX {
        return None;
    }
    Some((name.trim(), span(base?, bytes)?))
}

fn regions<'a>(map: &'a str, flash: &Range<u64>) -> Vec<(&'a str, Range<u64>)> {
    let mut regions = Vec::new();
    let mut memory_config = false;
    for line in map.lines().map(str::trim) {
        if line == "Memory Configuration" {
            memory_config = true;
            continue;
        }
        let region = if memory_config {
            if line.is_empty() || line.starts_with("Name ") {
                continue;
            }
            if line.starts_with("Linker script") || line.starts_with("*default*") {
                break;
            }
            let mut fields = line.split_whitespace();
            fields
                .next()
                .and_then(|name| Some((name, span(hex(fields.next()?)?, hex(fields.next()?)?)?)))
        } else {
            execution_region(line)
        };
        if let Some((name, bounds)) = region
            && !name.is_empty()
            && !name.split('_').any(|s| s.eq_ignore_ascii_case("FLASH"))
            && (bounds.end <= flash.start || bounds.start >= flash.end)
        {
            regions.push((name, bounds));
        }
    }
    regions
}

fn merge(mut ranges: Vec<Range<u64>>) -> Vec<Range<u64>> {
    ranges.sort_unstable_by_key(|r| r.start);
    let mut merged: Vec<Range<u64>> = Vec::new();
    for range in ranges {
        if let Some(last) = merged.last_mut()
            && range.start <= last.end
        {
            last.end = last.end.max(range.end);
        } else {
            merged.push(range);
        }
    }
    merged
}

fn row(core: &str, name: &str, region: &Range<u64>, occupied: &[Range<u64>]) -> Value {
    let mut spans = Vec::new();
    let mut used = 0;
    for range in occupied {
        let start = region.start.max(range.start);
        let end = region.end.min(range.end);
        if start < end {
            used += end - start;
            spans.push(json!({"offsetBytes":start - region.start, "bytes":end - start}));
        }
    }
    json!({"core":core, "name":name, "capacityBytes":region.end - region.start, "usedBytes":used, "spans":spans})
}

fn artifact(out_dir: &Path, file: &str) -> Option<Vec<u8>> {
    let root = out_dir.canonicalize().ok()?;
    let build = root.join("build").canonicalize().ok()?;
    let path = build.join(file).canonicalize().ok()?;
    if build.parent()? != root || path.parent()? != build {
        return None;
    }
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || !(1..=100 * 1024 * 1024).contains(&metadata.len()) {
        return None;
    }
    fs::read(path).ok()
}

fn allocated_sections(out_dir: &Path, core: &str) -> Option<Vec<Range<u64>>> {
    let data = artifact(out_dir, &format!("{core}.elf"))?;
    let file = object::File::parse(data.as_slice()).ok()?;
    let sections: Vec<_> = file
        .sections()
        .filter_map(|section| {
            let SectionFlags::Elf { sh_flags } = section.flags() else {
                return None;
            };
            if sh_flags & u64::from(elf::SHF_ALLOC) == 0 {
                return None;
            }
            span(section.address(), section.size())
        })
        .collect();
    (!sections.is_empty()).then_some(sections)
}

fn physical_ram(definitions: &[Value], sections: Vec<Range<u64>>, core: &str) -> Vec<Value> {
    let occupied = merge(sections);
    definitions
        .iter()
        .filter_map(|definition| {
            let bounds = span(
                definition["address"].as_u64()?,
                definition["sizeBytes"].as_u64()?,
            )?;
            let mut usage = row(core, definition["name"].as_str()?, &bounds, &occupied);
            usage["detail"] = definition["description"].clone();
            Some(usage)
        })
        .collect()
}

pub(crate) fn planned_ram(mcu: &str) -> Vec<Value> {
    let definition = crate::configuration::mcu_definition(mcu);
    let mut rows = physical_ram(crate::configuration::items(&definition["ramRegions"]), vec![], "");
    for row in &mut rows {
        row["status"] = json!("待编译");
    }
    rows
}

fn flash_row(images: &[Value], core: &str, flash: &Range<u64>) -> Option<Value> {
    let mut ranges = Vec::new();
    for image in images.iter().filter(|image| image["core"] == core) {
        for part in image["flashRanges"].as_array().filter(|v| !v.is_empty())? {
            let range = span(part["address"].as_u64()?, part["bytes"].as_u64()?)?;
            if range.start < flash.start || range.end > flash.end {
                return None;
            }
            ranges.push(range);
        }
    }
    Some(row(core, "FLASH", flash, &merge(ranges)))
}

pub(crate) fn collect(out_dir: &Path, manifest: &Value) -> Vec<Value> {
    let mut result = Vec::new();
    let Some(images) = manifest["images"].as_array() else {
        return result;
    };
    let mcu = crate::configuration::mcu_definition(manifest["mcu"].as_str().unwrap_or_default());
    let ram = crate::configuration::items(&mcu["ramRegions"]);
    let mut combined = Vec::new();
    let mut seen = BTreeSet::new();
    for core in images.iter().filter_map(|image| image["core"].as_str()) {
        if core.is_empty()
            || !core
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || !seen.insert(core)
        {
            continue;
        }
        let layout = &manifest["flashLayout"][core];
        let (Some(base), Some(bytes)) = (layout["address"].as_u64(), layout["maxBytes"].as_u64())
        else {
            continue;
        };
        let Some(flash) = span(base, bytes) else {
            continue;
        };
        let mut rows = Vec::new();
        if let Some(sections) = allocated_sections(out_dir, core) {
            if !ram.is_empty() {
                combined.extend(sections);
            } else if let Some(map) = artifact(out_dir, &format!("{core}.map")) {
                let occupied = merge(sections);
                for (name, bounds) in regions(&String::from_utf8_lossy(&map), &flash) {
                    let label = mcu["linkerRegionNames"][name].as_str().unwrap_or(name);
                    rows.push((bounds.start, row(core, label, &bounds, &occupied)));
                }
            }
        }
        if let Some(usage) = flash_row(images, core, &flash) {
            rows.push((base, usage));
        }
        rows.sort_by_key(|(start, _)| *start);
        result.extend(rows.into_iter().map(|(_, row)| row));
    }
    let core = if seen.len() == 1 {
        seen.first().copied().unwrap_or_default()
    } else {
        ""
    };
    // A failed ELF read must not produce a report claiming zero usage.
    if combined.is_empty() {
        return result;
    }
    let mut memory = physical_ram(ram, combined, core);
    memory.extend(result);
    memory
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_banks_merge_shared_sections_without_using_linker_names() {
        let mcu = crate::configuration::mcu_definition("STM32H745");
        let ranges = vec![
            0x100..0x180,
            0x20000000..0x20001000,
            0x2001ffc0..0x20020000,
            0x38007100..0x38007200,
            0x38007100..0x38007200,
            0x38007800..0x38007a00,
        ];
        let rows = physical_ram(crate::configuration::items(&mcu["ramRegions"]), ranges, "");
        let bank = |name: &str| rows.iter().find(|r| r["name"] == name).unwrap();
        assert_eq!(bank("ITCM")["usedBytes"], 128);
        assert_eq!(bank("ITCM")["capacityBytes"], 65536);
        assert_eq!(bank("DTCM")["usedBytes"], 4160);
        assert_eq!(bank("DTCM")["capacityBytes"], 131072);
        assert_eq!(bank("SRAM4")["usedBytes"], 768);
        assert_eq!(bank("AXI SRAM")["usedBytes"], 0);
    }

    #[test]
    fn gnu_regions_and_sparse_sections() {
        let map = "Memory Configuration\n\nName Origin Length Attributes
            ILM 0x0000 0x0100 wx
            DLM 0x0100 0x0100 w
            AXI_SRAM 0x0200 0x0100 wx
            NONCACHEABLE_RAM 0x0300 0x0100 wx
            FLASH 0x1000 0x0800 xr
            FLASH_APP 0x1800 0x0800 xr
            AHB_SRAM 0x2000 0x1000 w
            *default* 0x0000 0xffffffff";
        let ram = regions(map, &(0x1000..0x2000));
        assert_eq!(
            ram.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            ["ILM", "DLM", "AXI_SRAM", "NONCACHEABLE_RAM", "AHB_SRAM"]
        );
        let ranges = merge(vec![0x2fc0..0x3000, 0x2000..0x2100, 0x2200..0x2400]);
        let usage = row("a", ram[4].0, &ram[4].1, &ranges);
        assert_eq!(usage["usedBytes"], 832);
        assert_eq!(usage["spans"][2], json!({"offsetBytes":4032,"bytes":64}));
    }

    #[test]
    fn arm_execution_regions_exclude_flash_layers_and_load_addresses() {
        let map = "Load Region LR (Base: 0x1000, Size: 0x90, Max: 0x100)
            Execution Region ER_APP (Base: 0x1040, Size: 0x20, Max: 0xc0)
            Execution Region TCM (Exec base: 0x0, Load base: 0x1040, Size: 0x20, Max: 0x80)
            Execution Region RW_RAM (Base: 0x2000, Size: 0x10, Max: 0x100, ABSOLUTE)";
        assert_eq!(
            regions(map, &(0x1000..0x1100)),
            [("TCM", 0..128), ("RW_RAM", 0x2000..0x2100)]
        );
    }

    #[test]
    fn flash_unions_real_ranges_per_core_and_rejects_invalid_input() {
        let temp = tempfile::tempdir().unwrap();
        let mut manifest = json!({
            "images":[
                {"core":"a","bytes":128,"flashRanges":[{"address":120,"bytes":8},{"address":0,"bytes":4}]},
                {"core":"a","flashRanges":[{"address":2,"bytes":4}]},
                {"core":"b","flashRanges":[{"address":256,"bytes":8}]},
                {"core":"../c","flashRanges":[{"address":0,"bytes":1}]}
            ],
            "flashLayout":{"a":{"address":0,"maxBytes":128},"b":{"address":256,"maxBytes":128},"../c":{"address":0,"maxBytes":1}}
        });
        let rows = collect(temp.path(), &manifest);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["usedBytes"], 14);
        assert_eq!(
            rows[0]["spans"],
            json!([{"offsetBytes":0,"bytes":6},{"offsetBytes":120,"bytes":8}])
        );
        assert_eq!(rows[1]["usedBytes"], 8);
        manifest["images"][0]["flashRanges"][0]["bytes"] = json!(u64::MAX);
        manifest["images"][2]["flashRanges"][0]["address"] = json!(384);
        assert!(collect(temp.path(), &manifest).is_empty());
    }
}
