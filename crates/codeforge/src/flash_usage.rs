//! Flash address space consumed by a completed build, using that build's layout.
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashRegionUsage {
    pub id: String,
    pub used_bytes: u64,
    pub capacity_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashUsage {
    pub regions: Vec<FlashRegionUsage>,
    pub used_bytes: u64,
    pub capacity_bytes: u64,
}

fn bounds(region: &Value) -> Option<(u64, u64)> {
    let start = region["address"].as_u64()?;
    let bytes = region["maxBytes"].as_u64()?;
    (bytes > 0).then_some((start, start.checked_add(bytes)?))
}

/// Each independent linker region is occupied through its highest load address.
/// This includes its required headers/alignment, but excludes gaps between layers,
/// backup sectors, debug information and RAM-only sections. Incomplete old reports
/// return `None` instead of presenting an invented zero or current-project capacity.
pub fn flash_usage(manifest: &Value) -> Option<FlashUsage> {
    if manifest["status"] != "built" || manifest["firmwareReady"] != true {
        return None;
    }
    let layout = &manifest["flashLayout"];
    let images = manifest["images"].as_array().filter(|v| !v.is_empty())?;
    if layout.as_object()?.keys().any(|id| {
        !matches!(id.as_str(), "backup" | "layers")
            && !images.iter().any(|image| image["core"] == *id)
    }) {
        return None;
    }
    let mut regions = Vec::new();
    let mut occupied = Vec::new();
    for image in images {
        let core = image["core"].as_str()?;
        let core_bounds = bounds(&layout[core])?;
        if image["address"].as_u64()? != core_bounds.0 {
            return None;
        }
        let mut spans = Vec::new();
        if core == "cm7" && layout["layers"].is_object() {
            for (id, region) in layout["layers"].as_object()? {
                let (start, end) = bounds(region)?;
                if start < core_bounds.0 || end > core_bounds.1 {
                    return None;
                }
                spans.push((id.as_str(), start, end));
            }
        } else {
            spans.push((core, core_bounds.0, core_bounds.1));
        }
        if spans.is_empty() {
            return None;
        }
        spans.sort_by_key(|(_, start, _)| *start);
        let ranges: Vec<_> = if let Some(ranges) = image["flashRanges"].as_array() {
            ranges
                .iter()
                .map(|r| {
                    let start = r["address"].as_u64()?;
                    let bytes = r["bytes"].as_u64()?;
                    Some((start, start.checked_add(bytes)?))
                })
                .collect::<Option<_>>()?
        } else if spans.len() == 1 && spans[0].0 == core {
            vec![(
                core_bounds.0,
                core_bounds.0.checked_add(image["bytes"].as_u64()?)?,
            )]
        } else {
            return None;
        };
        let ranges: Vec<_> = ranges.into_iter().filter(|(a, b)| a < b).collect();
        if ranges.is_empty()
            || ranges
                .iter()
                .any(|(a, b)| !spans.iter().any(|(_, start, end)| a >= start && b <= end))
        {
            return None;
        }
        for (id, start, end) in spans {
            if occupied.iter().any(|&(a, b)| start < b && end > a) {
                return None;
            }
            occupied.push((start, end));
            let used_bytes = ranges
                .iter()
                .filter(|(a, b)| *a >= start && *b <= end)
                .map(|(_, b)| b - start)
                .max()
                .unwrap_or(0);
            regions.push(FlashRegionUsage {
                id: id.into(),
                used_bytes,
                capacity_bytes: end - start,
            });
        }
    }
    Some(FlashUsage {
        used_bytes: regions
            .iter()
            .try_fold(0u64, |n, r| n.checked_add(r.used_bytes))?,
        capacity_bytes: regions
            .iter()
            .try_fold(0u64, |n, r| n.checked_add(r.capacity_bytes))?,
        regions,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn layered() -> Value {
        json!({"status":"built","firmwareReady":true,
            "flashLayout":{
                "cm7":{"address":0x08000000u64,"maxBytes":786432},
                "cm4":{"address":0x08100000u64,"maxBytes":131072},
                "layers":{
                    "hardware":{"address":0x08000000u64,"maxBytes":131072},
                    "foc":{"address":0x08040000u64,"maxBytes":131072},
                    "app":{"address":0x080A0000u64,"maxBytes":131072}},
                "backup":{"parameters":{"address":0x08120000u64,"maxBytes":131072}}},
            "images":[
                {"core":"cm7","address":0x08000000u64,"bytes":663360,"flashRanges":[
                    {"address":0x08000000u64,"bytes":800},
                    {"address":0x08000500u64,"bytes":512},
                    {"address":0x08040000u64,"bytes":4096},
                    {"address":0x080A0000u64,"bytes":8000}]},
                {"core":"cm4","address":0x08100000u64,"bytes":1024,"flashRanges":[
                    {"address":0x08100000u64,"bytes":1024}]}]})
    }

    #[test]
    fn independent_regions_exclude_sparse_image_padding_and_backup_capacity() {
        let usage = flash_usage(&layered()).unwrap();
        assert_eq!(usage.used_bytes, 1792 + 4096 + 8000 + 1024);
        assert_eq!(usage.capacity_bytes, 4 * 131072);
        assert_eq!(
            usage
                .regions
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["hardware", "foc", "app", "cm4"]
        );
        assert_eq!(usage.regions[0].used_bytes, 1792);
    }

    #[test]
    fn single_core_uses_compiled_partition_and_includes_rom_header_space() {
        let mut report = json!({"status":"built","firmwareReady":true,
            "flashLayout":{"rv32":{"address":0x80000000u64,"maxBytes":524288}},
            "images":[{"core":"rv32","address":0x80000000u64,"bytes":67224}],
            "artifacts":[{"kind":"hex","size":1234567},{"kind":"elf","size":7654321}]});
        let usage = flash_usage(&report).unwrap();
        assert_eq!((usage.used_bytes, usage.capacity_bytes), (67224, 524288));
        report["images"][0]["bytes"] = json!(524289);
        assert!(flash_usage(&report).is_none());
    }

    #[test]
    fn incomplete_stale_or_overlapping_reports_do_not_produce_percentages() {
        for path in [
            "/status",
            "/firmwareReady",
            "/flashLayout/cm7/maxBytes",
            "/images/0/flashRanges",
        ] {
            let mut report = layered();
            *report.pointer_mut(path).unwrap() = Value::Null;
            assert!(flash_usage(&report).is_none(), "{path}");
        }
        let mut report = layered();
        report["flashLayout"]["layers"]["foc"]["address"] = json!(0x08010000u64);
        assert!(flash_usage(&report).is_none());
        let mut report = layered();
        report["images"][0]["flashRanges"][0]["address"] = json!(0x20000000u64);
        assert!(flash_usage(&report).is_none());
        let mut report = layered();
        report["images"].as_array_mut().unwrap().pop();
        assert!(flash_usage(&report).is_none());
    }
}
