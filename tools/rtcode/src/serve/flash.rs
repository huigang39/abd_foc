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

pub(super) fn measure_compiled_layer_bytes(out_dir: &Path) -> Option<(u64, u64, u64)> {
    use object::{Object, ObjectSection};
    let build_dir = out_dir.join("build");
    let elf_path = ["rv32.elf", "cm7.elf", "firmware.elf"]
        .into_iter()
        .map(|f| build_dir.join(f))
        .find(|p| p.is_file())?;
    let bytes = std::fs::read(&elf_path).ok()?;
    let obj = object::File::parse(bytes.as_slice()).ok()?;

    let mut hw_bytes = 0u64;
    let mut algo_bytes = 0u64;
    let mut app_bytes = 0u64;

    for sec in obj.sections() {
        let is_alloc =
            matches!(sec.flags(), object::SectionFlags::Elf { sh_flags } if sh_flags & 2 != 0);
        let has_file_data = sec.file_range().is_some_and(|(_, sz)| sz > 0);
        if !is_alloc || !has_file_data {
            continue;
        }
        let name = sec.name().unwrap_or("");
        let sz = sec.size();
        if name == ".text_algo" || name.starts_with(".layer_algo") {
            algo_bytes += sz;
        } else if name == ".text_app" || name.starts_with(".layer_app") {
            app_bytes += sz;
        } else {
            hw_bytes += sz;
        }
    }

    if algo_bytes == 0 && app_bytes == 0 {
        for (layer, dst) in [
            ("hardware", &mut hw_bytes),
            ("algorithm", &mut algo_bytes),
            ("application", &mut app_bytes),
        ] {
            let l_dir = build_dir.join("layers").join(layer);
            if let Ok(rd) = std::fs::read_dir(&l_dir) {
                for ent in rd.flatten() {
                    let p = ent.path();
                    if p.extension().is_some_and(|e| e == "bin" || e == "a")
                        && let Ok(md) = ent.metadata()
                    {
                        *dst = md.len();
                    }
                }
            }
        }
    }

    (hw_bytes + algo_bytes + app_bytes > 0).then_some((hw_bytes, algo_bytes, app_bytes))
}

pub(super) fn build_flash_plan_view(
    out_dir: &Path,
    config: &Value,
    sector_range_mode: bool,
    sector_opts: &[Value],
) -> Value {
    let mem = &config["memory"];
    let banks = mem["layout"]["banks"].as_array();
    let placements = &mem["placements"];

    let mut total_kib = 0.0_f64;
    let mut sector_info_map: std::collections::HashMap<String, (f64, u64, String)> =
        std::collections::HashMap::new();
    if let Some(b_arr) = banks {
        let multi_bank = b_arr.len() > 1;
        for b in b_arr {
            let bid = b["id"].as_str().unwrap_or("flash");
            let bname = configuration::label(&b["name"]);
            let base_addr = b["baseAddress"].as_u64().unwrap_or(0);
            if let Some(secs) = b["sectors"].as_array() {
                for (idx, s) in secs.iter().enumerate() {
                    let sid = s["id"].as_str().unwrap_or("");
                    let sz_kb = s["sizeKiB"]
                        .as_f64()
                        .or_else(|| s["sizeBytes"].as_f64().map(|by| by / 1024.0))
                        .unwrap_or(4.0);
                    let addr = s["address"]
                        .as_u64()
                        .or_else(|| {
                            s["offsetKiB"]
                                .as_u64()
                                .map(|off| base_addr.saturating_add(off * 1024))
                        })
                        .unwrap_or(0);
                    let disp = if multi_bank {
                        format!("{bname} · 扇区 {idx}")
                    } else {
                        format!("扇区 {idx}")
                    };
                    total_kib += sz_kb;
                    sector_info_map.insert(format!("{bid}:{sid}"), (sz_kb, addr, disp));
                }
            }
        }
    }
    if total_kib <= 0.0 {
        total_kib = config["instances"]["hw-platform"]["parameters"]["flashKiB"]
            .as_f64()
            .unwrap_or(1024.0);
    }

    let compiled_sizes = measure_compiled_layer_bytes(out_dir);

    let region_defs = [
        ("hw", "硬件层", "固件", "#3B82F6", true),
        ("algo", "算法层", "固件", "#10B981", true),
        ("app", "应用层", "固件", "#8B5CF6", true),
        ("parameters", "参数区", "存储", "#F59E0B", false),
        ("motion-calibration", "校准区", "存储", "#EC4899", false),
        ("fault-records", "日志区", "存储", "#EF4444", false),
    ];

    let mut segments = Vec::new();
    let mut rows = Vec::new();
    let mut allocated_kib_sum = 0.0_f64;

    for (rk, title, kind_lbl, color, is_firmware) in region_defs {
        let p = if placements[rk].is_object() {
            &placements[rk]
        } else if rk == "hw" && placements["rv32"].is_object() {
            &placements["rv32"]
        } else if rk == "hw" && placements["cm7"].is_object() {
            &placements["cm7"]
        } else {
            &placements[rk]
        };

        let bank_id = p["bankId"]
            .as_str()
            .or_else(|| banks.and_then(|a| a.first()).and_then(|b| b["id"].as_str()))
            .unwrap_or("xpi0");
        let sids: Vec<&str> = p["sectorIds"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();

        let mut alloc_kib = 0.0_f64;
        for sid in &sids {
            alloc_kib += sector_info_map
                .get(&format!("{bank_id}:{sid}"))
                .map(|x| x.0)
                .unwrap_or(4.0);
        }
        allocated_kib_sum += alloc_kib;

        let first_val = sids
            .first()
            .map(|s| format!("{bank_id}:{s}"))
            .unwrap_or_default();
        let last_val = sids
            .last()
            .map(|s| format!("{bank_id}:{s}"))
            .unwrap_or_else(|| first_val.clone());
        let first_disp = sector_info_map
            .get(&first_val)
            .map(|x| x.2.clone())
            .unwrap_or_else(|| "-".into());
        let last_disp = sector_info_map
            .get(&last_val)
            .map(|x| x.2.clone())
            .unwrap_or_else(|| first_disp.clone());

        let used_kib_opt: Option<f64> = if is_firmware {
            compiled_sizes.map(|(hw_b, algo_b, app_b)| {
                let b = match rk {
                    "hw" => hw_b,
                    "algo" => algo_b,
                    "app" => app_b,
                    _ => 0,
                };
                b as f64 / 1024.0
            })
        } else if alloc_kib > 0.0 {
            Some(alloc_kib)
        } else {
            None
        };

        let usage_text = match (is_firmware, used_kib_opt) {
            (true, Some(u_kb)) if alloc_kib > 0.0 => {
                let pct = (u_kb / alloc_kib * 100.0).min(999.9);
                format!("{u_kb:.1} KB / {alloc_kib:.0} KB ({pct:.1}%)")
            }
            (true, Some(u_kb)) => format!("{u_kb:.1} KB"),
            (true, None) => "待编译".to_owned(),
            (false, _) if alloc_kib > 0.0 => format!("{alloc_kib:.0} KB 独占扇区"),
            (false, _) => "未分配".to_owned(),
        };

        if alloc_kib > 0.0 {
            let seg_detail = match (is_firmware, used_kib_opt) {
                (true, Some(u_kb)) => {
                    format!("{first_disp}..{last_disp} · 已用 {u_kb:.1} / {alloc_kib:.0} KB")
                }
                _ if first_disp == last_disp => format!("{first_disp} ({alloc_kib:.0} KB)"),
                _ => format!("{first_disp}..{last_disp} ({alloc_kib:.0} KB)"),
            };
            segments.push(json!({
                "title": title,
                "kib": alloc_kib,
                "color": color,
                "detail": seg_detail
            }));
        }

        let end_readonly = !is_firmware || !sector_range_mode;
        rows.push(json!({
            "region": rk,
            "title": title,
            "kindLabel": kind_lbl,
            "startSector": first_val,
            "endSector": last_val,
            "endReadonly": end_readonly,
            "endReadonlyText": if end_readonly { "单扇区".to_owned() } else { last_disp },
            "allocatedText": format!("{alloc_kib:.0} KB"),
            "usageText": usage_text
        }));
    }

    json!({
        "totalKib": total_kib,
        "freeKib": (total_kib - allocated_kib_sum).max(0.0),
        "segments": segments,
        "sectorOptions": sector_opts,
        "rows": rows
    })
}
