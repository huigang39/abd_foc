use super::{array, text};
use serde_json::{Value, json};
use std::collections::HashSet;

const SECTOR: u64 = 128 * 1024;
const BANK: u64 = 1024 * 1024;
const BASE: u64 = 0x08000000;

fn span(project: &Value, placement: &Value, label: &str) -> Result<(u64, u64), String> {
    let bank = array(&project["memory"]["layout"]["banks"])
        .iter()
        .find(|bank| bank["id"] == placement["bankId"])
        .ok_or_else(|| format!("{label}：请选择 Flash 和连续扇区。"))?;
    let base = bank["baseAddress"].as_u64().ok_or("Flash 起始地址无效。")?;
    if ![BASE, BASE + BANK].contains(&base) || bank["sizeKiB"].as_f64() != Some(1024.0) {
        return Err("当前 STM32H745IIK6 适配仅支持两个 1024 KiB 内部 Flash Bank。".into());
    }
    let mut selected = Vec::new();
    let mut ids = HashSet::new();
    for id in array(&placement["sectorIds"]) {
        if !ids.insert(text(id)) {
            return Err(format!("{label}：扇区重复。"));
        }
        let sector = array(&bank["sectors"])
            .iter()
            .find(|sector| sector["id"] == *id)
            .ok_or_else(|| format!("{label}：扇区不存在。"))?;
        let offset = sector["offsetKiB"]
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0 && *n <= 896.0 && *n % 128.0 == 0.0)
            .ok_or("内部 Flash 必须使用实际的 128 KiB 擦除扇区。")? as u64
            * 1024;
        if sector["sizeKiB"].as_f64() != Some(128.0) || sector["reserved"] != false {
            return Err(format!("{label}：所选扇区被保留或不符合实际擦除大小。"));
        }
        selected.push(base + offset);
    }
    selected.sort_unstable();
    if selected.is_empty() || selected.windows(2).any(|pair| pair[1] != pair[0] + SECTOR) {
        return Err(format!("{label}：请选择一组连续且不重复的完整扇区。"));
    }
    Ok((selected[0], selected.len() as u64 * SECTOR))
}

pub fn resolve(project: &Value) -> Result<Value, String> {
    if super::hpm_board::is_target(project) {
        return super::hpm_board::flash(project);
    }
    let memory = &project["memory"];
    let layered = memory["placementMode"] == "layers";
    let custom = !layered && memory.get("firmware").is_some();
    if (custom || layered)
        && (text(&memory["layout"]["mcu"]) != text(&project["target"]["mcu"])
            || text(&memory["layout"]["board"]) != text(&project["target"]["board"]))
    {
        return Err("Flash 扇区表与当前 MCU / 板卡不一致。".into());
    }
    if custom
        && memory["firmware"].as_object().is_none_or(|cores| {
            cores.len() != 2 || !cores.contains_key("cm7") || !cores.contains_key("cm4")
        })
    {
        return Err("当前目标需分别配置 Cortex-M7 与 Cortex-M4 固件扇区。".into());
    }
    let mut result = json!({"backup": {}});
    let mut occupied = Vec::new();
    let mut layer_end = BASE;
    if layered {
        result["layers"] = json!({});
        let mut ranges = Vec::new();
        for (id, label) in [
            ("hardware", "硬件层固件"),
            ("foc", "算法层固件"),
            ("app", "应用层固件"),
        ] {
            let p = &memory["placements"][id];
            if array(&p["sectorIds"]).len() != 1 {
                return Err(format!("{label}请选择一个扇区。"));
            }
            let (address, bytes) = span(project, p, label)?;
            if array(&memory["layout"]["banks"])
                .iter()
                .find(|bank| bank["id"] == p["bankId"])
                .is_none_or(|bank| bank["executable"] != true)
            {
                return Err(format!("{label}需要可执行 Flash。"));
            }
            if id == "hardware" && address != BASE {
                return Err("硬件层固件必须包含当前板卡的启动扇区。".into());
            }
            ranges.push((address, address + bytes));
            layer_end = layer_end.max(address + bytes);
            result["layers"][id] = json!({"address":address,"maxBytes":bytes});
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|p| p[0].1 > p[1].0) {
            return Err("各固件层必须使用不同扇区。".into());
        }
    }
    for (core, boot, default_bytes) in [("cm7", BASE, BANK), ("cm4", BASE + BANK, SECTOR)] {
        let (address, bytes) = if layered && core == "cm7" {
            (BASE, layer_end - BASE)
        } else if custom {
            let p = &memory["firmware"][core];
            let bank = array(&memory["layout"]["banks"])
                .iter()
                .find(|bank| bank["id"] == p["bankId"]);
            if bank.is_some_and(|bank| bank["executable"] != true) {
                return Err(format!("{core} 固件不能放在不可执行的 Flash。"));
            }
            span(project, p, core)?
        } else {
            (boot, default_bytes)
        };
        if address != boot {
            return Err(format!(
                "{core} 固件必须从启动地址 0x{boot:08X} 开始选择连续扇区。"
            ));
        }
        occupied.push((address, address + bytes, core.to_owned()));
        result[core] = json!({"address":address,"maxBytes":bytes});
    }
    for (id, param) in [
        ("parameters", "parametersKiB"),
        ("motion-calibration", "motionCalibrationKiB"),
        ("fault-records", "runtimeRecordsKiB"),
    ] {
        let p = &memory["placements"][id];
        if text(&p["bankId"]).is_empty() && array(&p["sectorIds"]).is_empty() {
            continue;
        }
        let (address, bytes) = span(project, p, id)?;
        if project["instances"]["app-params"]["parameters"][param]
            .as_f64()
            .is_some_and(|n| n * 1024.0 > bytes as f64)
        {
            return Err(format!("{id} 备份分区容量不足。"));
        }
        if bytes != SECTOR {
            return Err(format!("{id} 请选择一个完整擦除扇区。"));
        }
        occupied.push((address, address + bytes, id.to_owned()));
        result["backup"][id] = json!({"address":address,"maxBytes":bytes});
    }
    occupied.sort_by_key(|range| range.0);
    for pair in occupied.windows(2) {
        if pair[0].1 > pair[1].0 {
            return Err(format!(
                "{} 与 {} 的 Flash 分区重叠。",
                pair[0].2, pair[1].2
            ));
        }
    }
    Ok(result)
}

pub fn linker(source: &str, extension: &str, core: &str, layout: &Value) -> Result<String, String> {
    let address = layout[core]["address"].as_u64().ok_or("缺少固件地址。")?;
    let size = layout[core]["maxBytes"].as_u64().ok_or("缺少固件容量。")?;
    let pattern = if extension == "ld" {
        r"FLASH \(rx\) : ORIGIN = [^,\r\n]+, LENGTH = [^\r\n]+"
    } else {
        r"(?m)^(\s*)(LR_FLASH|ER_FLASH) 0x[0-9A-Fa-f]+ 0x[0-9A-Fa-f]+ \{"
    };
    let regex = regex::Regex::new(pattern).unwrap();
    let expected = if extension == "ld" { 1 } else { 2 };
    if regex.find_iter(source).count() != expected {
        return Err("链接模板 Flash 区域与生成器不一致。".into());
    }
    let mut output = if extension == "ld" {
        regex
            .replace(
                source,
                format!("FLASH (rx) : ORIGIN = 0x{address:08X}, LENGTH = 0x{size:X}"),
            )
            .into_owned()
    } else {
        regex
            .replace_all(source, |caps: &regex::Captures| {
                format!("{}{} 0x{address:08X} 0x{size:08X} {{", &caps[1], &caps[2])
            })
            .into_owned()
    };
    if core == "cm7" && layout.get("layers").is_some() {
        let layers = &layout["layers"];
        let hw = layers["hardware"]["maxBytes"]
            .as_u64()
            .ok_or("缺少硬件层扇区容量。")?;
        let mut regions = String::new();
        let mut sections = String::new();
        for (id, name) in [("foc", "FOC"), ("app", "APP")] {
            let base = layers[id]["address"].as_u64().ok_or("缺少固件层地址。")?;
            let bytes = layers[id]["maxBytes"].as_u64().ok_or("缺少固件层容量。")?;
            if extension == "ld" {
                regions.push_str(&format!(
                    "  FLASH_{name} (rx) : ORIGIN = 0x{base:08X}, LENGTH = 0x{bytes:X}\n"
                ));
                sections.push_str(&format!("  .text_{id} : {{ . = ALIGN(4); *cm7_module_*_{id}_*.o (.text .text.* .rodata .rodata.*) . = ALIGN(4); }} > FLASH_{name}\n"));
            } else {
                sections.push_str(&format!("  ER_{name} 0x{base:08X} FIXED 0x{bytes:08X} {{ *cm7_module_*_{id}_*.o (+RO) }}\n"));
            }
        }
        if extension == "ld" {
            output = output.replace(
                &format!("FLASH (rx) : ORIGIN = 0x{address:08X}, LENGTH = 0x{size:X}"),
                &format!("FLASH (rx) : ORIGIN = 0x{address:08X}, LENGTH = 0x{hw:X}"),
            );
            output = output.replace("  DTCM (xrw)", &format!("{regions}  DTCM (xrw)"));
            output = output.replace("  .text :", &format!("{sections}  .text :"));
        } else {
            output = output.replace(
                &format!("ER_FLASH 0x{address:08X} 0x{size:08X}"),
                &format!("ER_FLASH 0x{address:08X} 0x{hw:08X}"),
            );
            output = output.replace("  RW_IDENTITY", &format!("{sections}  RW_IDENTITY"));
        }
    }
    Ok(output)
}

pub fn arm_lto_linker(source: &str) -> String {
    let mut output = source.to_owned();
    for id in ["foc", "app"] {
        output = output.replace(
            &format!("*cm7_module_*_{id}_*.o (+RO)"),
            &format!("*(.abd_{id}_text) *(.abd_{id}_rodata)"),
        );
    }
    output
}
pub fn header(layout: &Value) -> String {
    let mut result = "#ifndef FLASH_LAYOUT_H\n#define FLASH_LAYOUT_H\n".to_owned();
    for (name, value) in [
        ("RV32", &layout["rv32"]),
        ("CM7", &layout["cm7"]),
        ("CM4", &layout["cm4"]),
        ("PARAMETERS", &layout["backup"]["parameters"]),
        ("CALIBRATION", &layout["backup"]["motion-calibration"]),
        ("LOG", &layout["backup"]["fault-records"]),
    ] {
        let address = value["address"].as_u64().unwrap_or(0);
        let bytes = value["maxBytes"].as_u64().unwrap_or(0);
        result.push_str(&format!(
            "#define FLASH_{name}_ADDRESS 0x{address:08X}u\n#define FLASH_{name}_BYTES {bytes}u\n"
        ));
    }
    for id in ["hardware", "foc", "app"] {
        if let Some(layer) = layout["layers"].get(id) {
            let name = id.to_uppercase();
            let address = layer["address"].as_u64().unwrap();
            let bytes = layer["maxBytes"].as_u64().unwrap();
            result.push_str(&format!("#define FLASH_LAYER_{name}_ADDRESS 0x{address:08X}u\n#define FLASH_LAYER_{name}_BYTES {bytes}u\n"));
        }
    }
    result.push_str("#endif\n");
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    fn project() -> Value {
        let mut p: Value = crate::example_document();
        p["memory"].as_object_mut().unwrap().remove("placementMode");
        p["memory"].as_object_mut().unwrap().remove("ram");
        for placement in p["memory"]["placements"]
            .as_object_mut()
            .unwrap()
            .values_mut()
        {
            *placement = json!({"bankId":"", "sectorIds":[], "budgetKiB":null});
        }
        p["instances"]["app-params"]["parameters"]["commitStrategy"] = "unselected".into();
        let banks = (0..2).map(|b| json!({"id":format!("bank{b}"),"name":format!("Bank {}",b+1),"baseAddress":BASE+b*BANK,"sizeKiB":1024,"executable":true,"sectors":(0..8).map(|s|json!({"id":format!("s{s}"),"name":format!("扇区 {s}"),"offsetKiB":s*128,"sizeKiB":128,"reserved":false})).collect::<Vec<_>>()})).collect::<Vec<_>>();
        p["memory"]["layout"] = json!({"mcu":"STM32H745IIK6","board":"NEO","banks":banks});
        p["memory"]["firmware"] = json!({"cm7":{"bankId":"bank0","sectorIds":["s0","s1"],"budgetKiB":null},"cm4":{"bankId":"bank1","sectorIds":["s0"],"budgetKiB":null}});
        p["memory"]["placements"]["parameters"] =
            json!({"bankId":"bank0","sectorIds":["s2"],"budgetKiB":null});
        p
    }
    #[test]
    fn selected_ranges_flow_through_the_actual_source_generator_and_both_linkers() {
        let p = project();
        let layout = resolve(&p).unwrap();
        assert_eq!(layout["cm7"]["maxBytes"], 262144);
        assert_eq!(layout["backup"]["parameters"]["address"], 0x08040000u64);
        let adapter = super::super::foc_board::inspect(&p);
        assert_eq!(adapter["ready"], true, "{}", adapter["issues"]);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase");
        let inspected = super::super::foc::inspect(&root, &p);
        assert_eq!(inspected["supported"], true, "{}", inspected["issues"]);
        let dir = std::env::temp_dir().join(format!("abd-flash-layout-{}", uuid::Uuid::new_v4()));
        super::super::foc::write_project(&root, &dir, &p).unwrap();
        let gcc = std::fs::read_to_string(dir.join("firmware/hardware/platform/stm32h745/cm7.ld"))
            .unwrap();
        let arm = std::fs::read_to_string(dir.join("firmware/hardware/platform/stm32h745/cm7.sct"))
            .unwrap();
        assert!(gcc.contains("ORIGIN = 0x08000000, LENGTH = 0x40000"));
        assert!(arm.contains("LR_FLASH 0x08000000 0x00040000"));
        assert!(arm.contains("ER_FLASH 0x08000000 0x00040000"));
        assert!(
            std::fs::read_to_string(dir.join("firmware/include/flash_layout.h"))
                .unwrap()
                .contains("FLASH_PARAMETERS_ADDRESS 0x08040000u")
        );
        let manifest: Value = serde_json::from_slice(
            &std::fs::read(dir.join("build/reports/build-manifest.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["adapter"]["flash"], layout);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn rejects_overlapping_alias_sectors_holes_boot_relocation_and_wrong_erase_sizes() {
        for (field, value, expected) in [
            ("overlap", json!(["s1"]), "重叠"),
            ("gap", json!(["s0", "s2"]), "连续"),
            ("boot", json!(["s1"]), "启动地址"),
            ("missing", json!([]), "连续"),
        ] {
            let mut p = project();
            if field == "overlap" {
                p["memory"]["placements"]["parameters"]["sectorIds"] = value;
            } else {
                p["memory"]["firmware"]["cm7"]["sectorIds"] = value;
            }
            assert!(resolve(&p).unwrap_err().contains(expected), "{field}");
        }
        let mut p = project();
        p["memory"]["layout"]["banks"][0]["sectors"][0]["sizeKiB"] = 64.into();
        assert!(resolve(&p).is_err());
        let mut p = project();
        p["memory"]["layout"]["banks"][0]["sectors"][2]["offsetKiB"] = 128.into();
        assert!(resolve(&p).unwrap_err().contains("重叠"));
        let mut p = project();
        p["instances"]["app-params"]["parameters"]["parametersKiB"] = 256.into();
        assert!(resolve(&p).unwrap_err().contains("容量不足"));
        let mut p = project();
        p["memory"]["layout"]["banks"][0]["sectors"][0]["reserved"] = true.into();
        assert!(resolve(&p).unwrap_err().contains("保留"));
    }
    #[test]
    fn unconfigured_projects_keep_existing_boot_bounds() {
        let mut p: Value = crate::example_document();
        p["memory"] = json!({});
        let layout = resolve(&p).unwrap();
        assert_eq!(layout["cm7"]["maxBytes"], 1048576);
        assert_eq!(layout["cm4"]["maxBytes"], 131072);
    }
    #[test]
    fn layer_sectors_reach_linker_regions_and_backup_boundaries() {
        let mut p = project();
        p["memory"]["placementMode"] = "layers".into();
        for (index, id) in ["hardware", "foc", "app"].into_iter().enumerate() {
            p["memory"]["placements"][id] =
                json!({"bankId":"bank0","sectorIds":[format!("s{index}")],"budgetKiB":null});
        }
        p["memory"]["placements"]["parameters"]["sectorIds"] = json!(["s3"]);
        let layout = resolve(&p).unwrap();
        assert_eq!(layout["cm7"]["maxBytes"], 3 * SECTOR);
        assert_eq!(layout["layers"]["foc"]["address"], BASE + SECTOR);
        assert_eq!(layout["layers"]["app"]["address"], BASE + 2 * SECTOR);
        assert_eq!(layout["backup"]["parameters"]["address"], BASE + 3 * SECTOR);
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../codebase/hardware/platform/stm32h745");
        let gcc = linker(
            &std::fs::read_to_string(root.join("cm7.ld")).unwrap(),
            "ld",
            "cm7",
            &layout,
        )
        .unwrap();
        let arm = linker(
            &std::fs::read_to_string(root.join("cm7.sct")).unwrap(),
            "sct",
            "cm7",
            &layout,
        )
        .unwrap();
        assert!(gcc.contains("FLASH (rx) : ORIGIN = 0x08000000, LENGTH = 0x20000"));
        assert!(gcc.contains("FLASH_FOC (rx) : ORIGIN = 0x08020000, LENGTH = 0x20000"));
        assert!(gcc.contains("*cm7_module_*_foc_*.o (.text .text.* .rodata .rodata.*)"));
        assert!(gcc.contains("FLASH_APP (rx) : ORIGIN = 0x08040000, LENGTH = 0x20000"));
        assert!(arm.contains("ER_FOC 0x08020000 FIXED 0x00020000"));
        assert!(arm.contains("ER_APP 0x08040000 FIXED 0x00020000"));
        assert!(header(&layout).contains("FLASH_LAYER_FOC_ADDRESS 0x08020000u"));
        p["memory"]["placements"]["parameters"]["sectorIds"] = json!(["s2"]);
        assert!(resolve(&p).unwrap_err().contains("重叠"));
        p["memory"]["placements"]["parameters"]["sectorIds"] = json!(["s3", "s4"]);
        assert!(resolve(&p).unwrap_err().contains("一个完整擦除扇区"));
    }

    #[test]
    fn configured_storage_uses_three_independent_sectors_without_hidden_reservations() {
        let mut p = project();
        p["memory"]["placements"]["motion-calibration"] =
            json!({"bankId":"bank1","sectorIds":["s5"]});
        p["memory"]["placements"]["fault-records"] = json!({"bankId":"bank1","sectorIds":["s7"]});
        p["instances"]["app-params"]["parameters"]["commitStrategy"] = "dual_copy".into(); // Legacy choice no longer changes layout.
        p["memory"]["firmware"]["cm4"]["sectorIds"] = json!(["s0", "s1", "s2", "s3"]);
        let layout = resolve(&p).unwrap();
        assert!(layout.get("onlineParameters").is_none());
        assert_eq!(layout["backup"]["parameters"]["address"], 0x0804_0000u32);
        assert_eq!(layout["backup"]["motion-calibration"]["maxBytes"], SECTOR);
        assert_eq!(layout["backup"]["fault-records"]["maxBytes"], SECTOR);
        assert!(!header(&layout).contains("FLASH_ONLINE"));
        p["memory"]["placements"]["parameters"] =
            p["memory"]["placements"]["fault-records"].clone();
        assert!(resolve(&p).unwrap_err().contains("重叠"));
    }
}
