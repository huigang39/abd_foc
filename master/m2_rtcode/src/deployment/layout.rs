use crate::configuration::{catalog, items, label, mcu_definition, string};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BootMode {
    None,
    Managed,
    External,
}

impl BootMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Managed => "managed",
            Self::External => "external",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "none" => Some(Self::None),
            "managed" => Some(Self::Managed),
            "external" => Some(Self::External),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "禁用",
            Self::Managed => "ABD 生成",
            Self::External => "外部保留",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoreOwnership {
    Managed,
    External,
}

impl CoreOwnership {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Managed => "managed",
            Self::External => "external",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "managed" => Some(Self::Managed),
            "external" => Some(Self::External),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Managed => "ABD 生成",
            Self::External => "外部保留",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreSpec {
    pub id: String,
    pub label: String,
    pub primary: bool,
    pub ownership: CoreOwnership,
    pub external_image: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeploymentSpec {
    pub boot: BootMode,
    pub external_boot_image: Option<String>,
    pub cores: Vec<CoreSpec>,
}

impl DeploymentSpec {
    pub fn primary_core(&self) -> Option<&CoreSpec> {
        self.cores.first()
    }

    pub fn is_core_external(&self, core_id: &str) -> bool {
        self.cores
            .iter()
            .any(|c| c.id == core_id && c.ownership == CoreOwnership::External)
    }

    pub fn is_core_managed(&self, core_id: &str) -> bool {
        self.cores
            .iter()
            .any(|c| c.id == core_id && c.ownership == CoreOwnership::Managed)
    }

    pub fn has_external_core(&self) -> bool {
        self.cores
            .iter()
            .any(|c| c.ownership == CoreOwnership::External)
    }

    pub fn managed_cores(&self) -> Vec<&str> {
        self.cores
            .iter()
            .filter(|c| c.ownership == CoreOwnership::Managed)
            .map(|c| c.id.as_str())
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileEntry {
    pub id: String,
    pub name: String,
    pub active: bool,
}

pub fn inspect(project: &Value) -> DeploymentSpec {
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let mcu_cores = items(&mcu["cores"]);
    let raw_dep = &project["build"]["deployment"];
    let legacy_shared = crate::communication::enabled(project, "shared_memory");
    let legacy_boot = project["build"]["bootloader"]["enabled"] == true;

    let inferred_boot = if legacy_boot {
        BootMode::Managed
    } else if legacy_shared || primary_offset_kib(project) > 0 {
        BootMode::External
    } else {
        BootMode::None
    };

    let boot = raw_dep["boot"]
        .as_str()
        .and_then(BootMode::parse)
        .unwrap_or(inferred_boot);

    let external_boot_image = raw_dep["externalBootImage"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let mut cores = Vec::with_capacity(mcu_cores.len());
    for (idx, entry) in mcu_cores.iter().enumerate() {
        let id = string(&entry["id"]).to_owned();
        let core_label = label(&entry["label"]);
        let primary = idx == 0;
        let default_own = if !primary && legacy_shared {
            CoreOwnership::External
        } else {
            CoreOwnership::Managed
        };
        let ownership = if primary {
            CoreOwnership::Managed
        } else {
            raw_dep["cores"][&id]["ownership"]
                .as_str()
                .or_else(|| raw_dep["cores"][&id].as_str())
                .and_then(CoreOwnership::parse)
                .unwrap_or(default_own)
        };
        let external_image = raw_dep["cores"][&id]["externalImage"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        cores.push(CoreSpec {
            id,
            label: if core_label.is_empty() {
                string(&entry["id"]).to_uppercase()
            } else {
                core_label.to_owned()
            },
            primary,
            ownership,
            external_image,
        });
    }

    DeploymentSpec {
        boot,
        external_boot_image,
        cores,
    }
}

pub fn write_spec(project: &mut Value, spec: &DeploymentSpec) {
    let mut cores_map = serde_json::Map::new();
    for core in &spec.cores {
        let mut obj = serde_json::Map::new();
        obj.insert("ownership".into(), json!(core.ownership.as_str()));
        if let Some(img) = &core.external_image {
            obj.insert("externalImage".into(), json!(img));
        }
        cores_map.insert(core.id.clone(), Value::Object(obj));
    }
    let mut dep = serde_json::Map::new();
    dep.insert("boot".into(), json!(spec.boot.as_str()));
    if let Some(img) = &spec.external_boot_image {
        dep.insert("externalBootImage".into(), json!(img));
    }
    dep.insert("cores".into(), Value::Object(cores_map));
    project["build"]["deployment"] = Value::Object(dep);
}

fn ensure_memory_layout(project: &mut Value) {
    let mcu_id = string(&project["target"]["mcu"]).to_owned();
    let board_id = string(&project["target"]["board"]).to_owned();
    let definition = mcu_definition(&mcu_id);
    if items(&project["memory"]["layout"]["banks"]).is_empty()
        || string(&project["memory"]["layout"]["mcu"]) != mcu_id
    {
        project["memory"]["layout"] =
            crate::configuration::localized(definition["memory"]["layout"].clone());
    }
    project["memory"]["layout"]["mcu"] = json!(mcu_id);
    project["memory"]["layout"]["board"] = json!(board_id);
}

fn executable_banks<'a>(project: &'a Value, mcu: &'a Value) -> Vec<&'a Value> {
    let source = if !items(&project["memory"]["layout"]["banks"]).is_empty() {
        items(&project["memory"]["layout"]["banks"])
    } else {
        items(&mcu["memory"]["layout"]["banks"])
    };
    source.iter().filter(|b| b["executable"] == true).collect()
}

fn usable_sector_ids(bank: &Value) -> Vec<String> {
    items(&bank["sectors"])
        .iter()
        .filter(|s| s["reserved"] == false)
        .map(|s| string(&s["id"]).to_owned())
        .collect()
}

fn storage_supported(project: &Value) -> bool {
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    mcu["flashRules"]["storageSupported"] != Value::Bool(false)
}

fn first_sector_kib(bank: &Value) -> usize {
    items(&bank["sectors"])
        .iter()
        .find(|s| s["reserved"] == false)
        .and_then(|s| s["sizeKiB"].as_u64())
        .unwrap_or(128)
        .max(1) as usize
}

fn loader_sector_count(bank: &Value) -> usize {
    32usize.div_ceil(first_sector_kib(bank))
}

pub(crate) fn external_boot_range(project: &Value, bank: &Value) -> Option<(u64, u64)> {
    let base = bank["baseAddress"].as_u64()?;
    let entry = primary_entry_address(project)?;
    if crate::generator::hpm_board::is_target(project) {
        return (entry > base && entry <= u64::from(u32::MAX)).then_some((base, entry));
    }
    let last = items(&bank["sectors"])
        .iter()
        .filter(|sector| sector["reserved"] == false)
        .take(loader_sector_count(bank))
        .last()?;
    let end_kib = last["offsetKiB"]
        .as_u64()?
        .checked_add(last["sizeKiB"].as_u64()?)?;
    let end = base.checked_add(end_kib.checked_mul(1024)?)?.min(entry);
    (end > base && end <= u64::from(u32::MAX)).then_some((base, end))
}

fn min_firmware_sectors(project: &Value, core_id: &str) -> usize {
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    mcu["flashRules"]["firmware"][core_id]["minSectors"]
        .as_u64()
        .unwrap_or(1)
        .max(1) as usize
}

fn clear_placements(project: &mut Value, names: &[&str]) {
    for name in names {
        project["memory"]["placements"][*name] = mk_placement("", &[], true);
    }
}

pub fn primary_offset_kib(project: &Value) -> u64 {
    let memory = &project["memory"];
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let placement = if memory["placementMode"] == "layers" {
        &memory["placements"]["hw"]
    } else {
        let first_core = items(&mcu["cores"])
            .first()
            .map(|c| string(&c["id"]))
            .unwrap_or("cm7");
        &memory["firmware"][first_core]
    };
    let bank_id = string(&placement["bankId"]);
    let Some(first_sec) = items(&placement["sectorIds"]).first().map(string) else {
        return 0;
    };
    let banks = executable_banks(project, &mcu);
    let Some(&bank) = banks.iter().find(|b| string(&b["id"]) == bank_id) else {
        return 0;
    };
    items(&bank["sectors"])
        .iter()
        .find(|s| string(&s["id"]) == first_sec)
        .and_then(|s| s["offsetKiB"].as_f64())
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v as u64)
        .unwrap_or(0)
}

pub fn primary_entry_address(project: &Value) -> Option<u64> {
    let memory = &project["memory"];
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let first_core = items(&mcu["cores"])
        .first()
        .map(|c| string(&c["id"]))
        .unwrap_or("cm7");
    let placement = if memory["placementMode"] == "layers" {
        &memory["placements"]["hw"]
    } else {
        &memory["firmware"][first_core]
    };
    let bank_id = string(&placement["bankId"]);
    let first_sec = items(&placement["sectorIds"]).first().map(string)?;
    let banks = executable_banks(project, &mcu);
    let &bank = banks.iter().find(|b| string(&b["id"]) == bank_id)?;
    let base = bank["baseAddress"].as_u64()?;
    let offset_kib = items(&bank["sectors"])
        .iter()
        .find(|s| string(&s["id"]) == first_sec)
        .and_then(|s| s["offsetKiB"].as_f64())? as u64;
    Some(base + offset_kib * 1024)
}

pub fn primary_bank_sector_choices(project: &Value) -> Vec<(String, String, u64)> {
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let banks = executable_banks(project, &mcu);
    let Some(&bank) = banks.first() else {
        return Vec::new();
    };
    let bank_id = string(&bank["id"]).to_owned();
    let raw_name = crate::configuration::label(&bank["name"]);
    let bank_name = if raw_name.is_empty() {
        bank_id.as_str()
    } else {
        raw_name
    };
    let base = bank["baseAddress"].as_u64().unwrap_or(0x0800_0000);
    items(&bank["sectors"])
        .iter()
        .enumerate()
        .filter(|(_, s)| s["reserved"] == false)
        .filter_map(|(idx, s)| {
            let offset_kib = s["offsetKiB"].as_f64()? as u64;
            let addr = base + offset_kib * 1024;
            Some((
                format!("{bank_id}:{}", string(&s["id"])),
                format!("{bank_name} · 扇区 {idx} · 0x{addr:08X}"),
                addr,
            ))
        })
        .collect()
}

pub fn current_primary_entry_choice(project: &Value) -> Option<String> {
    let memory = &project["memory"];
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let first_core = items(&mcu["cores"])
        .first()
        .map(|c| string(&c["id"]))
        .unwrap_or("cm7");
    let placement = if memory["placementMode"] == "layers" {
        &memory["placements"]["hw"]
    } else {
        &memory["firmware"][first_core]
    };
    let bank_id = string(&placement["bankId"]);
    let first_sec = items(&placement["sectorIds"]).first().map(string)?;
    if bank_id.is_empty() || first_sec.is_empty() {
        return None;
    }
    Some(format!("{bank_id}:{first_sec}"))
}

pub fn set_primary_entry_choice(project: &mut Value, choice: &str) -> Result<(), String> {
    let (bank_id, sec_id) = choice
        .split_once(':')
        .ok_or_else(|| "无效的起始扇区选择".to_owned())?;
    ensure_memory_layout(project);
    let pos = {
        let mcu = mcu_definition(string(&project["target"]["mcu"]));
        let banks = executable_banks(project, &mcu);
        let &bank = banks
            .iter()
            .find(|b| string(&b["id"]) == bank_id)
            .ok_or_else(|| "所选 Flash 分区不存在".to_owned())?;
        let sectors = usable_sector_ids(bank);
        sectors
            .iter()
            .position(|id| id == sec_id)
            .ok_or_else(|| "所选起始扇区不可用".to_owned())?
    };
    if pos == 0 {
        return Err("外部保留 Bootloader 模式下, 主核起始扇区须避开引导首扇区(扇区 0)".into());
    }
    let spec = inspect(project);
    reallocate_flash_for_spec(project, &spec, Some(pos))?;
    stash_current_state(project);
    sync_active_profile(project);
    Ok(())
}

fn mk_placement(bank_id: &str, sector_ids: &[String], with_budget: bool) -> Value {
    if with_budget {
        json!({
            "bankId": bank_id,
            "sectorIds": sector_ids,
            "budgetKiB": Value::Null
        })
    } else {
        json!({
            "bankId": bank_id,
            "sectorIds": sector_ids
        })
    }
}

pub fn auto_configure_bootloader(project: &mut Value, spec: &DeploymentSpec) -> Result<(), String> {
    ensure_memory_layout(project);
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let primary_core = items(&mcu["cores"])
        .first()
        .map(|c| string(&c["id"]).to_owned())
        .unwrap_or_else(|| "cm7".into());
    let (b1_id, b1_secs, want_loader, bank2_info) = {
        let banks = executable_banks(project, &mcu);
        let &bank1 = banks
            .first()
            .ok_or_else(|| "当前芯片没有可执行 Flash 分区".to_owned())?;
        let b1_id = string(&bank1["id"]).to_owned();
        let b1_secs = usable_sector_ids(bank1);
        let want_loader = loader_sector_count(bank1);
        let bank2_info = banks
            .get(1)
            .map(|&b2| (string(&b2["id"]).to_owned(), usable_sector_ids(b2)));
        (b1_id, b1_secs, want_loader, bank2_info)
    };

    if let Some((b2_id, b2_secs)) = bank2_info
        && b1_secs.len() >= 8
    {
        if b2_secs.len() >= 7 {
            project["memory"]["placementMode"] = json!("firmware");
            let peer_managed = spec
                .cores
                .iter()
                .skip(1)
                .any(|c| c.ownership == CoreOwnership::Managed);
            let pkg_start = usize::from(peer_managed);
            let split_journals = b2_secs.len() >= pkg_start + 7;
            let app_end = if split_journals { 3 } else { 2 };
            let mut fw = serde_json::Map::new();
            fw.insert(
                primary_core.clone(),
                mk_placement(&b1_id, &b1_secs[1..=app_end], true),
            );
            for core in spec.cores.iter().skip(1) {
                if core.ownership == CoreOwnership::Managed {
                    fw.insert(core.id.clone(), mk_placement(&b2_id, &b2_secs[0..=0], true));
                }
            }
            project["memory"]["firmware"] = Value::Object(fw);
            let data_start = app_end + 1;
            for (idx, name) in ["parameters", "motion-calibration", "fault-records"]
                .iter()
                .enumerate()
            {
                project["memory"]["placements"][*name] =
                    mk_placement(&b1_id, &b1_secs[data_start + idx..=data_start + idx], true);
            }
            for name in ["hw", "algo", "app"] {
                project["memory"]["placements"][name] = mk_placement("", &[], true);
            }
            let (journal_a, journal_b, pkg_base) = if split_journals {
                (
                    mk_placement(&b1_id, &b1_secs[7..=7], false),
                    mk_placement(&b2_id, &b2_secs[pkg_start..=pkg_start], false),
                    pkg_start + 1,
                )
            } else {
                (
                    mk_placement(&b1_id, &b1_secs[6..=6], false),
                    mk_placement(&b1_id, &b1_secs[7..=7], false),
                    pkg_start,
                )
            };
            let pkg_span = ((b2_secs.len().saturating_sub(pkg_base)) / 2).clamp(1, 3);
            project["build"]["bootloader"] = json!({
                "enabled": true,
                "core": primary_core,
                "regions": {
                    "loader": mk_placement(&b1_id, &b1_secs[0..=0], false),
                    "journal-a": journal_a,
                    "journal-b": journal_b,
                    "package-a": mk_placement(&b2_id, &b2_secs[pkg_base..pkg_base + pkg_span], false),
                    "package-b": mk_placement(&b2_id, &b2_secs[pkg_base + pkg_span..pkg_base + pkg_span * 2], false),
                }
            });
            return Ok(());
        }
    }

    if b1_secs.len() < 6 {
        return Err("当前芯片 Flash 扇区数不足以自动划分 Bootloader 与双备份升级区".into());
    }
    project["memory"]["placementMode"] = json!("firmware");
    clear_placements(project, &["hw", "algo", "app"]);
    let n = b1_secs.len();
    let min_fw = min_firmware_sectors(project, &primary_core);
    let loader_cnt = if n >= want_loader + 2 + min_fw + 2 {
        want_loader
    } else {
        1
    };
    let j_a = loader_cnt;
    let j_b = loader_cnt + 1;
    let data_cnt = if storage_supported(project) && n >= loader_cnt + 2 + 3 + min_fw + 2 {
        for (idx, name) in ["parameters", "motion-calibration", "fault-records"]
            .iter()
            .enumerate()
        {
            let pos = loader_cnt + 2 + idx;
            project["memory"]["placements"][*name] =
                mk_placement(&b1_id, &b1_secs[pos..=pos], true);
        }
        3
    } else {
        clear_placements(
            project,
            &["parameters", "motion-calibration", "fault-records"],
        );
        0
    };
    let rem_start = loader_cnt + 2 + data_cnt;
    let rem = n - rem_start;
    let max_pkg = rem.saturating_sub(min_fw.min(rem.saturating_sub(2))) / 2;
    let pkg_cnt = (rem / 3).max(1).min(max_pkg.max(1));
    let app_cnt = rem - pkg_cnt * 2;
    let pkg_a_start = rem_start + app_cnt;
    let pkg_b_start = pkg_a_start + pkg_cnt;
    let mut fw = serde_json::Map::new();
    fw.insert(
        primary_core.clone(),
        mk_placement(&b1_id, &b1_secs[rem_start..pkg_a_start], true),
    );
    project["memory"]["firmware"] = Value::Object(fw);
    project["build"]["bootloader"] = json!({
        "enabled": true,
        "core": primary_core,
        "regions": {
            "loader": mk_placement(&b1_id, &b1_secs[0..loader_cnt], false),
            "journal-a": mk_placement(&b1_id, &b1_secs[j_a..=j_a], false),
            "journal-b": mk_placement(&b1_id, &b1_secs[j_b..=j_b], false),
            "package-a": mk_placement(&b1_id, &b1_secs[pkg_a_start..pkg_b_start], false),
            "package-b": mk_placement(&b1_id, &b1_secs[pkg_b_start..n], false),
        }
    });
    Ok(())
}

fn assign_multi_sector_layers(project: &mut Value, bank_id: &str, sectors: &[String]) {
    if let Some(mem) = project["memory"].as_object_mut() {
        mem.remove("firmware");
    }
    project["memory"]["placementMode"] = json!("layers");
    let total = sectors.len();
    let max_side = total.saturating_sub(4) / 2;
    let side = (total * 2 / 7).clamp(1, max_side.max(1));
    let hw_cnt = total.saturating_sub(side * 2);
    let algo_start = hw_cnt;
    let app_start = hw_cnt + side;
    project["memory"]["placements"]["hw"] = mk_placement(bank_id, &sectors[0..algo_start], true);
    project["memory"]["placements"]["algo"] =
        mk_placement(bank_id, &sectors[algo_start..app_start], true);
    project["memory"]["placements"]["app"] =
        mk_placement(bank_id, &sectors[app_start..total], true);
}

fn reallocate_flash_for_spec(
    project: &mut Value,
    spec: &DeploymentSpec,
    explicit_entry_index: Option<usize>,
) -> Result<(), String> {
    ensure_memory_layout(project);
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let (banks_len, b1_id, b1_secs, b1_first_kib, b1_loader_cnt, bank2_info) = {
        let banks = executable_banks(project, &mcu);
        let Some(&bank1) = banks.first() else {
            return Ok(());
        };
        let b1_id = string(&bank1["id"]).to_owned();
        let b1_secs = usable_sector_ids(bank1);
        let b1_first_kib = first_sector_kib(bank1);
        let b1_loader_cnt = loader_sector_count(bank1);
        let bank2_info = banks
            .get(1)
            .map(|&b2| (string(&b2["id"]).to_owned(), usable_sector_ids(b2)));
        (
            banks.len(),
            b1_id,
            b1_secs,
            b1_first_kib,
            b1_loader_cnt,
            bank2_info,
        )
    };
    if b1_secs.is_empty() {
        return Ok(());
    }
    let primary_core = items(&mcu["cores"])
        .first()
        .map(|c| string(&c["id"]).to_owned())
        .unwrap_or_else(|| "cm7".into());
    let multi_sector_layers =
        banks_len == 1 && b1_first_kib < 64 && mcu["memory"]["placementMode"] == "layers";

    match spec.boot {
        BootMode::Managed => {
            auto_configure_bootloader(project, spec)?;
        }
        BootMode::None => {
            if let Some(build) = project["build"].as_object_mut() {
                build.remove("bootloader");
            }
            if spec.has_external_core() && banks_len >= 2 && b1_secs.len() >= 8 {
                if let Some(mem) = project["memory"].as_object_mut() {
                    mem.remove("firmware");
                }
                project["memory"]["placementMode"] = json!("layers");
                for (name, first, last) in [
                    ("hw", 0, 0),
                    ("algo", 1, 2),
                    ("app", 3, 4),
                    ("parameters", 5, 5),
                    ("motion-calibration", 6, 6),
                    ("fault-records", 7, 7),
                ] {
                    project["memory"]["placements"][name] =
                        mk_placement(&b1_id, &b1_secs[first..=last], true);
                }
            } else {
                let has_storage = storage_supported(project);
                let default_fw_len = if multi_sector_layers {
                    ["hw", "algo", "app"]
                        .iter()
                        .map(|k| items(&mcu["memory"]["placements"][*k]["sectorIds"]).len())
                        .sum()
                } else {
                    items(&mcu["memory"]["firmware"][&primary_core]["sectorIds"]).len()
                };
                let app_end = if !has_storage {
                    if default_fw_len > 0 && default_fw_len <= b1_secs.len() {
                        default_fw_len - 1
                    } else {
                        b1_secs.len().saturating_sub(1)
                    }
                } else if default_fw_len > 0 && default_fw_len + 3 <= b1_secs.len() {
                    default_fw_len - 1
                } else {
                    b1_secs.len().saturating_sub(4)
                };
                if multi_sector_layers && app_end + 1 >= 6 {
                    assign_multi_sector_layers(project, &b1_id, &b1_secs[0..=app_end]);
                } else {
                    project["memory"]["placementMode"] = json!("firmware");
                    let mut fw = serde_json::Map::new();
                    fw.insert(
                        primary_core,
                        mk_placement(&b1_id, &b1_secs[0..=app_end], true),
                    );
                    if let Some((ref b2_id, ref b2_secs)) = bank2_info
                        && !b2_secs.is_empty()
                    {
                        for core in spec.cores.iter().skip(1) {
                            if core.ownership == CoreOwnership::Managed {
                                fw.insert(
                                    core.id.clone(),
                                    mk_placement(b2_id, &b2_secs[0..=0], true),
                                );
                            }
                        }
                    }
                    project["memory"]["firmware"] = Value::Object(fw);
                    clear_placements(project, &["hw", "algo", "app"]);
                }
                if has_storage {
                    let backup_start = if banks_len == 1 && app_end + 4 <= b1_secs.len() {
                        b1_secs.len() - 3
                    } else {
                        (app_end + 1).min(b1_secs.len())
                    };
                    for (idx, name) in ["parameters", "motion-calibration", "fault-records"]
                        .iter()
                        .enumerate()
                    {
                        if backup_start + idx < b1_secs.len() {
                            project["memory"]["placements"][*name] = mk_placement(
                                &b1_id,
                                &b1_secs[backup_start + idx..=backup_start + idx],
                                true,
                            );
                        } else {
                            project["memory"]["placements"][*name] = mk_placement("", &[], true);
                        }
                    }
                } else {
                    clear_placements(
                        project,
                        &["parameters", "motion-calibration", "fault-records"],
                    );
                }
            }
        }
        BootMode::External => {
            if let Some(build) = project["build"].as_object_mut() {
                build.remove("bootloader");
            }
            let current_pos = current_primary_entry_choice(project)
                .and_then(|c| c.split_once(':').map(|(_, s)| s.to_owned()))
                .and_then(|sec| b1_secs.iter().position(|id| id == &sec))
                .filter(|p| *p > 0);
            let default_pos = if spec.has_external_core() && banks_len >= 2 && b1_secs.len() >= 8 {
                1
            } else if banks_len >= 2 && b1_secs.len() >= 8 {
                4
            } else {
                b1_loader_cnt.min(b1_secs.len().saturating_sub(1))
            };
            let entry_idx = explicit_entry_index.or(current_pos).unwrap_or(default_pos);

            if spec.has_external_core() && banks_len >= 2 && b1_secs.len() >= 8 && entry_idx == 1 {
                if let Some(mem) = project["memory"].as_object_mut() {
                    mem.remove("firmware");
                }
                project["memory"]["placementMode"] = json!("layers");
                for (name, first, last) in [
                    ("hw", 1, 1),
                    ("algo", 2, 2),
                    ("app", 3, 4),
                    ("parameters", 5, 5),
                    ("motion-calibration", 6, 6),
                    ("fault-records", 7, 7),
                ] {
                    project["memory"]["placements"][name] =
                        mk_placement(&b1_id, &b1_secs[first..=last], true);
                }
            } else {
                project["memory"]["placementMode"] = json!("firmware");
                let has_storage = storage_supported(project);
                let loader_sectors = if crate::generator::hpm_board::is_target(project) {
                    entry_idx
                } else {
                    b1_loader_cnt.min(entry_idx)
                };
                let mut free_before: Vec<usize> = (loader_sectors..entry_idx).collect();
                let need_after = if has_storage {
                    3usize.saturating_sub(free_before.len())
                } else {
                    0
                };
                let app_end = b1_secs.len().saturating_sub(1 + need_after).max(entry_idx);
                let mut free_after: Vec<usize> =
                    ((app_end + 1).min(b1_secs.len())..b1_secs.len()).collect();
                if multi_sector_layers && app_end + 1 >= entry_idx + 6 {
                    assign_multi_sector_layers(project, &b1_id, &b1_secs[entry_idx..=app_end]);
                } else {
                    project["memory"]["placementMode"] = json!("firmware");
                    let mut fw = serde_json::Map::new();
                    fw.insert(
                        primary_core,
                        mk_placement(&b1_id, &b1_secs[entry_idx..=app_end], true),
                    );
                    if let Some((ref b2_id, ref b2_secs)) = bank2_info
                        && !b2_secs.is_empty()
                    {
                        for core in spec.cores.iter().skip(1) {
                            if core.ownership == CoreOwnership::Managed {
                                fw.insert(
                                    core.id.clone(),
                                    mk_placement(b2_id, &b2_secs[0..=0], true),
                                );
                            }
                        }
                    }
                    project["memory"]["firmware"] = Value::Object(fw);
                    clear_placements(project, &["hw", "algo", "app"]);
                }
                if has_storage {
                    for name in ["parameters", "motion-calibration", "fault-records"] {
                        let pick = if !free_before.is_empty() {
                            Some(free_before.remove(0))
                        } else if !free_after.is_empty() {
                            Some(free_after.remove(0))
                        } else {
                            None
                        };
                        if let Some(idx) = pick {
                            project["memory"]["placements"][name] =
                                mk_placement(&b1_id, &b1_secs[idx..=idx], true);
                        } else {
                            project["memory"]["placements"][name] = mk_placement("", &[], true);
                        }
                    }
                } else {
                    clear_placements(
                        project,
                        &["parameters", "motion-calibration", "fault-records"],
                    );
                }
            }
        }
    }
    Ok(())
}

fn reconcile_execution_and_comms(project: &mut Value, spec: &DeploymentSpec) {
    let Some(primary) = spec.primary_core().map(|c| c.id.clone()) else {
        return;
    };
    if spec.is_core_external(string(&project["execution"]["bootCore"]))
        || string(&project["execution"]["bootCore"]).is_empty()
    {
        project["execution"]["bootCore"] = json!(primary);
    }
    for module in items(&catalog()["modules"]) {
        let mod_id = string(&module["id"]);
        let assigned = string(&project["execution"]["assignments"][mod_id]);
        if assigned.is_empty() || spec.is_core_external(assigned) {
            project["execution"]["assignments"][mod_id] = json!(primary);
        }
    }

    let comm_enabled = project["instances"]["app-communication"]["enabled"] == true
        && project["instances"]["app-communication"]["runtimeEnabled"] == true;
    let using_shared = crate::communication::enabled(project, "shared_memory");
    let using_ethercat = crate::communication::enabled(project, "ethercat");

    if spec.has_external_core() {
        if using_ethercat || !comm_enabled {
            set_communication_bus(project, "shared_memory", "neo_shared_memory", "共享内存");
        }
        project["execution"]["assignments"]["app-communication"] = json!(primary);
    } else if using_shared {
        let platform = crate::platforms::for_project(project);
        if platform.as_ref().is_some_and(|p| p.supports("ethercat"))
            && crate::compiler::sdk::ssc_sdk(&crate::workspace_root()).is_ok()
        {
            let comm_core = platform
                .as_ref()
                .and_then(|p| p.communication_core.as_deref())
                .filter(|c| spec.is_core_managed(c))
                .unwrap_or(primary.as_str())
                .to_owned();
            set_communication_bus(project, "ethercat", "ethercat", "EtherCAT");
            project["execution"]["assignments"]["app-communication"] = json!(comm_core);
        } else {
            project["instances"]["app-communication"]["enabled"] = json!(false);
            project["instances"]["app-communication"]["runtimeEnabled"] = json!(false);
        }
    } else if using_ethercat
        && let Some(comm_core) =
            crate::platforms::for_project(project).and_then(|p| p.communication_core.clone())
        && spec.is_core_managed(&comm_core)
    {
        project["execution"]["assignments"]["app-communication"] = json!(comm_core);
    }
}

fn set_communication_bus(project: &mut Value, transport: &str, protocol: &str, title: &str) {
    let module = &mut project["instances"]["app-communication"];
    module["enabled"] = json!(true);
    module["runtimeEnabled"] = json!(true);
    let params = &mut module["parameters"];
    let mut bus = items(&params["buses"])
        .iter()
        .find(|b| b["id"] == params["protocolBusId"])
        .or_else(|| items(&params["buses"]).first())
        .cloned()
        .unwrap_or_else(|| json!({"id": "comms-1", "timeoutMs": 50}));
    bus["name"] = json!(title);
    bus["transport"] = json!(transport);
    bus["protocol"] = json!(protocol);
    if bus.get("timeoutMs").is_none() {
        bus["timeoutMs"] = json!(50);
    }
    params["protocolBusId"] = bus["id"].clone();
    params["buses"] = json!([bus]);
    params["bus"] = json!(transport);
    params["protocol"] = json!(protocol);
    project["design"]["protocol"]["transport"] = json!(transport);
}

fn state_profile_id(spec: &DeploymentSpec) -> String {
    let ext_cores: Vec<&str> = spec
        .cores
        .iter()
        .filter(|c| c.ownership == CoreOwnership::External)
        .map(|c| c.id.as_str())
        .collect();
    format!("auto:{}:{}", spec.boot.as_str(), ext_cores.join(","))
}

fn stash_current_state(project: &mut Value) {
    let spec = inspect(project);
    let key = state_profile_id(&spec);
    let snap = snapshot_current(project);
    if !project["build"]["profiles"].is_array() {
        project["build"]["profiles"] = json!([]);
    }
    let arr = project["build"]["profiles"].as_array_mut().unwrap();
    arr.retain(|p| string(&p["id"]) != key);
    arr.push(json!({
        "id": key,
        "name": key,
        "snapshot": snap
    }));
}

fn has_flash_overlap(project: &Value) -> bool {
    let mut used = std::collections::HashSet::new();
    if inspect(project).boot == BootMode::External {
        let mcu = mcu_definition(string(&project["target"]["mcu"]));
        let banks = executable_banks(project, &mcu);
        let Some(&bank) = banks.first() else {
            return true;
        };
        let Some((base, end)) = external_boot_range(project, bank) else {
            return true;
        };
        for sector in items(&bank["sectors"]) {
            if sector["offsetKiB"]
                .as_u64()
                .is_some_and(|offset| offset < (end - base) / 1024)
            {
                used.insert((
                    string(&bank["id"]).to_owned(),
                    string(&sector["id"]).to_owned(),
                ));
            }
        }
    }
    let layered = project["memory"]["placementMode"] == "layers";
    if !layered && let Some(fw) = project["memory"]["firmware"].as_object() {
        for placement in fw.values() {
            let bank = string(&placement["bankId"]);
            for sec in items(&placement["sectorIds"]) {
                let s = string(sec);
                if !bank.is_empty()
                    && !s.is_empty()
                    && !used.insert((bank.to_owned(), s.to_owned()))
                {
                    return true;
                }
            }
        }
    }
    if let Some(placements) = project["memory"]["placements"].as_object() {
        for (id, placement) in placements {
            if !layered && matches!(id.as_str(), "hw" | "algo" | "app") {
                continue;
            }
            let bank = string(&placement["bankId"]);
            for sec in items(&placement["sectorIds"]) {
                let s = string(sec);
                if !bank.is_empty()
                    && !s.is_empty()
                    && !used.insert((bank.to_owned(), s.to_owned()))
                {
                    return true;
                }
            }
        }
    }
    false
}

fn try_restore_stashed_state(project: &mut Value, spec: &DeploymentSpec) -> bool {
    let key = state_profile_id(spec);
    let Some(snap) = items(&project["build"]["profiles"])
        .iter()
        .find(|p| string(&p["id"]) == key)
        .map(|p| p["snapshot"].clone())
    else {
        return false;
    };
    let mut candidate = project.clone();
    restore_snapshot(&mut candidate, &snap);
    write_spec(&mut candidate, spec);
    if !storage_supported(&candidate)
        && candidate["memory"]["placements"]
            .as_object()
            .is_some_and(|m| m.values().any(|v| !items(&v["sectorIds"]).is_empty()))
    {
        return false;
    }
    if has_flash_overlap(&candidate)
        || crate::communication::validate(&candidate).is_err()
        || crate::bootloader::resolve(&candidate).is_err()
    {
        return false;
    }
    *project = candidate;
    true
}

fn try_restore_stashed_boot_mode(project: &mut Value, mode: BootMode) -> bool {
    let prefix = format!("auto:{}:", mode.as_str());
    let snaps: Vec<Value> = items(&project["build"]["profiles"])
        .iter()
        .rev()
        .filter(|p| string(&p["id"]).starts_with(&prefix))
        .map(|p| p["snapshot"].clone())
        .collect();
    for snap in snaps {
        let mut candidate = project.clone();
        restore_snapshot(&mut candidate, &snap);
        let mut restored_spec = inspect(&candidate);
        restored_spec.boot = mode;
        write_spec(&mut candidate, &restored_spec);
        if !storage_supported(&candidate)
            && candidate["memory"]["placements"]
                .as_object()
                .is_some_and(|m| m.values().any(|v| !items(&v["sectorIds"]).is_empty()))
        {
            continue;
        }
        if has_flash_overlap(&candidate)
            || crate::communication::validate(&candidate).is_err()
            || crate::bootloader::resolve(&candidate).is_err()
            || crate::generator::flash::resolve(&candidate).is_err()
        {
            continue;
        }
        *project = candidate;
        return true;
    }
    false
}

fn restore_pre_managed_cores(project: &mut Value, spec: &mut DeploymentSpec) {
    let Some(snap) = items(&project["build"]["profiles"])
        .iter()
        .rev()
        .find(|p| {
            let id = string(&p["id"]);
            id.starts_with("auto:") && !id.starts_with("auto:managed:")
        })
        .map(|p| p["snapshot"].clone())
    else {
        return;
    };
    let mut temp = project.clone();
    restore_snapshot(&mut temp, &snap);
    let prev_spec = inspect(&temp);
    for core in &mut spec.cores {
        if !core.primary
            && let Some(prev) = prev_spec.cores.iter().find(|c| c.id == core.id)
        {
            core.ownership = prev.ownership;
            core.external_image = prev.external_image.clone();
        }
    }
    if snap["execution"].is_object() {
        project["execution"] = snap["execution"].clone();
    }
    if snap["communication"].is_object() {
        project["instances"]["app-communication"] = snap["communication"].clone();
    }
    if snap["protocol"].is_object() {
        project["design"]["protocol"] = snap["protocol"].clone();
    } else if snap["protocolTransport"].is_string() {
        project["design"]["protocol"]["transport"] = snap["protocolTransport"].clone();
    }
}

pub fn set_boot_mode(project: &mut Value, mode: BootMode) -> Result<(), String> {
    let mut spec = inspect(project);
    let prev_boot = spec.boot;
    if prev_boot == mode && project["build"].get("deployment").is_some() {
        return Ok(());
    }
    let mut next = project.clone();
    stash_current_state(&mut next);
    spec.boot = mode;
    if mode == BootMode::Managed {
        for core in &mut spec.cores {
            core.ownership = CoreOwnership::Managed;
        }
    }
    let restored = if mode == BootMode::Managed {
        try_restore_stashed_state(&mut next, &spec)
    } else if prev_boot == BootMode::Managed {
        restore_pre_managed_cores(&mut next, &mut spec);
        try_restore_stashed_state(&mut next, &spec)
            || try_restore_stashed_boot_mode(&mut next, mode)
    } else {
        try_restore_stashed_state(&mut next, &spec)
    };
    if !restored {
        write_spec(&mut next, &spec);
        reconcile_execution_and_comms(&mut next, &spec);
        reallocate_flash_for_spec(&mut next, &spec, None)?;
    }
    crate::communication::validate(&next)?;
    crate::bootloader::resolve(&next)?;
    stash_current_state(&mut next);
    sync_active_profile(&mut next);
    *project = next;
    Ok(())
}

pub fn set_core_ownership(
    project: &mut Value,
    core_id: &str,
    ownership: CoreOwnership,
) -> Result<(), String> {
    let mut spec = inspect(project);
    let Some(target) = spec.cores.iter_mut().find(|c| c.id == core_id) else {
        return Err(format!("当前芯片不存在内核 {core_id}"));
    };
    if target.primary && ownership == CoreOwnership::External {
        return Err("主控制核须由 ABD 生成".into());
    }
    let mut next = project.clone();
    stash_current_state(&mut next);
    if let Some(t) = spec.cores.iter_mut().find(|c| c.id == core_id) {
        t.ownership = ownership;
    }
    if ownership == CoreOwnership::External && spec.boot == BootMode::Managed {
        spec.boot = BootMode::External;
    }
    if !try_restore_stashed_state(&mut next, &spec) {
        write_spec(&mut next, &spec);
        reconcile_execution_and_comms(&mut next, &spec);
        reallocate_flash_for_spec(&mut next, &spec, None)?;
    }
    crate::communication::validate(&next)?;
    crate::bootloader::resolve(&next)?;
    stash_current_state(&mut next);
    sync_active_profile(&mut next);
    *project = next;
    Ok(())
}

pub fn set_external_boot_image(project: &mut Value, path: Option<String>) {
    let mut spec = inspect(project);
    spec.external_boot_image = path.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    write_spec(project, &spec);
    sync_active_profile(project);
}

pub fn set_external_core_image(project: &mut Value, core_id: &str, path: Option<String>) {
    let mut spec = inspect(project);
    if let Some(core) = spec.cores.iter_mut().find(|c| c.id == core_id) {
        core.external_image = path.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    }
    write_spec(project, &spec);
    sync_active_profile(project);
}

pub fn apply_template(project: &mut Value, template: &str) -> Result<(), String> {
    let mut spec = inspect(project);
    match template {
        "external-collab" => {
            spec.boot = BootMode::External;
            for core in spec.cores.iter_mut().skip(1) {
                core.ownership = CoreOwnership::External;
            }
        }
        "full-direct" => {
            spec.boot = BootMode::None;
            for core in &mut spec.cores {
                core.ownership = CoreOwnership::Managed;
            }
        }
        "full-bootloader" => {
            spec.boot = BootMode::Managed;
            for core in &mut spec.cores {
                core.ownership = CoreOwnership::Managed;
            }
        }
        _ => return Err(format!("未知部署模板: {template}")),
    }
    let mut next = project.clone();
    if let Some(build) = next["build"].as_object_mut() {
        build.remove("activeProfile");
    }
    write_spec(&mut next, &spec);
    reconcile_execution_and_comms(&mut next, &spec);
    reallocate_flash_for_spec(&mut next, &spec, None)?;
    crate::communication::validate(&next)?;
    crate::bootloader::resolve(&next)?;
    *project = next;
    Ok(())
}

fn snapshot_current(project: &Value) -> Value {
    let spec = inspect(project);
    let mut temp = project.clone();
    write_spec(&mut temp, &spec);
    json!({
        "deployment": temp["build"]["deployment"],
        "bootloader": temp["build"].get("bootloader").cloned().unwrap_or(Value::Null),
        "memory": temp["memory"],
        "execution": temp["execution"],
        "communication": temp["instances"]["app-communication"],
        "protocol": temp["design"]["protocol"],
        "protocolTransport": temp["design"]["protocol"]["transport"],
    })
}

fn restore_snapshot(project: &mut Value, snap: &Value) {
    if snap["deployment"].is_object() {
        project["build"]["deployment"] = snap["deployment"].clone();
    }
    if snap["bootloader"].is_object() {
        project["build"]["bootloader"] = snap["bootloader"].clone();
    } else if let Some(build) = project["build"].as_object_mut() {
        build.remove("bootloader");
    }
    if snap["memory"].is_object() {
        project["memory"] = snap["memory"].clone();
    }
    if snap["execution"].is_object() {
        project["execution"] = snap["execution"].clone();
    }
    if snap["communication"].is_object() {
        project["instances"]["app-communication"] = snap["communication"].clone();
    }
    if snap["protocol"].is_object() {
        project["design"]["protocol"] = snap["protocol"].clone();
    } else if snap["protocolTransport"].is_string() {
        project["design"]["protocol"]["transport"] = snap["protocolTransport"].clone();
    }
}

pub fn profiles(project: &Value) -> Vec<ProfileEntry> {
    let active = string(&project["build"]["activeProfile"]);
    items(&project["build"]["profiles"])
        .iter()
        .filter_map(|p| {
            let id = string(&p["id"]);
            let name = string(&p["name"]);
            if id.is_empty() || name.is_empty() {
                return None;
            }
            Some(ProfileEntry {
                id: id.to_owned(),
                name: name.to_owned(),
                active: id == active,
            })
        })
        .collect()
}

pub fn sync_active_profile(project: &mut Value) {
    let active = string(&project["build"]["activeProfile"]).to_owned();
    if active.is_empty() {
        return;
    }
    let snap = snapshot_current(project);
    if let Some(arr) = project["build"]["profiles"].as_array_mut() {
        for item in arr {
            if string(&item["id"]) == active {
                item["snapshot"] = snap;
                break;
            }
        }
    }
}

pub fn save_profile(project: &mut Value, name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("方案名称不能为空".into());
    }
    let snap = snapshot_current(project);
    if !project["build"]["profiles"].is_array() {
        project["build"]["profiles"] = json!([]);
    }
    let existing_id = items(&project["build"]["profiles"])
        .iter()
        .find(|p| string(&p["name"]) == trimmed)
        .map(|p| string(&p["id"]).to_owned());
    let id = existing_id.unwrap_or_else(|| {
        let mut idx = 1usize;
        let existing: Vec<String> = items(&project["build"]["profiles"])
            .iter()
            .map(|p| string(&p["id"]).to_owned())
            .collect();
        while existing.contains(&format!("profile-{idx}")) {
            idx += 1;
        }
        format!("profile-{idx}")
    });
    let arr = project["build"]["profiles"].as_array_mut().unwrap();
    if let Some(hit) = arr.iter_mut().find(|p| string(&p["id"]) == id) {
        hit["name"] = json!(trimmed);
        hit["snapshot"] = snap;
    } else {
        arr.push(json!({
            "id": id,
            "name": trimmed,
            "snapshot": snap
        }));
    }
    project["build"]["activeProfile"] = json!(id);
    Ok(id)
}

pub fn activate_profile(project: &mut Value, profile_id: &str) -> Result<(), String> {
    sync_active_profile(project);
    let snap = items(&project["build"]["profiles"])
        .iter()
        .find(|p| string(&p["id"]) == profile_id)
        .map(|p| p["snapshot"].clone())
        .ok_or_else(|| "找不到所选部署方案".to_owned())?;
    let mut next = project.clone();
    restore_snapshot(&mut next, &snap);
    next["build"]["activeProfile"] = json!(profile_id);
    if has_flash_overlap(&next) {
        return Err("所选部署方案的 Flash 分区重叠或占用外部引导区".into());
    }
    crate::communication::validate(&next)?;
    crate::bootloader::resolve(&next)?;
    *project = next;
    Ok(())
}

pub fn delete_profile(project: &mut Value, profile_id: &str) {
    if let Some(arr) = project["build"]["profiles"].as_array_mut() {
        arr.retain(|p| string(&p["id"]) != profile_id);
    }
    if string(&project["build"]["activeProfile"]) == profile_id {
        let next_active = items(&project["build"]["profiles"])
            .first()
            .map(|p| string(&p["id"]).to_owned());
        if let Some(id) = next_active {
            project["build"]["activeProfile"] = json!(id);
        } else if let Some(build) = project["build"].as_object_mut() {
            build.remove("activeProfile");
        }
    }
}

pub(crate) fn external_flash_ranges(project: &Value) -> Vec<(u32, u32, String)> {
    let spec = inspect(project);
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let banks = executable_banks(project, &mcu);
    let mut ranges = Vec::new();

    if spec.boot == BootMode::External
        && let Some(&bank1) = banks.first()
        && let Some((base, end)) = external_boot_range(project, bank1)
    {
        ranges.push((base as u32, end as u32, "外部 Bootloader".into()));
    }

    for (idx, core) in spec.cores.iter().enumerate() {
        if core.ownership == CoreOwnership::External
            && let Some(&bank) = banks.get(idx)
            && let (Some(base), Some(size_kib)) =
                (bank["baseAddress"].as_u64(), bank["sizeKiB"].as_f64())
        {
            let bytes = (size_kib as u64) * 1024;
            if bytes > 0 && base + bytes <= u64::from(u32::MAX) {
                ranges.push((
                    base as u32,
                    (base + bytes) as u32,
                    format!("外部 {} 固件", core.label),
                ));
            }
        }
    }

    ranges
}

pub fn protected_flash_ranges(project: &Value) -> Vec<(u32, u32, String)> {
    let mut ranges = external_flash_ranges(project);
    let memory = &project["memory"];
    for id in ["parameters", "motion-calibration", "fault-records"] {
        let placement = &memory["placements"][id];
        if let Some(bank) = items(&memory["layout"]["banks"])
            .iter()
            .find(|bank| bank["id"] == placement["bankId"])
        {
            let selected_ids: std::collections::HashSet<&str> = items(&placement["sectorIds"])
                .iter()
                .filter_map(Value::as_str)
                .collect();
            for sector in items(&bank["sectors"]).iter().filter(|sector| {
                sector["id"]
                    .as_str()
                    .is_some_and(|s| selected_ids.contains(s))
            }) {
                if let (Some(base), Some(offset), Some(size)) = (
                    bank["baseAddress"].as_u64(),
                    sector["offsetKiB"].as_u64(),
                    sector["sizeKiB"].as_u64(),
                ) && let Some((start, end)) = offset
                    .checked_mul(1024)
                    .and_then(|o| base.checked_add(o))
                    .and_then(|s| {
                        size.checked_mul(1024)
                            .and_then(|sz| s.checked_add(sz))
                            .map(|e| (s, e))
                    })
                    .filter(|(s, e)| s < e && *e <= u64::from(u32::MAX))
                {
                    ranges.push((start as u32, end as u32, id.to_owned()));
                }
            }
        }
    }

    let mut dedup: BTreeMap<(u32, u32), String> = BTreeMap::new();
    for (s, e, name) in ranges {
        dedup.entry((s, e)).or_insert(name);
    }
    dedup.into_iter().map(|((s, e), n)| (s, e, n)).collect()
}

pub fn validate_shape(project: &Value) -> Result<(), String> {
    if let Some(dep) = project["build"].get("deployment") {
        let obj = dep.as_object().ok_or("build.deployment 必须是对象")?;
        for k in obj.keys() {
            if !matches!(k.as_str(), "boot" | "externalBootImage" | "cores") {
                return Err(format!("build.deployment 含未知字段: {k}"));
            }
        }
        if let Some(boot) = obj.get("boot") {
            let s = boot.as_str().ok_or("build.deployment.boot 必须是文本")?;
            BootMode::parse(s).ok_or_else(|| format!("未知引导模式: {s}"))?;
        }
        if let Some(img) = obj.get("externalBootImage")
            && !img.is_null()
            && !img.is_string()
        {
            return Err("externalBootImage 必须是文本路径".into());
        }
        if let Some(cores) = obj.get("cores") {
            let map = cores
                .as_object()
                .ok_or("build.deployment.cores 必须是对象")?;
            let valid_ids: Vec<String> =
                items(&mcu_definition(string(&project["target"]["mcu"]))["cores"])
                    .iter()
                    .map(|c| string(&c["id"]).to_owned())
                    .collect();
            for (core_id, entry) in map {
                if !valid_ids.contains(core_id) {
                    return Err(format!(
                        "build.deployment.cores 含非当前芯片内核: {core_id}"
                    ));
                }
                if let Some(s) = entry.as_str() {
                    CoreOwnership::parse(s).ok_or_else(|| format!("未知内核归属: {s}"))?;
                } else if let Some(c_obj) = entry.as_object() {
                    for ck in c_obj.keys() {
                        if !matches!(ck.as_str(), "ownership" | "externalImage") {
                            return Err(format!("内核归属配置含未知字段: {ck}"));
                        }
                    }
                    if let Some(own) = c_obj.get("ownership") {
                        let s = own.as_str().ok_or("ownership 必须是文本")?;
                        CoreOwnership::parse(s).ok_or_else(|| format!("未知内核归属: {s}"))?;
                    }
                    if let Some(img) = c_obj.get("externalImage")
                        && !img.is_null()
                        && !img.is_string()
                    {
                        return Err("externalImage 必须是文本路径".into());
                    }
                } else {
                    return Err("内核归属配置格式无效".into());
                }
            }
        }
    }
    if let Some(active) = project["build"].get("activeProfile")
        && !active.is_null()
        && !active.is_string()
    {
        return Err("build.activeProfile 必须是文本".into());
    }
    if let Some(profiles) = project["build"].get("profiles") {
        let arr = profiles.as_array().ok_or("build.profiles 必须是数组")?;
        if arr.len() > 32 {
            return Err("部署方案数量不能超过 32 个".into());
        }
        for item in arr {
            let obj = item.as_object().ok_or("部署方案项必须是对象")?;
            if !obj.get("id").is_some_and(Value::is_string)
                || !obj.get("name").is_some_and(Value::is_string)
                || !obj.get("snapshot").is_some_and(Value::is_object)
            {
                return Err("部署方案项缺少 id, name 或 snapshot".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_stm32h7_project() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json");
        let bytes = std::fs::read(path).expect("read NEO_75H_KW.rtcode.json");
        let raw: Value = serde_json::from_slice(&bytes).expect("parse project json");
        if crate::project_schema::is_v1(&raw) {
            crate::project_schema::expand_project(&raw)
        } else {
            raw
        }
    }

    #[test]
    fn switches_between_external_collab_direct_and_managed_bootloader_profiles() {
        let mut project = sample_stm32h7_project();
        let actuator_before = project["catalog"]["actuators"].clone();
        let loops_before = project["instances"]["algo-control"].clone();

        let initial = inspect(&project);
        assert_eq!(initial.boot, BootMode::External);
        assert!(initial.is_core_external("cm4"));
        assert_eq!(primary_entry_address(&project), Some(0x0802_0000));
        let p_collab = save_profile(&mut project, "外部协同").unwrap();

        apply_template(&mut project, "full-direct").unwrap();
        let direct = inspect(&project);
        assert_eq!(direct.boot, BootMode::None);
        assert!(!direct.has_external_core());
        assert_eq!(primary_entry_address(&project), Some(0x0800_0000));
        assert!(crate::bootloader::resolve(&project).unwrap().is_none());
        let p_direct = save_profile(&mut project, "全自研直启").unwrap();

        apply_template(&mut project, "full-bootloader").unwrap();
        let managed = inspect(&project);
        assert_eq!(managed.boot, BootMode::Managed);
        assert!(!managed.has_external_core());
        assert_eq!(primary_entry_address(&project), Some(0x0802_0000));
        let boot_cfg = crate::bootloader::resolve(&project)
            .unwrap()
            .expect("auto bootloader");
        assert_eq!(boot_cfg.loader.address, 0x0800_0000);
        assert_eq!(boot_cfg.applications.len(), 2);
        let p_boot = save_profile(&mut project, "全自研带引导").unwrap();

        activate_profile(&mut project, &p_collab).unwrap();
        let back_collab = inspect(&project);
        assert_eq!(back_collab.boot, BootMode::External);
        assert!(back_collab.is_core_external("cm4"));
        assert_eq!(primary_entry_address(&project), Some(0x0802_0000));
        let protected = protected_flash_ranges(&project);
        assert!(
            protected
                .iter()
                .any(|(s, e, _)| *s == 0x0800_0000 && *e == 0x0802_0000)
        );
        assert!(
            protected
                .iter()
                .any(|(s, e, _)| *s == 0x0810_0000 && *e == 0x0820_0000)
        );

        activate_profile(&mut project, &p_boot).unwrap();
        assert_eq!(inspect(&project).boot, BootMode::Managed);

        activate_profile(&mut project, &p_direct).unwrap();
        assert_eq!(inspect(&project).boot, BootMode::None);

        assert_eq!(project["catalog"]["actuators"], actuator_before);
        assert_eq!(project["instances"]["algo-control"], loops_before);
    }

    #[test]
    fn toggling_switches_automatically_remembers_previous_sector_choices() {
        let mut project = sample_stm32h7_project();
        set_primary_entry_choice(&mut project, "internal-flash-1:bank1-sector2").unwrap();
        assert_eq!(primary_entry_address(&project), Some(0x0804_0000));

        set_core_ownership(&mut project, "cm4", CoreOwnership::Managed).unwrap();
        set_boot_mode(&mut project, BootMode::None).unwrap();
        assert_eq!(primary_entry_address(&project), Some(0x0800_0000));

        set_core_ownership(&mut project, "cm4", CoreOwnership::External).unwrap();
        set_boot_mode(&mut project, BootMode::External).unwrap();
        assert_eq!(primary_entry_address(&project), Some(0x0804_0000));
    }

    fn sample_rv32_project() -> Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("projects/YITA_100P_C/YITA_100P_C.rtcode.json");
        let bytes = std::fs::read(path).expect("read YITA_100P_C.rtcode.json");
        let mut project: Value =
            serde_json::from_slice(&bytes).expect("parse YITA_100P_C.rtcode.json");
        crate::configuration::normalize_project(&mut project);
        project
    }

    #[test]
    fn external_loader_reserves_full_sectors_up_to_the_application_entry() {
        let mut project = sample_rv32_project();
        set_boot_mode(&mut project, BootMode::External).unwrap();
        set_primary_entry_choice(&mut project, "xpi0:s13").unwrap();
        assert!(!has_flash_overlap(&project));
        assert!(protected_flash_ranges(&project).contains(&(
            0x8000_0000,
            0x8000_d000,
            "外部 Bootloader".into(),
        )));
        let placements = project["memory"]["placements"].clone();
        set_boot_mode(&mut project, BootMode::Managed).unwrap();
        set_boot_mode(&mut project, BootMode::External).unwrap();
        assert_eq!(project["memory"]["placements"], placements);

        for region in ["parameters", "motion-calibration", "fault-records"] {
            for sector in ["s0", "s1", "s7", "s8", "s12"] {
                project["memory"]["placements"][region]["sectorIds"] = json!([sector]);
                assert!(has_flash_overlap(&project));
            }
            project["memory"]["placements"][region] = placements[region].clone();
        }
        set_primary_entry_choice(&mut project, "xpi0:s4").unwrap();
        assert!(!has_flash_overlap(&project));
        assert!(protected_flash_ranges(&project).contains(&(
            0x8000_0000,
            0x8000_4000,
            "外部 Bootloader".into(),
        )));
    }

    #[test]
    fn single_bank_rv32_switches_between_none_external_and_managed_without_overlap() {
        let mut project = sample_rv32_project();
        set_boot_mode(&mut project, BootMode::None).unwrap();

        project["memory"]["placements"]["parameters"] = json!({
            "bankId": "xpi0",
            "sectorIds": ["s1"],
            "budgetKiB": null
        });

        set_boot_mode(&mut project, BootMode::Managed).unwrap();
        assert_eq!(inspect(&project).boot, BootMode::Managed);
        let resolved = crate::bootloader::resolve(&project)
            .unwrap()
            .expect("rv32 managed bootloader");
        assert_eq!(resolved.loader.address, 0x8000_0000);
        assert_eq!(resolved.loader.bytes, 32 * 1024);
        assert_eq!(resolved.data.len(), 3);

        set_boot_mode(&mut project, BootMode::External).unwrap();
        assert_eq!(inspect(&project).boot, BootMode::External);
        assert_eq!(project["memory"]["placementMode"], json!("layers"));
        let rv32_ext: Vec<Value> = ["hw", "algo", "app"]
            .into_iter()
            .flat_map(|layer| items(&project["memory"]["placements"][layer]["sectorIds"]).to_vec())
            .collect();
        let end = primary_entry_address(&project).unwrap() as u32;
        assert!(protected_flash_ranges(&project).contains(&(
            0x8000_0000,
            end,
            "外部 Bootloader".into()
        )));
        assert!(!has_flash_overlap(&project));
        for (region, expected) in [
            ("parameters", "s253"),
            ("motion-calibration", "s254"),
            ("fault-records", "s255"),
        ] {
            assert_eq!(
                project["memory"]["placements"][region]["sectorIds"],
                json!([expected])
            );
            assert!(!rv32_ext.contains(&json!(expected)));
        }

        set_boot_mode(&mut project, BootMode::Managed).unwrap();
        assert_eq!(inspect(&project).boot, BootMode::Managed);

        set_boot_mode(&mut project, BootMode::None).unwrap();
        assert_eq!(inspect(&project).boot, BootMode::None);
        assert_eq!(primary_entry_address(&project), Some(0x8000_0000));
        assert_eq!(project["memory"]["placementMode"], json!("layers"));
        assert_eq!(
            items(&project["memory"]["placements"]["hw"]["sectorIds"]).len(),
            96
        );
        assert_eq!(
            items(&project["memory"]["placements"]["algo"]["sectorIds"]).len(),
            64
        );
        assert_eq!(
            items(&project["memory"]["placements"]["app"]["sectorIds"]).len(),
            64
        );
        assert_eq!(
            project["memory"]["placements"]["parameters"]["sectorIds"],
            json!(["s253"])
        );
        assert_eq!(
            project["memory"]["placements"]["motion-calibration"]["sectorIds"],
            json!(["s254"])
        );
        assert_eq!(
            project["memory"]["placements"]["fault-records"]["sectorIds"],
            json!(["s255"])
        );
    }

    #[test]
    fn stm32h7_non_layered_modes_allocate_full_available_bank1_sectors() {
        let mut project = sample_stm32h7_project();

        set_boot_mode(&mut project, BootMode::None).unwrap();
        assert!(inspect(&project).is_core_external("cm4"));
        assert_eq!(project["memory"]["placementMode"], json!("layers"));
        assert_eq!(
            project["memory"]["placements"]["hw"]["sectorIds"],
            json!(["bank1-sector0"])
        );
        assert_eq!(
            project["memory"]["placements"]["algo"]["sectorIds"],
            json!(["bank1-sector1", "bank1-sector2"])
        );
        assert_eq!(
            project["memory"]["placements"]["app"]["sectorIds"],
            json!(["bank1-sector3", "bank1-sector4"])
        );
        assert_eq!(
            project["memory"]["placements"]["parameters"]["sectorIds"],
            json!(["bank1-sector5"])
        );
        assert_eq!(
            project["memory"]["placements"]["motion-calibration"]["sectorIds"],
            json!(["bank1-sector6"])
        );
        assert_eq!(
            project["memory"]["placements"]["fault-records"]["sectorIds"],
            json!(["bank1-sector7"])
        );
        let none_layered = crate::generator::flash::resolve(&project).unwrap();
        assert_eq!(none_layered["cm7"]["maxBytes"], json!(640 * 1024));

        let mut direct = project.clone();
        set_core_ownership(&mut direct, "cm4", CoreOwnership::Managed).unwrap();
        assert_eq!(direct["memory"]["placementMode"], json!("firmware"));
        assert_eq!(
            direct["memory"]["firmware"]["cm7"]["sectorIds"],
            json!([
                "bank1-sector0",
                "bank1-sector1",
                "bank1-sector2",
                "bank1-sector3",
                "bank1-sector4"
            ])
        );
        let none_layout = crate::generator::flash::resolve(&direct).unwrap();
        assert_eq!(none_layout["cm7"]["maxBytes"], json!(640 * 1024));

        set_boot_mode(&mut project, BootMode::External).unwrap();
        set_primary_entry_choice(&mut project, "internal-flash-1:bank1-sector2").unwrap();
        assert_eq!(
            project["memory"]["firmware"]["cm7"]["sectorIds"],
            json!([
                "bank1-sector2",
                "bank1-sector3",
                "bank1-sector4",
                "bank1-sector5"
            ])
        );
        let ext_layout = crate::generator::flash::resolve(&project).unwrap();
        assert_eq!(ext_layout["cm7"]["maxBytes"], json!(512 * 1024));

        set_boot_mode(&mut project, BootMode::Managed).unwrap();
        assert!(!inspect(&project).has_external_core());
        assert_eq!(
            project["memory"]["firmware"]["cm7"]["sectorIds"],
            json!(["bank1-sector1", "bank1-sector2", "bank1-sector3"])
        );
        let managed_layout = crate::generator::flash::resolve(&project).unwrap();
        assert_eq!(managed_layout["cm7"]["maxBytes"], json!(384 * 1024));

        set_boot_mode(&mut project, BootMode::None).unwrap();
        assert!(inspect(&project).is_core_external("cm4"));
        assert_eq!(project["memory"]["placementMode"], json!("layers"));

        set_boot_mode(&mut project, BootMode::External).unwrap();
        assert!(inspect(&project).is_core_external("cm4"));
        assert!(crate::generator::flash::resolve(&project).is_ok());
    }
}
