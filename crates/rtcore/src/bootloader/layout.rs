use crate::{
    configuration::{items, mcu_definition, string},
    platforms,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BootCore {
    pub id: String,
    pub code: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum BootEntry {
    OptionBytes { alignment: u32 },
    Fixed { address: u32 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BootPlatform {
    pub cores: Vec<BootCore>,
    pub program_bytes: BTreeMap<String, u32>,
    pub entry: BootEntry,
}

impl BootPlatform {
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        let mut codes = BTreeSet::new();
        if self.cores.is_empty()
            || self.cores.len() > 2
            || self.cores.iter().any(|c| {
                c.id.is_empty()
                    || !c.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || c.code == 0
                    || !ids.insert(&c.id)
                    || !codes.insert(c.code)
            })
            || self.program_bytes.is_empty()
            || self
                .program_bytes
                .iter()
                .any(|(bank, size)| bank.is_empty() || *size == 0 || !512u32.is_multiple_of(*size))
            || matches!(self.entry, BootEntry::OptionBytes { alignment } if alignment == 0 || !alignment.is_power_of_two())
        {
            return Err("BootLoader 平台描述的内核、编程粒度或启动约束无效。".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Placement {
    pub bank_id: String,
    pub sector_ids: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BootSettings {
    pub enabled: bool,
    pub core: String,
    pub regions: BTreeMap<String, Placement>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BootRegion {
    pub address: u32,
    pub bytes: u32,
    pub erase_bytes: u32,
    pub program_bytes: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BootConfiguration {
    pub platform: String,
    pub core: BootCore,
    pub entry: BootEntry,
    pub target: [u8; 32],
    pub layout: [u8; 32],
    pub loader: BootRegion,
    pub journal: [BootRegion; 2],
    pub package: [BootRegion; 2],
    pub applications: Vec<(BootCore, BootRegion)>,
    pub data: BTreeMap<String, BootRegion>,
    pub data_versions: [u32; 3],
}

pub fn settings(project: &Value) -> Result<BootSettings, String> {
    match project["build"].get("bootloader") {
        None => Ok(BootSettings::default()),
        Some(value) => {
            serde_json::from_value(value.clone()).map_err(|e| format!("BootLoader 配置无效：{e}"))
        }
    }
}

fn kib(value: &Value) -> Option<u32> {
    let bytes = value.as_f64()? * 1024.0;
    (bytes.is_finite() && bytes >= 0.0 && bytes.fract() == 0.0 && bytes <= f64::from(u32::MAX))
        .then_some(bytes as u32)
}

fn span(
    project: &Value,
    profile: &BootPlatform,
    placement: &Placement,
    label: &str,
    executable: bool,
) -> Result<BootRegion, String> {
    let definition = mcu_definition(string(&project["target"]["mcu"]));
    let bank = items(&definition["memory"]["layout"]["banks"])
        .iter()
        .find(|bank| bank["id"] == placement.bank_id)
        .ok_or_else(|| format!("{label}：请选择当前芯片的 Flash。"))?;
    let base = bank["baseAddress"]
        .as_u64()
        .filter(|v| *v <= u64::from(u32::MAX))
        .ok_or("Flash 地址无效。")?;
    let capacity = kib(&bank["sizeKiB"])
        .filter(|v| *v > 0)
        .ok_or("Flash 容量无效。")?;
    let program = *profile
        .program_bytes
        .get(&placement.bank_id)
        .ok_or("平台未提供所选 Flash 的编程粒度。")?;
    let mut ranges = Vec::new();
    let mut ids = BTreeSet::new();
    for id in &placement.sector_ids {
        let sector = items(&bank["sectors"])
            .iter()
            .find(|sector| sector["id"] == *id)
            .ok_or_else(|| format!("{label}：扇区不存在。"))?;
        let offset = kib(&sector["offsetKiB"]).ok_or("扇区偏移无效。")?;
        let size = kib(&sector["sizeKiB"])
            .filter(|v| *v > 0 && v.is_multiple_of(512))
            .ok_or("扇区大小无效。")?;
        if !ids.insert(id)
            || sector["reserved"] != false
            || executable && bank["executable"] != true
            || u64::from(offset) + u64::from(size) > u64::from(capacity)
            || base + u64::from(offset) + u64::from(size) > 0x1_0000_0000
        {
            return Err(format!("{label}：扇区重复、保留、越界或不可执行。"));
        }
        ranges.push((base + u64::from(offset), size));
    }
    ranges.sort_unstable();
    if ranges.is_empty()
        || ranges
            .windows(2)
            .any(|p| p[0].0 + u64::from(p[0].1) != p[1].0 || p[0].1 != p[1].1)
    {
        return Err(format!("{label}：请选择连续、擦除粒度一致的完整扇区。"));
    }
    let address = ranges[0].0 as u32;
    let erase_bytes = ranges[0].1;
    if !address.is_multiple_of(erase_bytes) {
        return Err(format!("{label}：未按擦除边界对齐。"));
    }
    Ok(BootRegion {
        address,
        bytes: u32::try_from(ranges.len() as u64 * u64::from(erase_bytes))
            .map_err(|_| "分区过大。")?,
        erase_bytes,
        program_bytes: program,
    })
}

fn placement(value: &Value) -> Placement {
    Placement {
        bank_id: string(&value["bankId"]).into(),
        sector_ids: items(&value["sectorIds"])
            .iter()
            .map(|v| string(v).into())
            .collect(),
    }
}

pub fn resolve(project: &Value) -> Result<Option<BootConfiguration>, String> {
    let settings = settings(project)?;
    if !settings.enabled {
        return Ok(None);
    }
    let platform = platforms::for_project(project).ok_or("BootLoader 需要 MCU 适配包。")?;
    let profile = platform
        .bootloader
        .as_ref()
        .ok_or("MCU 适配包未声明 BootLoader 启动和 Flash 能力。")?;
    profile.validate()?;
    let mcu = mcu_definition(string(&project["target"]["mcu"]));
    let core = profile
        .cores
        .iter()
        .find(|c| {
            c.id == settings.core && items(&mcu["cores"]).iter().any(|entry| entry["id"] == c.id)
        })
        .ok_or("BootLoader 运行内核不属于当前 MCU。")?
        .clone();
    let names = ["loader", "journal-a", "journal-b", "package-a", "package-b"];
    if settings.regions.len() != names.len()
        || names
            .iter()
            .any(|name| !settings.regions.contains_key(*name))
    {
        return Err("请配置 BootLoader、两份升级状态和两份升级包的存储分区。".into());
    }
    let regions = names
        .iter()
        .map(|name| {
            span(
                project,
                profile,
                &settings.regions[*name],
                name,
                *name == "loader",
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    match profile.entry {
        BootEntry::OptionBytes { alignment } if !regions[0].address.is_multiple_of(alignment) => {
            return Err("BootLoader 地址不符合芯片启动地址对齐要求。".into());
        }
        BootEntry::Fixed { address } if regions[0].address != address => {
            return Err(format!("当前平台启动入口必须位于 0x{address:08X}。"));
        }
        _ => {}
    }
    if project["memory"]["placementMode"] == "layers" {
        return Err("BootLoader 需要按内核划分应用镜像分区。".into());
    }
    if project["memory"]["layout"]["mcu"] != project["target"]["mcu"]
        || project["memory"]["layout"]["board"] != project["target"]["board"]
    {
        return Err("BootLoader 分区表与当前芯片或驱动板不一致。".into());
    }
    let mut applications = Vec::new();
    for (id, value) in project["memory"]["firmware"]
        .as_object()
        .ok_or("请配置应用固件分区。")?
    {
        let application_core = profile
            .cores
            .iter()
            .find(|core| &core.id == id)
            .ok_or("应用固件内核无效。")?;
        applications.push((
            application_core.clone(),
            span(project, profile, &placement(value), id, true)?,
        ));
    }
    applications.sort_by_key(|(core, _)| core.code);
    if applications.is_empty() || applications.len() > 2 {
        return Err("升级包须包含一至两个应用内核。".into());
    }
    let mut data: BTreeMap<String, BootRegion> = BTreeMap::new();
    for id in ["parameters", "motion-calibration", "fault-records"] {
        let value = &project["memory"]["placements"][id];
        if !items(&value["sectorIds"]).is_empty() {
            data.insert(
                id.into(),
                span(project, profile, &placement(value), id, false)?,
            );
        }
    }
    let mut occupied: Vec<_> = names
        .iter()
        .map(|name| {
            (
                *name,
                &regions[names.iter().position(|n| n == name).unwrap()],
            )
        })
        .chain(
            applications
                .iter()
                .map(|(core, region)| (core.id.as_str(), region)),
        )
        .chain(data.iter().map(|(id, region)| (id.as_str(), region)))
        .collect();
    occupied.sort_by_key(|(_, region)| region.address);
    if let Some(pair) = occupied.windows(2).find(|pair| {
        u64::from(pair[0].1.address) + u64::from(pair[0].1.bytes) > u64::from(pair[1].1.address)
    }) {
        return Err(format!(
            "{} 与 {} 的 Flash 分区重叠。",
            pair[0].0, pair[1].0
        ));
    }
    if regions[3].bytes < 512 * (1 + applications.len() as u32)
        || regions[4].bytes < 512 * (1 + applications.len() as u32)
    {
        return Err("升级包分区容量不足。".into());
    }
    let target = Sha256::digest(serde_json::to_vec(&json!({"platform":platform.id,"mcu":project["target"]["mcu"],"board":project["target"]["board"]})).unwrap()).into();
    let layout = Sha256::digest(
        serde_json::to_vec(
            &json!({"core":core,"regions":regions,"applications":applications,"data":data}),
        )
        .unwrap(),
    )
    .into();
    let data_versions = [u32::from(data.contains_key("parameters")), 0, 0];
    Ok(Some(BootConfiguration {
        platform: platform.id.clone(),
        core,
        entry: profile.entry.clone(),
        target,
        layout,
        loader: regions[0].clone(),
        journal: [regions[1].clone(), regions[2].clone()],
        package: [regions[3].clone(), regions[4].clone()],
        applications,
        data,
        data_versions,
    }))
}


