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

pub fn flash_usage(manifest: &Value) -> Option<FlashUsage> {
    if manifest["status"] != "built" || manifest["firmwareReady"] != true {
        return None;
    }
    let layout = &manifest["flashLayout"];
    let images = manifest["images"].as_array().filter(|v| !v.is_empty())?;
    layout.as_object()?;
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


