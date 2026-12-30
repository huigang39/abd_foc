use super::*;

pub(super) fn ensure_layered_flash_placements(config: &mut Value) {
    let Some(banks) = config["memory"]["layout"]["banks"].as_array().cloned() else {
        return;
    };
    let Some(first_bank) = banks.first() else {
        return;
    };
    let bid = first_bank["id"].as_str().unwrap_or("xpi0");
    let sids: Vec<String> = first_bank["sectors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str().map(str::to_owned))
        .collect();
    if sids.len() < 6 {
        return;
    }
    if !config["memory"]["placements"].is_object() {
        config["memory"]["placements"] = json!({});
    }
    let n = sids.len();
    if !config["memory"]["placements"]["hw"].is_object() {
        if n >= 32 {
            let s_hw_end = (n * 3 / 8).clamp(4, n - 6);
            let s_algo_end = (n * 5 / 8).clamp(s_hw_end + 1, n - 5);
            let s_app_end = (n * 7 / 8).clamp(s_algo_end + 1, n - 4);
            config["memory"]["placements"]["hw"] = json!({
                "bankId": bid,
                "sectorIds": sids[0..s_hw_end].iter().map(|s| json!(s)).collect::<Vec<_>>()
            });
            config["memory"]["placements"]["algo"] = json!({
                "bankId": bid,
                "sectorIds": sids[s_hw_end..s_algo_end].iter().map(|s| json!(s)).collect::<Vec<_>>()
            });
            config["memory"]["placements"]["app"] = json!({
                "bankId": bid,
                "sectorIds": sids[s_algo_end..s_app_end].iter().map(|s| json!(s)).collect::<Vec<_>>()
            });
        } else {
            config["memory"]["placements"]["hw"] = json!({ "bankId": bid, "sectorIds": [sids[0]] });
            config["memory"]["placements"]["algo"] =
                json!({ "bankId": bid, "sectorIds": [sids[1]] });
            config["memory"]["placements"]["app"] =
                json!({ "bankId": bid, "sectorIds": [sids[2]] });
        }
    }
    let last_bank = banks.last().unwrap_or(first_bank);
    let l_bid = last_bank["id"].as_str().unwrap_or(bid);
    let l_sids: Vec<String> = last_bank["sectors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["id"].as_str().map(str::to_owned))
        .collect();
    if l_sids.len() >= 3 {
        let ln = l_sids.len();
        for (rk, off) in [
            ("parameters", ln - 3),
            ("motion-calibration", ln - 2),
            ("fault-records", ln - 1),
        ] {
            if !config["memory"]["placements"][rk].is_object() {
                config["memory"]["placements"][rk] =
                    json!({ "bankId": l_bid, "sectorIds": [l_sids[off]] });
            }
        }
    }
}

const REGIONS: [(&str, &str, &str, bool); 6] = [
    ("hw", "硬件层", "#3B82F6", true),
    ("algo", "算法层", "#10B981", true),
    ("app", "应用层", "#8B5CF6", true),
    ("parameters", "参数区", "#F59E0B", false),
    ("motion-calibration", "校准区", "#EC4899", false),
    ("fault-records", "日志区", "#EF4444", false),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner<'a> {
    Placement(usize),
    Core(&'a str),
    Bootloader,
    Reserved(&'a str),
    Conflict,
}

struct Sector<'a> {
    key: String,
    bank: &'a str,
    index: usize,
    address: u64,
    end: u64,
    owner: Option<Owner<'a>>,
}

impl<'a> Sector<'a> {
    fn claim(&mut self, owner: Owner<'a>) {
        self.owner = Some(match (self.owner, owner) {
            (None, _) | (Some(Owner::Reserved("保留区")), Owner::Reserved(_)) => owner,
            _ => Owner::Conflict,
        });
    }

    fn detail(&self, last: &Self) -> String {
        let bank = if self.bank.is_empty() {
            String::new()
        } else {
            format!("{} · ", self.bank)
        };
        if self.index == last.index {
            format!("{bank}扇区 {}", self.index)
        } else {
            format!("{bank}扇区 {}–{}", self.index, last.index)
        }
    }
}

fn kib_bytes(value: &Value) -> Option<u64> {
    let bytes = value.as_f64()? * 1024.0;
    (bytes >= 0.0 && bytes <= u32::MAX as f64 && bytes.fract() == 0.0).then_some(bytes as u64)
}

fn sectors(memory: &Value) -> Vec<Sector<'_>> {
    let banks = configuration::items(&memory["layout"]["banks"]);
    let mut sectors = Vec::new();
    for bank in banks {
        let id = configuration::string(&bank["id"]);
        let name = configuration::label(&bank["name"]);
        let base = bank["baseAddress"].as_u64();
        let mut cursor = base;
        for (index, sector) in configuration::items(&bank["sectors"]).iter().enumerate() {
            let offset = sector["offsetBytes"]
                .as_u64()
                .or_else(|| kib_bytes(&sector["offsetKiB"]));
            let address = sector["address"].as_u64().or_else(|| match offset {
                Some(offset) => base?.checked_add(offset),
                None => cursor,
            });
            let size = sector["sizeBytes"]
                .as_u64()
                .or_else(|| kib_bytes(&sector["sizeKiB"]));
            cursor = address.and_then(|a| a.checked_add(size.filter(|&s| s > 0)?));
            if let (Some(address), Some(end), Some(sid)) = (address, cursor, sector["id"].as_str())
            {
                sectors.push(Sector {
                    key: format!("{id}:{sid}"),
                    bank: if banks.len() == 1 {
                        ""
                    } else if name.is_empty() {
                        id
                    } else {
                        name
                    },
                    index,
                    address,
                    end,
                    owner: (sector["reserved"] == true).then_some(Owner::Reserved("保留区")),
                });
            }
        }
    }
    sectors.sort_unstable_by_key(|s| s.address);
    sectors
}

fn claim_range<'a>(sectors: &mut [Sector<'a>], range: &Value, owner: Owner<'a>) {
    let Some(start) = range["address"].as_u64() else {
        return;
    };
    let Some(end) = range["maxBytes"]
        .as_u64()
        .and_then(|n| start.checked_add(n))
    else {
        return;
    };
    for sector in sectors {
        if sector.address < end && start < sector.end {
            sector.claim(owner);
        }
    }
}

fn used_kib(usage: Option<&crate::FlashUsage>, key: &str, capacity: u64) -> Option<f64> {
    let region = usage?
        .regions
        .iter()
        .find(|r| r.id == key && r.capacity_bytes == capacity)?;
    Some(region.used_bytes as f64 / 1024.0)
}

fn used_layers(
    usage: Option<&crate::FlashUsage>,
    key: &str,
    capacity: u64,
) -> Option<crate::packaging::LayerBytes> {
    usage?
        .regions
        .iter()
        .find(|r| r.id == key && r.capacity_bytes == capacity)?
        .layers
}

fn flash_plan(
    config: &Value,
    manifest: &Value,
    sector_range_mode: bool,
    sector_opts: &[Value],
) -> Value {
    let memory = &config["memory"];
    let layered = memory["placementMode"] == "layers";
    let resolved = crate::generator::flash::resolve(config).ok();
    let layout = resolved.as_ref().unwrap_or(&Value::Null);
    let built = manifest["status"] == "built" && manifest["firmwareReady"] == true;
    let changed = resolved.as_ref() != Some(&manifest["flashLayout"]);
    let current = built && !changed;
    let has_ranges = configuration::items(&manifest["images"])
        .iter()
        .all(|image| image["flashRanges"].is_array());
    let usage = (current && has_ranges)
        .then(|| crate::flash_usage(manifest))
        .flatten();
    let mut sectors = sectors(memory);
    for area in configuration::items(&layout["preserved"]) {
        let name = area["name"].as_str().unwrap_or("外部保留");
        claim_range(&mut sectors, area, Owner::Reserved(name));
    }
    let deployment = deployment::inspect(config);
    let external = if resolved.is_none() {
        deployment::external_flash_ranges(config)
    } else {
        Default::default()
    };
    for (start, end, name) in &external {
        for sector in &mut sectors {
            if sector.address < u64::from(*end) && u64::from(*start) < sector.end {
                sector.claim(Owner::Reserved(name));
            }
        }
    }
    let primary = deployment.cores.iter().find(|core| core.primary);
    let base = primary.and_then(|core| layout[&core.id]["address"].as_u64());
    let image = configuration::items(&manifest["images"])
        .iter()
        .find(|image| {
            current
                && base.is_some()
                && image["address"].as_u64() == base
                && primary.is_some_and(|core| image["core"] == core.id)
        });
    let entry = image.and_then(|image| {
        image["entry"]
            .as_u64()
            .or_else(|| image["resetVector"].as_u64())
    });
    let expected_entry = base
        .filter(|_| crate::generator::hpm_board::is_target(config))
        .and_then(|start| {
            let offset = if deployment.boot == deployment::BootMode::Managed {
                crate::generator::hpm_board::MANAGED_APP_ENTRY_OFFSET
            } else {
                crate::generator::hpm_board::APP_ENTRY_OFFSET
            };
            start.checked_add(offset)
        });
    for core in deployment.cores.iter().filter(|c| !c.primary || !layered) {
        if deployment.is_core_managed(&core.id) {
            claim_range(&mut sectors, &layout[&core.id], Owner::Core(&core.id));
        }
    }

    let indexes: BTreeMap<_, _> = sectors
        .iter()
        .enumerate()
        .map(|(i, s)| (s.key.clone(), i))
        .collect();
    let selected = |placement: &Value| {
        let bank = configuration::string(&placement["bankId"]);
        configuration::items(&placement["sectorIds"])
            .iter()
            .filter_map(|sid| indexes.get(&format!("{bank}:{}", sid.as_str()?)).copied())
            .collect::<Vec<_>>()
    };
    if config["build"]["bootloader"]["enabled"] == true {
        for (key, placement) in config["build"]["bootloader"]["regions"]
            .as_object()
            .into_iter()
            .flatten()
        {
            for index in selected(placement) {
                sectors[index].claim(if key == "loader" {
                    Owner::Bootloader
                } else {
                    Owner::Reserved(key)
                });
            }
        }
    }
    let mut rows = Vec::new();
    let mut core_selections = Vec::new();
    if !layered {
        for core in &deployment.cores {
            if deployment.is_core_managed(&core.id) && memory["firmware"][&core.id].is_object() {
                let ids = selected(&memory["firmware"][&core.id]);
                if resolved.is_none() {
                    for &id in &ids {
                        sectors[id].claim(Owner::Core(&core.id));
                    }
                }
                core_selections.push((core.id.as_str(), ids));
            }
        }
    }
    let mut selections = Vec::new();
    for (index, &(key, _, _, firmware)) in REGIONS.iter().enumerate() {
        if firmware && !layered {
            continue;
        }
        let placement = &memory["placements"][key];
        let ids = selected(placement);
        for &id in &ids {
            sectors[id].claim(Owner::Placement(index));
        }
        selections.push((index, ids));
    }
    for (core_id, ids) in core_selections {
        let count = configuration::items(&memory["firmware"][core_id]["sectorIds"]).len();
        let first = ids.first().map(|&i| &sectors[i]);
        let last = ids.last().map(|&i| &sectors[i]);
        let bytes: u64 = ids
            .iter()
            .map(|&i| sectors[i].end - sectors[i].address)
            .sum();
        let kib = bytes as f64 / 1024.0;
        let title = if deployment.cores.len() == 1 {
            "应用固件".to_owned()
        } else {
            format!("{} 固件", core_id.to_uppercase())
        };
        let usage_text = if count == 0 {
            "未分配".to_owned()
        } else if count != ids.len() {
            "扇区无效".to_owned()
        } else if ids
            .iter()
            .any(|&i| sectors[i].owner == Some(Owner::Conflict))
        {
            "分区重叠".to_owned()
        } else if let Some(used) = used_kib(usage.as_ref(), core_id, bytes) {
            format!("{used:.1} KiB ({:.1}%)", used / kib * 100.0)
        } else if manifest["status"] != "built" || manifest["firmwareReady"] != true {
            "待编译".to_owned()
        } else if changed {
            "分区已变更".to_owned()
        } else {
            "用量未知".to_owned()
        };
        rows.push(json!({
            "region": core_id, "title": title,
            "addressText": first.map(|sector|format!("0x{:08X}",sector.address)).unwrap_or_else(||"—".into()),
            "startSector": first.map_or("", |s| s.key.as_str()),
            "endSector": last.map_or("", |s| s.key.as_str()),
            "endReadonly": !sector_range_mode,
            "allocatedText": format!("{kib} KiB"),
            "usageText": usage_text
        }));
    }
    for (index, ids) in selections {
        let (key, title, _, firmware) = REGIONS[index];
        let count = configuration::items(&memory["placements"][key]["sectorIds"]).len();
        let first = ids.first().map(|&i| &sectors[i]);
        let last = ids.last().map(|&i| &sectors[i]);
        let bytes: u64 = ids
            .iter()
            .map(|&i| sectors[i].end - sectors[i].address)
            .sum();
        let kib = bytes as f64 / 1024.0;
        let usage_text = if count == 0 {
            "未分配".to_owned()
        } else if count != ids.len() {
            "扇区无效".to_owned()
        } else if ids
            .iter()
            .any(|&i| sectors[i].owner == Some(Owner::Conflict))
        {
            "分区重叠".to_owned()
        } else if !firmware {
            "已预留".to_owned()
        } else if let Some(used) = used_kib(usage.as_ref(), key, bytes) {
            format!("{used:.1} KiB ({:.1}%)", used / kib * 100.0)
        } else if manifest["status"] != "built" || manifest["firmwareReady"] != true {
            "待编译".to_owned()
        } else if changed {
            "分区已变更".to_owned()
        } else {
            "用量未知".to_owned()
        };
        rows.push(json!({
            "region": key, "title": title,
            "addressText": first.map(|sector|format!("0x{:08X}",sector.address)).unwrap_or_else(||"—".into()),
            "startSector": first.map_or("", |s| s.key.as_str()),
            "endSector": last.map_or("", |s| s.key.as_str()),
            "endReadonly": !sector_range_mode,
            "allocatedText": format!("{kib} KiB"),
            "usageText": usage_text
        }));
    }

    let mut segments = Vec::new();
    let mut offset = 0;
    let mut free = 0;
    for span in sectors.chunk_by(|a, b| {
        a.owner == b.owner && a.bank == b.bank && a.end == b.address && a.index + 1 == b.index
    }) {
        let first = &span[0];
        let last = &span[span.len() - 1];
        let bytes = last.end - first.address;
        if let Some(owner) = first.owner {
            let (key, title, color, firmware) = match owner {
                Owner::Placement(i) => REGIONS[i],
                Owner::Core(id) => (id, id, "#0EA5E9", true),
                Owner::Bootloader => ("loader", "引导程序", "#6366F1", true),
                Owner::Reserved(name) => {
                    let color = match name {
                        "journal-a" => "#06B6D4",
                        "journal-b" => "#0891B2",
                        "package-a" => "#14B8A6",
                        "package-b" => "#0D9488",
                        _ => "#64748B",
                    };
                    ("", name, color, false)
                }
                Owner::Conflict => ("", "分区重叠", "#DC2626", false),
            };
            let used = if firmware {
                used_kib(usage.as_ref(), key, bytes)
            } else {
                None
            };
            let status = match owner {
                Owner::Conflict => "冲突",
                _ if !firmware => "预留",
                _ if used.is_some() => "已编译",
                _ if !built => "待编译",
                _ if changed => "分区已变更",
                _ => "用量未知",
            };
            let label = match owner {
                Owner::Core(_) if deployment.cores.len() == 1 => "应用固件".to_owned(),
                Owner::Core(id) => format!("{} 固件", id.to_uppercase()),
                _ => match title {
                    "external Bootloader" | "外部 Bootloader" | "Bootloader" => "引导区",
                    "external CM4" => "外部 CM4",
                    "journal-a" => "升级日志 A",
                    "journal-b" => "升级日志 B",
                    "package-a" => "升级包 A",
                    "package-b" => "升级包 B",
                    _ => title,
                }
                .to_owned(),
            };
            let mut seg = json!({
                "region": key, "address": first.address, "capacityBytes": bytes,
                "title": title, "label": label, "color": color, "status": status, "isFirmware": firmware,
                "conflict": owner == Owner::Conflict,
                "detail": first.detail(last), "kib": bytes as f64 / 1024.0,
                "offsetKib": offset as f64 / 1024.0, "usedKib": used
            });
            if matches!(owner, Owner::Core(_))
                && let Some(layers) = used_layers(usage.as_ref(), key, bytes)
            {
                seg["layers"] = json!([
                    {"region": "hw", "label": "硬件层", "color": "#3B82F6", "usedKib": layers.hw as f64 / 1024.0},
                    {"region": "algo", "label": "算法层", "color": "#10B981", "usedKib": layers.algo as f64 / 1024.0},
                    {"region": "app", "label": "应用层", "color": "#8B5CF6", "usedKib": layers.app as f64 / 1024.0},
                ]);
            }
            segments.push(seg);
        } else {
            free += bytes;
        }
        offset += bytes;
    }
    let notice = if segments.iter().any(|s| s["conflict"] == true) {
        None
    } else if resolved.is_none() {
        Some("分区无效")
    } else if built && changed && layout["cm7"]["bootVectorAddress"].is_number() {
        Some("启动布局已变更, 需重新编译. 烧录前请备份设备数据")
    } else if built && changed {
        Some("分区已变更, 需重新编译")
    } else {
        None
    };
    let ram_regions = if current {
        configuration::items(&manifest["memoryRegions"])
            .iter()
            .filter(|region| region["name"] != "FLASH")
            .cloned()
            .collect()
    } else {
        crate::packaging::planned_ram(configuration::string(&config["target"]["mcu"]))
    };
    json!({
        "notice": notice,
        "totalKib": offset as f64 / 1024.0,
        "imageBase": base,
        "bootVectorAddress": layout["cm7"]["bootVectorAddress"],
        "entry": entry,
        "expectedEntry": expected_entry,
        "layoutChanged": built && changed,
        "valid": resolved.is_some(),
        "freeKib": free as f64 / 1024.0,
        "segments": segments,
        "sectorOptions": sector_opts,
        "rows": rows,
        "ramRegions": ram_regions
    })
}

pub(super) fn build_flash_plan_view(
    out_dir: &Path,
    config: &Value,
    sector_range_mode: bool,
    sector_opts: &[Value],
) -> Value {
    let mut manifest = std::fs::read(out_dir.join("build/manifest.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(Value::Null);
    crate::packaging::populate_manifest_layers(out_dir, &mut manifest);
    flash_plan(config, &manifest, sector_range_mode, sector_opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(mcu: &str) -> Value {
        let def = configuration::mcu_definition(mcu);
        let memory = &def["memory"];
        json!({"target":{"mcu":mcu, "board":memory["layout"]["board"]}, "memory":memory})
    }

    fn neo() -> (Value, Value) {
        let mut config = project("STM32H745");
        config["build"] =
            json!({"deployment":{"boot":"external","cores":{"cm4":{"ownership":"external"}}}});
        for ((key, _, _, _), index) in REGIONS.iter().zip([4, 5, 6, 1, 2, 3]) {
            config["memory"]["placements"][*key] = json!({
                "bankId":"internal-flash-1", "sectorIds":[format!("bank1-sector{index}")]
            });
        }
        let layout = crate::generator::flash::resolve(&config).unwrap();
        let manifest = json!({
            "status":"built", "firmwareReady":true, "flashLayout":layout,
            "memoryRegions":[
                {"name":"ITCM","usedBytes":33632,"capacityBytes":65536},
                {"name":"FLASH","usedBytes":244164,"capacityBytes":393216}
            ],
            "images":[{"core":"cm7","address":134742016,"bytes":391440,"flashRanges":[
                {"address":134742016,"bytes":74432},
                {"address":134873088,"bytes":6808},
                {"address":134879896,"bytes":33632},
                {"address":135004160,"bytes":129268},
                {"address":135133432,"bytes":24}
            ]}]
        });
        (config, manifest)
    }

    #[test]
    fn external_boot_excludes_the_loader_and_never_reports_a_stale_entry() {
        let mut config = project("HPM5E3Y");
        let mut manifest = json!({
            "status":"built", "firmwareReady":true,
            "flashLayout":crate::generator::flash::resolve(&config).unwrap(),
            "images":[{"core":"rv32","address":0x8000_0000u64,"entry":0x8000_3000u64}]
        });
        config["build"] =
            json!({"deployment":{"boot":"external","cores":{"rv32":{"ownership":"managed"}}}});
        deployment::set_primary_entry_choice(&mut config, "xpi0:s8").unwrap();
        let stale = flash_plan(&config, &manifest, true, &[]);
        assert_eq!(stale["layoutChanged"], true);
        assert_eq!(stale["imageBase"], 0x8000_8000u64);
        assert_eq!(stale["expectedEntry"], 0x8000_b000u64);
        assert!(stale["entry"].is_null());
        assert_eq!(stale["segments"][0]["kib"], 32.0);
        assert_eq!(stale["segments"][0]["detail"], "扇区 0–7");
        assert_eq!(stale["freeKib"], 0.0);
        assert_eq!(stale["rows"][0]["addressText"], "0x80008000");
        manifest["flashLayout"] = crate::generator::flash::resolve(&config).unwrap();
        manifest["images"][0]["address"] = json!(0x8000_8000u64);
        manifest["images"][0]["entry"] = json!(0x8000_b000u64);
        let built = flash_plan(&config, &manifest, true, &[]);
        assert_eq!(built["layoutChanged"], false);
        assert_eq!(built["entry"], 0x8000_b000u64);
        config["memory"]["placements"]["parameters"]["sectorIds"] = json!(["s3"]);
        let invalid = flash_plan(&config, &manifest, true, &[]);
        assert_eq!(invalid["valid"], false);
        assert_eq!(invalid["rows"][3]["usageText"], "分区重叠");
        assert!(invalid["entry"].is_null());
    }

    #[test]
    fn neo_accounts_for_external_cores_and_uses_flash_load_addresses() {
        let (config, manifest) = neo();
        let temp = tempfile::tempdir().unwrap();
        let build = temp.path().join("build");
        std::fs::create_dir(&build).unwrap();
        std::fs::write(build.join("manifest.json"), manifest.to_string()).unwrap();
        let plan = build_flash_plan_view(temp.path(), &config, false, &[]);
        assert_eq!(plan["ramRegions"], json!([manifest["memoryRegions"][0]]));
        assert!(plan.get("flashRegions").is_none());
        assert_eq!(plan["totalKib"], 2048.0);
        assert_eq!(plan["freeKib"], 128.0);
        assert_eq!(configuration::items(&plan["rows"]).len(), 6);
        let segments = configuration::items(&plan["segments"]);
        assert_eq!(segments.len(), 8);
        assert_eq!(segments[0]["title"], "external Bootloader");
        assert_eq!(segments[1]["region"], "parameters");
        assert_eq!(segments[1]["address"], 0x0802_0000);
        assert_eq!(segments[1]["capacityBytes"], 131072);
        assert_eq!(segments[2]["region"], "motion-calibration");
        assert_eq!(segments[3]["region"], "fault-records");
        assert_eq!(segments[4]["detail"], "Bank 1 · 扇区 4");
        assert_eq!(segments[7]["detail"], "Bank 2 · 扇区 0–7");
        assert_eq!(segments[7]["offsetKib"], 1024.0);
        for (segment, bytes) in segments[4..7].iter().zip([74432, 40440, 129296]) {
            assert_eq!(segment["usedKib"], bytes as f64 / 1024.0);
            assert_eq!(segment["isFirmware"], true);
        }
        for segment in segments.iter().filter(|s| s["isFirmware"] == false) {
            assert_eq!(segment.get("usedKib"), Some(&Value::Null));
        }
    }

    #[test]
    fn invalid_or_stale_ranges_never_supply_usage() {
        let (mut config, mut manifest) = neo();
        let no_usage = |plan: Value| {
            assert!(
                configuration::items(&plan["segments"])
                    .iter()
                    .all(|s| s["usedKib"].is_null())
            );
        };
        let temp = tempfile::tempdir().unwrap();
        no_usage(build_flash_plan_view(temp.path(), &config, false, &[]));
        let ranges = manifest["images"][0]["flashRanges"].take();
        no_usage(flash_plan(&config, &manifest, false, &[]));
        manifest["images"][0]["flashRanges"] = ranges;
        config["memory"]["placements"]["app"]["sectorIds"] = json!(["bank1-sector7"]);
        no_usage(flash_plan(&config, &manifest, false, &[]));
        config["memory"]["placements"]["app"]["sectorIds"] = json!(["bank1-sector5"]);
        let plan = flash_plan(&config, &manifest, false, &[]);
        assert_eq!(plan["freeKib"], 256.0);
        assert_eq!(plan["rows"][1]["usageText"], "分区重叠");
        assert_eq!(plan["rows"][2]["usageText"], "分区重叠");
        no_usage(plan);
    }

    #[test]
    fn unbuilt_neo_uses_mcu_ram_and_current_partitions_until_a_matching_build() {
        let (mut config, manifest) = neo();
        for ((key, _, _, _), indices) in
            REGIONS
                .iter()
                .zip([vec![1], vec![2], vec![3, 4], vec![5], vec![6], vec![7]])
        {
            config["memory"]["placements"][*key]["sectorIds"] = json!(
                indices
                    .iter()
                    .map(|n| format!("bank1-sector{n}"))
                    .collect::<Vec<_>>()
            );
        }
        for report in [
            Value::Null,
            json!({"status":"built","firmwareReady":false}),
            manifest,
        ] {
            let plan = flash_plan(&config, &report, true, &[]);
            let ram = configuration::items(&plan["ramRegions"]);
            assert_eq!(ram.len(), 8);
            assert_eq!(ram[0]["name"], "ITCM");
            assert_eq!(ram[0]["capacityBytes"], 65536);
            assert_eq!(ram[1]["capacityBytes"], 131072);
            assert!(
                ram.iter()
                    .all(|r| r["usedBytes"] == 0 && r["status"] == "待编译")
            );
            let layers: Vec<_> = configuration::items(&plan["segments"])
                .iter()
                .filter(|s| s["isFirmware"] == true)
                .collect();
            assert_eq!(layers.len(), 3);
            assert_eq!(layers[2]["kib"], 256.0);
            assert!(layers.iter().all(|s| s["usedKib"].is_null()
                && matches!(s["status"].as_str(), Some("待编译" | "分区已变更"))));
        }
    }

    #[test]
    fn unbuilt_layouts_show_sector_ranges_and_exclude_reserved_capacity() {
        let hpm = flash_plan(&project("HPM5E3Y"), &Value::Null, true, &[]);
        assert_eq!(hpm["segments"][0]["detail"], "扇区 0–95");
        assert_eq!(hpm["segments"][1]["offsetKib"], 384.0);
        assert_eq!(hpm["segments"][3]["offsetKib"], 1012.0);
        assert_eq!(hpm["segments"][3]["address"], 0x800f_d000u32);
        assert_eq!(hpm["segments"][3]["capacityBytes"], 4096);
        assert_eq!(hpm["freeKib"], 116.0);
        assert_eq!(configuration::items(&hpm["ramRegions"]).len(), 4);
        assert_eq!(hpm["ramRegions"][2]["capacityBytes"], 262144);
        assert!(hpm.get("flashRegions").is_none());
        let psc = flash_plan(&project("PSC3M5"), &Value::Null, true, &[]);
        assert_eq!(configuration::items(&psc["ramRegions"]).len(), 2);
        assert_eq!(psc["ramRegions"][1]["capacityBytes"], 2048);
        assert_eq!(psc["segments"][0]["kib"], 224.0);
        assert_eq!(psc["segments"][1]["kib"], 32.0);
        assert_eq!(psc["freeKib"], 0.0);
    }

    #[test]
    fn managed_hpm_bootloader_reports_loader_and_app_usage_with_localized_labels() {
        let mut config = project("HPM5E3Y");
        deployment::set_boot_mode(&mut config, deployment::BootMode::Managed).unwrap();
        let layout = crate::generator::flash::resolve(&config).unwrap();
        let manifest = json!({
            "status": "built",
            "firmwareReady": true,
            "flashLayout": layout,
            "artifacts": [
                {"kind": "bootloader-bin", "core": "rv32", "loadAddress": 0x8000_0000u64, "size": 23176u64}
            ],
            "images": [
                {
                    "core": "rv32",
                    "address": 0x8000_d000u64,
                    "bytes": 312384u64,
                    "entry": 0x8000_d100u64,
                    "flashRanges": [{"address": 0x8000_d000u64, "bytes": 312384u64}],
                    "layerBreakdown": {"hw": 72384u64, "algo": 96000u64, "app": 144000u64}
                }
            ]
        });
        let plan = flash_plan(&config, &manifest, true, &[]);
        let segments = configuration::items(&plan["segments"]);
        let by_label = |lbl: &str| {
            segments
                .iter()
                .find(|s| s["label"].as_str() == Some(lbl))
                .unwrap_or_else(|| panic!("missing segment {lbl}: {segments:?}"))
        };
        assert_eq!(by_label("引导程序")["isFirmware"], true);
        assert_eq!(by_label("引导程序")["usedKib"], 23176.0 / 1024.0);
        assert_eq!(by_label("应用固件")["isFirmware"], true);
        assert_eq!(by_label("应用固件")["usedKib"], 312384.0 / 1024.0);
        let app_layers = configuration::items(&by_label("应用固件")["layers"]);
        assert_eq!(app_layers.len(), 3);
        assert_eq!(app_layers[0]["label"], "硬件层");
        assert_eq!(app_layers[0]["usedKib"], 72384.0 / 1024.0);
        assert_eq!(app_layers[1]["label"], "算法层");
        assert_eq!(app_layers[1]["usedKib"], 96000.0 / 1024.0);
        assert_eq!(app_layers[2]["label"], "应用层");
        assert_eq!(app_layers[2]["usedKib"], 144000.0 / 1024.0);
        assert_eq!(by_label("升级日志 A")["kib"], 4.0);
        assert_eq!(by_label("升级日志 B")["kib"], 4.0);
        assert_eq!(by_label("升级包 A")["kib"], 324.0);
        assert_eq!(by_label("升级包 B")["kib"], 324.0);
    }
}
