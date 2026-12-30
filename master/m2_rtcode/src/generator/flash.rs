use super::{array, text};
use serde_json::{Value, json};
use std::collections::HashSet;

const SECTOR: u64 = 128 * 1024;
const BANK: u64 = 1024 * 1024;
const BASE: u64 = 0x08000000;
pub(crate) const VECTOR_SLOT_BYTES: u64 = 1024;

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
        return super::generic_board::flash(project, &platform);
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
        return Err(
            "存在外部保留引导或外部保留内核时, 不能同时启用 ABD 生成的整片 Bootloader".into(),
        );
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
        result["bootloader"] = json!({
            "loader": {"address": configuration.loader.address, "maxBytes": configuration.loader.bytes},
            "journalA": {"address": configuration.journal[0].address, "maxBytes": configuration.journal[0].bytes},
            "journalB": {"address": configuration.journal[1].address, "maxBytes": configuration.journal[1].bytes},
            "packageA": {"address": configuration.package[0].address, "maxBytes": configuration.package[0].bytes},
            "packageB": {"address": configuration.package[1].address, "maxBytes": configuration.package[1].bytes},
        });
        for (name, area) in [
            ("Bootloader", &configuration.loader),
            ("journal-a", &configuration.journal[0]),
            ("journal-b", &configuration.journal[1]),
            ("package-a", &configuration.package[0]),
            ("package-b", &configuration.package[1]),
        ] {
            occupied.push((
                u64::from(area.address),
                u64::from(area.address) + u64::from(area.bytes),
                name.to_owned(),
            ));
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
        if project["instances"]["app-sdo"]["parameters"][param]
            .as_f64()
            .is_some_and(|n| n * 1024.0 > bytes as f64)
        {
            return Err(format!("{id} 备份分区容量不足"));
        }
        if cm4_external && address >= BASE + BANK {
            return Err(format!("{id} 与外部 CM4 保留区重叠"));
        }
        occupied.push((address, address + bytes, id.to_owned()));
        result["backup"][id] = json!({"address":address,"maxBytes":bytes});
    }
    occupied.sort_by_key(|range| range.0);
    for pair in occupied.windows(2) {
        if pair[0].1 > pair[1].0 {
            return Err(format!("{} 与 {} 的 Flash 分区重叠", pair[0].2, pair[1].2));
        }
    }
    if let Some(vector) = crate::deployment::external::boot_vector(project) {
        let app = &result["layers"]["app"];
        let start = app["address"].as_u64().ok_or("缺少应用层地址")?;
        let end = start + app["maxBytes"].as_u64().ok_or("缺少应用层容量")?;
        if start >= vector || vector + VECTOR_SLOT_BYTES >= end {
            return Err(format!(
                "NEO 的应用层需跨越外部引导向量表 0x{vector:08X}, 请选择扇区 3–4"
            ));
        }
        result["cm7"]["bootVectorAddress"] = json!(vector);
    }
    Ok(result)
}

pub fn linker(source: &str, extension: &str, core: &str, layout: &Value) -> Result<String, String> {
    static LD_FLASH_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"FLASH \(rx\) : ORIGIN = [^,\r\n]+, LENGTH = [^\r\n]+")
            .expect("valid ld flash regex")
    });
    static SCT_FLASH_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?m)^(\s*)(LR_FLASH|ER_FLASH) 0x[0-9A-Fa-f]+ 0x[0-9A-Fa-f]+ \{")
            .expect("valid sct flash regex")
    });
    let address = layout[core]["address"].as_u64().ok_or("缺少固件地址")?;
    let size = layout[core]["maxBytes"].as_u64().ok_or("缺少固件容量")?;
    let regex: &regex::Regex = if extension == "ld" {
        &LD_FLASH_RE
    } else {
        &SCT_FLASH_RE
    };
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
            if id == "app"
                && let Some(vector) = layout["cm7"]["bootVectorAddress"].as_u64()
            {
                let low = vector
                    .checked_sub(base)
                    .filter(|&n| n > 0)
                    .ok_or("引导向量表起点无效")?;
                let high = vector
                    .checked_add(VECTOR_SLOT_BYTES)
                    .ok_or("引导向量表地址溢出")?;
                let remaining = base
                    .checked_add(bytes)
                    .and_then(|end| end.checked_sub(high))
                    .filter(|&n| n > 0)
                    .ok_or("应用层未给引导向量表预留空间")?;
                if extension == "ld" {
                    regions.push_str(&format!(
                        "  FLASH_APP (rx) : ORIGIN = 0x{base:08X}, LENGTH = 0x{low:X}\n  BOOT_VECTOR (rx) : ORIGIN = 0x{vector:08X}, LENGTH = 0x{VECTOR_SLOT_BYTES:X}\n  FLASH_APPHI (rx) : ORIGIN = 0x{high:08X}, LENGTH = 0x{remaining:X}\n"
                    ));
                    sections.push_str("  .text_app : { *cm7_module_*_app_*.o (.text .text.* .rodata .rodata.*) . = ALIGN(4); } > FLASH_APP\n  .boot_vector : { KEEP(*(.boot_vector)) } > BOOT_VECTOR\n  .text_apphi : { *cm7_module_*_apphi_*.o (.text .text.* .rodata .rodata.*) . = ALIGN(4); } > FLASH_APPHI\n");
                } else {
                    sections.push_str(&format!(
                        "  ER_APP 0x{base:08X} FIXED 0x{low:08X} {{ *cm7_module_*_app_*.o (+RO) }}\n  ER_BOOT_VECTOR 0x{vector:08X} FIXED 0x{VECTOR_SLOT_BYTES:08X} {{ *(BOOT_VECTOR, +First) }}\n  ER_APPHI 0x{high:08X} FIXED 0x{remaining:08X} {{ *cm7_module_*_apphi_*.o (+RO) }}\n"
                    ));
                }
                continue;
            }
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
    for id in ["algo", "app", "apphi"] {
        output = output.replace(
            &format!("*cm7_module_*_{id}_*.o (+RO)"),
            &format!("*(.layer_{id}_text) *(.layer_{id}_rodata)"),
        );
    }
    output
}

pub(crate) fn realtime_object(name: &str) -> bool {
    name.contains("_algo_algo_current_")
        || name.contains("_algo_algo_observer_")
        || name.contains("_algo_algo_modulation_")
        || name.contains("_realtime_")
}

fn spillable_itcm_object(name: &str) -> bool {
    name.contains("_algo_spill_")
}

fn inspect_itcm_object(path: &std::path::Path) -> (u64, u64, bool, bool) {
    use object::{Object, ObjectSection, SectionFlags, elf};
    let Ok(bytes) = std::fs::read(path) else {
        return (0, 0, true, true);
    };
    let Ok(obj) = object::File::parse(bytes.as_slice()) else {
        return (0, 0, false, false);
    };
    let mut ramfunc = 0u64;
    let mut ro = 0u64;
    let mut has_elec = false;
    let mut has_cold = false;
    for sec in obj.sections() {
        let SectionFlags::Elf { sh_flags } = sec.flags() else {
            continue;
        };
        if (sh_flags & u64::from(elf::SHF_ALLOC)) == 0 || sec.size() == 0 {
            continue;
        }
        let aligned = (sec.size() + 3) & !3;
        let name = sec.name().unwrap_or("");
        if name == ".ramfunc" || name.starts_with(".ramfunc.") {
            ramfunc = ramfunc.saturating_add(aligned);
        } else if (sh_flags & u64::from(elf::SHF_WRITE)) == 0
            && (name == ".cold_algo" || name.starts_with(".cold_algo."))
        {
            has_cold = true;
        } else if (sh_flags & u64::from(elf::SHF_WRITE)) == 0 && !name.starts_with(".ARM.ex") {
            ro = ro.saturating_add(aligned);
            if name == ".text.actuator_electrical_angle" {
                has_elec = true;
            }
        }
    }
    (ramfunc, ro, has_elec, has_cold)
}

pub(crate) fn realtime_linker(
    source: &str,
    arm: bool,
    lto: bool,
    layered: bool,
    objects: &[std::path::PathBuf],
) -> Result<String, String> {
    const ITCM_BUDGET_BYTES: u64 = 61 * 1024;
    let on_disk = objects.iter().any(|p| p.is_file());
    let mut entries = Vec::with_capacity(objects.len());
    let mut mandatory_ramfunc = 0u64;
    let mut any_has_elec = !on_disk;
    for path in objects {
        let Some(file_name) = path.file_name() else {
            continue;
        };
        let name = file_name.to_string_lossy().into_owned();
        let (ramfunc, ro, has_elec, has_cold) = if on_disk {
            inspect_itcm_object(path)
        } else {
            (0, 0, true, true)
        };
        mandatory_ramfunc = mandatory_ramfunc.saturating_add(ramfunc);
        any_has_elec |= has_elec;
        entries.push((name, ro, has_cold));
    }
    let mut hot_flags = vec![false; entries.len()];
    if !on_disk || (arm && lto) {
        for (idx, (name, _, _)) in entries.iter().enumerate() {
            if realtime_object(name) {
                hot_flags[idx] = true;
            }
        }
    } else {
        let mut candidates: Vec<usize> = entries
            .iter()
            .enumerate()
            .filter(|(_, (name, ro, _))| {
                *ro > 0 && (realtime_object(name) || spillable_itcm_object(name))
            })
            .map(|(idx, _)| idx)
            .collect();
        let priority = |name: &str| -> u8 {
            if name.contains("_algo_modulation_") {
                0
            } else if name.contains("_algo_current_") {
                1
            } else if name.contains("_realtime_") {
                2
            } else if name.contains("_algo_spill_") {
                4
            } else {
                3
            }
        };
        candidates.sort_by_key(|&idx| (priority(&entries[idx].0), entries[idx].1));
        let mut used = mandatory_ramfunc;
        for idx in candidates {
            let ro = entries[idx].1;
            if used.saturating_add(ro) <= ITCM_BUDGET_BYTES {
                used = used.saturating_add(ro);
                hot_flags[idx] = true;
            }
        }
    }
    let hot: Vec<&str> = entries
        .iter()
        .enumerate()
        .filter(|(idx, _)| hot_flags[*idx])
        .map(|(_, (name, _, _))| name.as_str())
        .collect();
    if hot.is_empty() {
        return Ok(source.to_owned());
    }
    let hot_cold: Vec<&str> = entries
        .iter()
        .enumerate()
        .filter(|(idx, (_, _, has_cold))| hot_flags[*idx] && *has_cold)
        .map(|(_, (name, _, _))| name.as_str())
        .collect();
    let cold: Vec<&str> = entries
        .iter()
        .enumerate()
        .filter(|(idx, (name, ro, has_cold))| {
            name.contains("_algo_") && !hot_flags[*idx] && (!on_disk || *ro > 0 || *has_cold)
        })
        .map(|(_, (name, _, _))| name.as_str())
        .collect();
    let mut output = source.to_owned();
    if arm {
        static ARM_ITCM_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?s)  RW_ITCM[^}]+\}").expect("valid arm itcm regex")
        });
        let existing = ARM_ITCM_RE
            .find(&output)
            .ok_or("缺少 ITCM 链接区域")?
            .as_str()
            .to_owned();
        let selectors = if lto {
            "*(.layer_realtime_text) *(.layer_realtime_rodata)".to_owned()
        } else {
            if layered {
                output = output.replace(
                    "*cm7_module_*_algo_*.o (+RO)",
                    &cold
                        .iter()
                        .map(|n| format!("{n} (+RO)"))
                        .collect::<Vec<_>>()
                        .join(" "),
                );
            }
            if !hot_cold.is_empty() {
                let cold_algo = hot_cold
                    .iter()
                    .map(|n| format!("{n} (.cold_algo)"))
                    .collect::<Vec<_>>()
                    .join(" ");
                output = output.replace(".ANY (+RO)", &format!("{cold_algo}\n    .ANY (+RO)"));
            }
            hot.iter()
                .map(|n| format!("{n} (+RO)"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let library = "*rt_memcpy*.o (+RO) *rt_memclr*.o (+RO) *rt_memmove*.o (+RO) *fmodf.o (+RO) *remainderf.o (+RO) *frem*.o (+RO)";
        let hardware = if lto || !any_has_elec {
            library.to_owned()
        } else {
            format!("*(.text.actuator_electrical_angle) {library}")
        };
        let replacement = existing.replace('}', &format!(" {selectors} {hardware} }}"));
        if layered {
            output = output
                .replace(&existing, "")
                .replace("  ER_APP ", &format!("{replacement}\n  ER_APP "));
        } else {
            output = output.replace(&existing, &replacement);
        }
    } else {
        static GCC_RAMFUNC_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?m)^  _siramfunc = LOADADDR\(\.ramfunc\);\r?\n  \.ramfunc[^\n]+\n")
                .expect("valid gcc ramfunc regex")
        });
        let existing = GCC_RAMFUNC_RE
            .find(&output)
            .ok_or("缺少高速代码复制区域")?
            .as_str()
            .to_owned();
        if layered {
            output = output.replace(
                "*cm7_module_*_algo_*.o (.text .text.* .rodata .rodata.*)",
                &cold
                    .iter()
                    .map(|n| format!("*{n} (.text .text.* .rodata .rodata.*)"))
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        let selectors = hot
            .iter()
            .map(|n| format!("*{n} (.text .text.* .rodata .rodata.*)"))
            .collect::<Vec<_>>()
            .join(" ");
        let mut replacement = existing.replace(
            "*(.ramfunc .ramfunc.*)",
            &format!("*(.ramfunc .ramfunc.*) {selectors}"),
        );
        let library = "*libc*.a:*memcpy*.o (.text .text.*) *libc*.a:*memclr*.o (.text .text.*) *libc*.a:*memset*.o (.text .text.*) *libc*.a:*memmove*.o (.text .text.*) *libm*.a:*fmodf*.o (.text .text.*) *libm*.a:*rem*f*.o (.text .text.*)";
        let extra = if lto || !any_has_elec {
            library.to_owned()
        } else {
            format!("*(.text.actuator_electrical_angle) {library}")
        };
        replacement = replacement.replace(
            "_eramfunc = .;",
            &format!("{extra} . = ALIGN(4); _eramfunc = .;"),
        );
        if layered {
            replacement = replacement.replace("AT> FLASH", "AT> FLASH_ALGO");
        }
        output = output
            .replace(&existing, "")
            .replace("  .text :", &format!("{replacement}  .text :"));
    }
    Ok(output)
}

pub fn header(layout: &Value) -> String {
    let mut result = "#ifndef FLASH_LAYOUT_H\n#define FLASH_LAYOUT_H\n\n".to_owned();
    if let Some(vector) = layout["cm7"]["bootVectorAddress"].as_u64() {
        result.push_str(&format!(
            "#define FLASH_CM7_BOOT_VECTOR_ADDRESS 0x{vector:08X}u\n"
        ));
    }
    let mut slots = 16;
    for region in layout["backup"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
    {
        let bytes = region["maxBytes"].as_u64().unwrap_or(0);
        let slot = if bytes % 8192 == 0 { 8192 } else { 4096 };
        slots = slots.max(bytes.div_ceil(slot));
    }
    result.push_str(&format!("#define FLASH_STORAGE_MAX_SLOTS {slots}u\n"));
    for (name, value) in [
        ("RV32", &layout["rv32"]),
        ("CM7", &layout["cm7"]),
        ("CM4", &layout["cm4"]),
        ("SDO", &layout["backup"]["parameters"]),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn realtime_object_includes_modulation_and_excludes_cold_algo() {
        assert!(realtime_object("cm7_module_src_algo_algo_current_a.o"));
        assert!(realtime_object("cm7_module_src_algo_algo_observer_a.o"));
        assert!(realtime_object("cm7_module_src_algo_algo_modulation_a.o"));
        assert!(realtime_object("cm7_module_lto_realtime_units.o"));
        assert!(!realtime_object("cm7_module_src_algo_algo_compensator_a.o"));
        assert!(!realtime_object("cm7_module_src_algo_algo_filter_a.o"));
        assert!(!realtime_object(
            "cm7_module_src_algo_cold_algo_current_a.o"
        ));
        assert!(!realtime_object(
            "cm7_module_src_algo_cold_algo_observer_a.o"
        ));
    }

    #[test]
    fn realtime_linker_places_hot_algo_and_runtime_helpers_in_itcm() {
        let objects = vec![
            PathBuf::from("cm7_module_src_algo_algo_current_1.o"),
            PathBuf::from("cm7_module_src_algo_algo_modulation_2.o"),
            PathBuf::from("cm7_module_src_algo_algo_filter_3.o"),
        ];
        let sct = "LR_FLASH 0x08020000 0x00080000 {\n  ER_FLASH 0x08020000 0x00020000 { .ANY (+RO) }\n  ER_ALGO 0x08040000 FIXED 0x00020000 { *cm7_module_*_algo_*.o (+RO) }\n  ER_APP 0x08060000 FIXED 0x00020000 { *cm7_module_*_app_*.o (+RO) }\n  RW_ITCM 0x00000100 0xFF00 { *(.ramfunc) }\n}\n";
        let arm_non_lto = realtime_linker(sct, true, false, true, &objects).unwrap();
        assert!(arm_non_lto.contains(
            "ER_ALGO 0x08040000 FIXED 0x00020000 { cm7_module_src_algo_algo_filter_3.o (+RO) }"
        ));
        assert!(arm_non_lto.contains("cm7_module_src_algo_algo_modulation_2.o (+RO)"));
        assert!(arm_non_lto.contains("*(.ramfunc)"));
        assert!(arm_non_lto.contains("*(.text.actuator_electrical_angle)"));
        assert!(arm_non_lto.contains("*rt_memcpy*.o (+RO)"));
        assert!(arm_non_lto.contains("*fmodf.o (+RO)"));
        assert!(arm_non_lto.contains("*remainderf.o (+RO)"));

        let arm_lto = realtime_linker(sct, true, true, true, &objects).unwrap();
        assert!(arm_lto.contains("*(.ramfunc)"));
        assert!(arm_lto.contains("*(.layer_realtime_text) *(.layer_realtime_rodata)"));
        assert!(arm_lto.contains("*rt_memcpy*.o (+RO)"));

        let ld = "SECTIONS {\n  .text_algo : { . = ALIGN(4); *cm7_module_*_algo_*.o (.text .text.* .rodata .rodata.*) . = ALIGN(4); } > FLASH_ALGO\n  .text : { *(.text .text.*) } > FLASH\n  _siramfunc = LOADADDR(.ramfunc);\n  .ramfunc : { . = ALIGN(4); _sramfunc = .; *(.ramfunc .ramfunc.*) . = ALIGN(4); _eramfunc = .; } > ITCM AT> FLASH\n}\n";
        let gcc_non_lto = realtime_linker(ld, false, false, true, &objects).unwrap();
        assert!(gcc_non_lto.contains(
            "*cm7_module_src_algo_algo_modulation_2.o (.text .text.* .rodata .rodata.*)"
        ));
        assert!(gcc_non_lto.contains("*(.text.actuator_electrical_angle)"));
        assert!(gcc_non_lto.contains("*libc*.a:*memcpy*.o (.text .text.*)"));
        assert!(gcc_non_lto.contains("*libm*.a:*fmodf*.o (.text .text.*)"));
        assert!(gcc_non_lto.contains("AT> FLASH_ALGO"));
    }

    fn write_test_elf(path: &std::path::Path, sections: &[(&str, u32, usize)]) {
        let mut shstrtab = vec![0u8];
        let mut name_offsets = Vec::with_capacity(sections.len() + 1);
        for (name, _, _) in sections {
            let off = shstrtab.len() as u32;
            shstrtab.extend_from_slice(name.as_bytes());
            shstrtab.push(0);
            name_offsets.push(off);
        }
        let shstr_off = shstrtab.len() as u32;
        shstrtab.extend_from_slice(b".shstrtab\0");

        let mut data = vec![0u8; 52];
        data[0..4].copy_from_slice(b"\x7FELF");
        data[4] = 1;
        data[5] = 1;
        data[6] = 1;
        data[16..18].copy_from_slice(&1u16.to_le_bytes());
        data[18..20].copy_from_slice(&40u16.to_le_bytes());
        data[20..24].copy_from_slice(&1u32.to_le_bytes());
        data[40..42].copy_from_slice(&52u16.to_le_bytes());
        data[46..48].copy_from_slice(&40u16.to_le_bytes());
        let shnum = (sections.len() + 2) as u16;
        let shstrndx = (sections.len() + 1) as u16;
        data[48..50].copy_from_slice(&shnum.to_le_bytes());
        data[50..52].copy_from_slice(&shstrndx.to_le_bytes());

        let mut sec_offsets = Vec::with_capacity(sections.len());
        for (_, _, size) in sections {
            let off = data.len() as u32;
            data.resize(data.len() + *size, 0xAA);
            sec_offsets.push((off, *size as u32));
        }
        let str_data_off = data.len() as u32;
        let str_data_len = shstrtab.len() as u32;
        data.extend_from_slice(&shstrtab);
        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
        let shoff = data.len() as u32;
        data[32..36].copy_from_slice(&shoff.to_le_bytes());

        data.resize(data.len() + 40, 0);
        for (i, (_, flags, _)) in sections.iter().enumerate() {
            let mut sh = [0u8; 40];
            sh[0..4].copy_from_slice(&name_offsets[i].to_le_bytes());
            sh[4..8].copy_from_slice(&1u32.to_le_bytes());
            sh[8..12].copy_from_slice(&flags.to_le_bytes());
            sh[16..20].copy_from_slice(&sec_offsets[i].0.to_le_bytes());
            sh[20..24].copy_from_slice(&sec_offsets[i].1.to_le_bytes());
            sh[32..36].copy_from_slice(&4u32.to_le_bytes());
            data.extend_from_slice(&sh);
        }
        let mut sh = [0u8; 40];
        sh[0..4].copy_from_slice(&shstr_off.to_le_bytes());
        sh[4..8].copy_from_slice(&3u32.to_le_bytes());
        sh[16..20].copy_from_slice(&str_data_off.to_le_bytes());
        sh[20..24].copy_from_slice(&str_data_len.to_le_bytes());
        sh[32..36].copy_from_slice(&1u32.to_le_bytes());
        data.extend_from_slice(&sh);

        std::fs::write(path, data).unwrap();
    }

    #[test]
    fn realtime_linker_omits_missing_cold_algo_and_ramfunc_only_ro_selectors() {
        use object::elf::{SHF_ALLOC, SHF_EXECINSTR};
        let dir = tempfile::tempdir().unwrap();
        let with_cold = dir
            .path()
            .join("cm7_module_src_algo_algo_current_with_cold.o");
        let no_cold = dir
            .path()
            .join("cm7_module_src_algo_algo_current_no_cold.o");
        let ramfunc_only = dir
            .path()
            .join("cm7_module_src_algo_algo_modulation_ramfunc_only.o");
        let rx = SHF_ALLOC | SHF_EXECINSTR;
        write_test_elf(
            &with_cold,
            &[(".text.step", rx, 64), (".cold_algo", rx, 32)],
        );
        write_test_elf(&no_cold, &[(".rodata.cfg", SHF_ALLOC, 32)]);
        write_test_elf(&ramfunc_only, &[(".text", rx, 0), (".ramfunc", rx, 128)]);

        let sct = "LR_FLASH 0x08000000 0x000A0000 {\n  ER_FLASH 0x08000000 0x000A0000 {\n    .ANY (+RO)\n  }\n  RW_ITCM 0x00000100 0xFF00 { *(.ramfunc) }\n}\n";
        let out =
            realtime_linker(sct, true, false, false, &[with_cold, no_cold, ramfunc_only]).unwrap();
        assert!(out.contains("cm7_module_src_algo_algo_current_with_cold.o (.cold_algo)"));
        assert!(!out.contains("cm7_module_src_algo_algo_current_no_cold.o (.cold_algo)"));
        assert!(!out.contains("cm7_module_src_algo_algo_modulation_ramfunc_only.o (.cold_algo)"));
        assert!(out.contains("cm7_module_src_algo_algo_current_with_cold.o (+RO)"));
        assert!(out.contains("cm7_module_src_algo_algo_current_no_cold.o (+RO)"));
        assert!(!out.contains("cm7_module_src_algo_algo_modulation_ramfunc_only.o (+RO)"));
    }
}
