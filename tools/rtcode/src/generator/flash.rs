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
        .ok_or_else(|| format!("{label}: 请选择 Flash 和连续扇区"))?;
    let base = bank["baseAddress"].as_u64().ok_or("Flash 起始地址无效")?;
    if ![BASE, BASE + BANK].contains(&base) || bank["sizeKiB"].as_f64() != Some(1024.0) {
        return Err("当前 STM32H745IIK6 适配仅支持两个 1024 KiB 内部 Flash Bank".into());
    }
    let mut selected = Vec::new();
    let mut ids = HashSet::new();
    for id in array(&placement["sectorIds"]) {
        if !ids.insert(text(id)) {
            return Err(format!("{label}: 扇区重复"));
        }
        let sector = array(&bank["sectors"])
            .iter()
            .find(|sector| sector["id"] == *id)
            .ok_or_else(|| format!("{label}: 扇区不存在"))?;
        let offset = sector["offsetKiB"]
            .as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0 && *n <= 896.0 && *n % 128.0 == 0.0)
            .ok_or("内部 Flash 必须使用实际的 128 KiB 擦除扇区")? as u64
            * 1024;
        if sector["sizeKiB"].as_f64() != Some(128.0) || sector["reserved"] != false {
            return Err(format!("{label}: 所选扇区被保留或不符合实际擦除大小"));
        }
        selected.push(base + offset);
    }
    selected.sort_unstable();
    if selected.is_empty() || selected.windows(2).any(|pair| pair[1] != pair[0] + SECTOR) {
        return Err(format!("{label}: 请选择一组连续且不重复的完整扇区"));
    }
    Ok((selected[0], selected.len() as u64 * SECTOR))
}

pub fn resolve(project: &Value) -> Result<Value, String> {
    if let Some(platform) = crate::platforms::for_project(project)
        && platform.backend == crate::platforms::Backend::Generic
    {
        return super::generic_board::flash(project, platform);
    }
    if super::hpm_board::is_target(project) {
        return super::hpm_board::flash(project);
    }
    let memory = &project["memory"];
    let dep = crate::deployment::inspect(project);
    let boot_external = dep.boot == crate::deployment::BootMode::External;
    let cm4_external = dep.is_core_external("cm4");
    let bootloader = crate::bootloader::resolve(project)?;
    if (boot_external || cm4_external) && bootloader.is_some() {
        return Err("存在外部保留引导或外部保留内核时, 不能同时启用 ABD 生成的整片 Bootloader".into());
    }
    let cm7_entry = if boot_external {
        crate::deployment::primary_entry_address(project)
            .filter(|addr| *addr >= BASE + SECTOR && *addr < BASE + BANK)
            .unwrap_or(BASE + 4 * SECTOR)
    } else {
        BASE
    };
    let layered = memory["placementMode"] == "layers";
    let custom = !layered && memory.get("firmware").is_some();
    if (custom || layered)
        && (text(&memory["layout"]["mcu"]) != text(&project["target"]["mcu"])
            || text(&memory["layout"]["board"]) != text(&project["target"]["board"]))
    {
        return Err("Flash 扇区表与当前 MCU / 板卡不一致".into());
    }
    if custom
        && memory["firmware"].as_object().is_none_or(|cores| {
            !cores.contains_key("cm7") || (!cm4_external && !cores.contains_key("cm4"))
        })
    {
        return Err(if cm4_external {
            "当前目标需配置 Cortex-M7 固件扇区".into()
        } else {
            "当前目标需分别配置 Cortex-M7 与 Cortex-M4 固件扇区".into()
        });
    }
    let mut result = json!({"backup": {}});
    let mut occupied = Vec::new();
    let mut preserved = Vec::new();
    if boot_external {
        occupied.push((BASE, BASE + SECTOR, "external Bootloader".to_owned()));
        preserved.push(json!({"name":"external Bootloader","address":BASE,"maxBytes":SECTOR}));
    }
    if cm4_external {
        preserved.push(json!({"name":"external CM4","address":BASE+BANK,"maxBytes":BANK}));
    }
    if !preserved.is_empty() {
        result["preserved"] = Value::Array(preserved);
    }
    if let Some(configuration) = &bootloader {
        for (name, area) in [
            ("Bootloader", &configuration.loader),
            ("journal-a", &configuration.journal[0]),
            ("journal-b", &configuration.journal[1]),
            ("package-a", &configuration.package[0]),
            ("package-b", &configuration.package[1]),
        ] {
            occupied.push((u64::from(area.address), u64::from(area.address) + u64::from(area.bytes), name.to_owned()));
        }
    }
    let mut layer_start = cm7_entry;
    let mut layer_end = cm7_entry;
    if layered {
        result["layers"] = json!({});
        let mut ranges = Vec::new();
        for (id, label) in [
            ("hw", "硬件层固件"),
            ("algo", "算法层固件"),
            ("app", "应用层固件"),
        ] {
            let p = &memory["placements"][id];
            if array(&p["sectorIds"]).len() != 1 {
                return Err(format!("{label}请选择一个扇区"));
            }
            let (address, bytes) = span(project, p, label)?;
            if array(&memory["layout"]["banks"])
                .iter()
                .find(|bank| bank["id"] == p["bankId"])
                .is_none_or(|bank| bank["executable"] != true)
            {
                return Err(format!("{label}需要可执行 Flash"));
            }
            if id == "hw" && address != cm7_entry {
                return Err(format!("硬件层固件须从 CM7 入口 0x{cm7_entry:08X} 开始"));
            }
            if address < cm7_entry || address + bytes > BASE + BANK {
                return Err(format!("{label}超出 CM7 应用分区"));
            }
            if id == "hw" {
                layer_start = address;
            }
            ranges.push((address, address + bytes));
            layer_end = layer_end.max(address + bytes);
            result["layers"][id] = json!({"address":address,"maxBytes":bytes});
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|p| p[0].1 > p[1].0) {
            return Err("各固件层必须使用不同扇区".into());
        }
    }
    for (core, boot, default_bytes) in [("cm7", cm7_entry, BANK), ("cm4", BASE + BANK, SECTOR)] {
        let (address, bytes) = if layered && core == "cm7" {
            (layer_start, layer_end - layer_start)
        } else if cm4_external && core == "cm4" {
            (BASE + BANK, BANK)
        } else if custom {
            let p = &memory["firmware"][core];
            let bank = array(&memory["layout"]["banks"])
                .iter()
                .find(|bank| bank["id"] == p["bankId"]);
            if bank.is_some_and(|bank| bank["executable"] != true) {
                return Err(format!("{core} 固件不能放在不可执行的 Flash"));
            }
            span(project, p, core)?
        } else {
            (boot, default_bytes)
        };
        if bootloader.is_none() && !(boot_external && core == "cm7") && address != boot {
            return Err(format!(
                "{core} 固件必须从启动地址 0x{boot:08X} 开始选择连续扇区"
            ));
        }
        if boot_external && core == "cm7" && address < BASE + SECTOR {
            return Err("外部保留 Bootloader 模式下, CM7 固件须避开引导扇区 0x08000000".into());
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
            return Err(format!("{id} 备份分区容量不足"));
        }
        if bytes != SECTOR {
            return Err(format!("{id} 请选择一个完整擦除扇区"));
        }
        occupied.push((address, address + bytes, id.to_owned()));
        result["backup"][id] = json!({"address":address,"maxBytes":bytes});
    }
    occupied.sort_by_key(|range| range.0);
    for pair in occupied.windows(2) {
        if pair[0].1 > pair[1].0 {
            return Err(format!(
                "{} 与 {} 的 Flash 分区重叠",
                pair[0].2, pair[1].2
            ));
        }
    }
    Ok(result)
}

pub fn linker(source: &str, extension: &str, core: &str, layout: &Value) -> Result<String, String> {
    let address = layout[core]["address"].as_u64().ok_or("缺少固件地址")?;
    let size = layout[core]["maxBytes"].as_u64().ok_or("缺少固件容量")?;
    let pattern = if extension == "ld" {
        r"FLASH \(rx\) : ORIGIN = [^,\r\n]+, LENGTH = [^\r\n]+"
    } else {
        r"(?m)^(\s*)(LR_FLASH|ER_FLASH) 0x[0-9A-Fa-f]+ 0x[0-9A-Fa-f]+ \{"
    };
    let regex = regex::Regex::new(pattern).unwrap();
    let expected = if extension == "ld" { 1 } else { 2 };
    if regex.find_iter(source).count() != expected {
        return Err("链接模板 Flash 区域与生成器不一致".into());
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
        let hw = layers["hw"]["maxBytes"]
            .as_u64()
            .ok_or("缺少硬件层扇区容量")?;
        let mut regions = String::new();
        let mut sections = String::new();
        for (id, name) in [("algo", "ALGO"), ("app", "APP")] {
            let base = layers[id]["address"].as_u64().ok_or("缺少固件层地址")?;
            let bytes = layers[id]["maxBytes"].as_u64().ok_or("缺少固件层容量")?;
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
    for id in ["algo", "app"] {
        output = output.replace(
            &format!("*cm7_module_*_{id}_*.o (+RO)"),
            &format!("*(.abd_{id}_text) *(.abd_{id}_rodata)"),
        );
    }
    output
}

pub(crate) fn realtime_object(name: &str) -> bool {
    name.contains("_algo_algo_current_") || name.contains("_algo_algo_observer_") ||
        name.contains("_realtime_")
}

pub(crate) fn realtime_linker(
    source: &str,
    arm: bool,
    lto: bool,
    layered: bool,
    objects: &[std::path::PathBuf],
) -> Result<String, String> {
    let names: Vec<_> = objects.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy()).collect();
    let hot: Vec<_> = names.iter().filter(|n| realtime_object(n)).collect();
    if hot.is_empty() { return Ok(source.to_owned()); }
    let cold: Vec<_> = names.iter().filter(|n| n.contains("_algo_") && !realtime_object(n)).collect();
    let mut output = source.to_owned();
    if arm {
        let region = regex::Regex::new(r"(?s)  RW_ITCM[^}]+\}").unwrap();
        let existing = region.find(&output).ok_or("缺少 ITCM 链接区域")?.as_str().to_owned();
        let selectors = if lto {
            "*(.abd_realtime_text) *(.abd_realtime_rodata)".to_owned()
        } else {
            if layered {
                output = output.replace("*cm7_module_*_algo_*.o (+RO)",
                    &cold.iter().map(|n| format!("{n} (+RO)")).collect::<Vec<_>>().join(" "));
            }
            hot.iter().map(|n| format!("{n} (+RO)")).collect::<Vec<_>>().join(" ")
        };
        let hardware = if lto { String::new() } else {
            ["ADC3_IRQHandler", "board_control_frame", "current_client_step", "current_client_commit", "current_service_execute"]
                .iter().map(|name| format!("*(.text.{name})")).collect::<Vec<_>>().join(" ")
        };
        let replacement = existing.replace('}', &format!(" {selectors} {hardware} }}"));
        if layered {
            output = output.replace(&existing, "").replace("  ER_APP ", &format!("{replacement}\n  ER_APP "));
        } else {
            output = output.replace(&existing, &replacement);
        }
    } else {
        let region = regex::Regex::new(r"(?m)^  _siramfunc = LOADADDR\(\.ramfunc\);\r?\n  \.ramfunc[^\n]+\n").unwrap();
        let existing = region.find(&output).ok_or("缺少高速代码复制区域")?.as_str().to_owned();
        if layered {
            output = output.replace("*cm7_module_*_algo_*.o (.text .text.* .rodata .rodata.*)",
                &cold.iter().map(|n| format!("*{n} (.text .text.* .rodata .rodata.*)")).collect::<Vec<_>>().join(" "));
        }
        let selectors = hot.iter().map(|n| format!("*{n} (.text .text.* .rodata .rodata.*)")).collect::<Vec<_>>().join(" ");
        let mut replacement = existing.replace("*(.ramfunc .ramfunc.*)", &format!("*(.ramfunc .ramfunc.*) {selectors}"));
        if !lto {
            replacement = replacement.replace("_eramfunc = .;", "*(.text.ADC3_IRQHandler .text.board_control_frame .text.current_client_step .text.current_client_commit .text.current_service_execute) . = ALIGN(4); _eramfunc = .;");
        }
        if layered { replacement = replacement.replace("AT> FLASH", "AT> FLASH_ALGO"); }
        output = output.replace(&existing, "").replace("  .text :", &format!("{replacement}  .text :"));
    }
    Ok(output)
}

pub fn header(layout: &Value) -> String {
    let mut result = "#ifndef FLASH_LAYOUT_H\n#define FLASH_LAYOUT_H\n\n".to_owned();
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
    for (id, value) in layout.as_object().into_iter().flatten() {
        if matches!(id.as_str(), "rv32" | "cm7" | "cm4" | "parameters")
            || !value["address"].is_number()
        {
            continue;
        }
        let name = id.to_ascii_uppercase().replace('-', "_");
        let address = value["address"].as_u64().unwrap_or(0);
        let bytes = value["maxBytes"].as_u64().unwrap_or(0);
        result.push_str(&format!(
            "#define FLASH_{name}_ADDRESS 0x{address:08X}u\n#define FLASH_{name}_BYTES {bytes}u\n"
        ));
    }
    for id in ["hw", "algo", "app"] {
        if let Some(layer) = layout["layers"].get(id) {
            let name = id.to_uppercase();
            let address = layer["address"].as_u64().unwrap();
            let bytes = layer["maxBytes"].as_u64().unwrap();
            result.push_str(&format!("#define FLASH_LAYER_{name}_ADDRESS 0x{address:08X}u\n#define FLASH_LAYER_{name}_BYTES {bytes}u\n"));
        }
    }
    result.push_str("\n#endif\n");
    result
}


