pub mod bootloader;
pub mod layer_packages;
mod layer_usage;
mod memory_usage;
pub(crate) use layer_usage::{LayerBytes, populate_manifest_layers};
pub(crate) use memory_usage::planned_ram;
pub mod reports;

pub use reports::{assembly_reports, build_review};

pub(crate) mod bundle {
    use serde_json::json;

    pub struct BundleFile {
        pub name: &'static str,
        pub contents: String,
    }

    pub fn configuration_bundle(p: &crate::Project) -> Result<Vec<BundleFile>, String> {
        let issues = crate::config_validation::validate(p);
        if issues
            .iter()
            .any(|issue| issue.severity == crate::Severity::Error)
        {
            return Err("工程配置存在错误, 请先在\"配置检查\"中修复后再导出".into());
        }
        let document = crate::project_document(p);
        let configuration = serde_json::to_string_pretty(&document).map_err(|e| e.to_string())?;
        let mut pins = String::from("resource,peripheral,signal,pin\n");
        if let Some(resources) =
            document["instances"]["hw-peripherals"]["parameters"]["resources"].as_array()
        {
            for resource in resources {
                if let Some(ports) = resource["pins"].as_object() {
                    for (signal, pin) in ports {
                        let fields = [
                            resource["id"].as_str().unwrap_or(""),
                            resource["instance"].as_str().unwrap_or(""),
                            signal,
                            pin.as_str().unwrap_or(""),
                        ];
                        pins.push_str(&fields.map(csv_cell).join(","));
                        pins.push('\n');
                    }
                }
            }
        }
        Ok(vec![
            BundleFile {
                name: "project.foc.json",
                contents: configuration,
            },
            BundleFile {
                name: "build-plan.json",
                contents: json!({"firmwareReady":false,"artifactKind":"configuration-only", "project":p.name, "configurationDigest":p.digest(), "target":document["target"], "build":document["build"]})
                    .to_string(),
            },
            BundleFile {
                name: "pin-map.csv",
                contents: pins,
            },
            BundleFile {
                name: "README.txt",
                contents: "这是工程配置备份, 尚未编译为可烧录固件\n\n1. 在 ABD-FOC 中选择\"打开工程\", 打开 project.foc.json\n2. 核对电机, 驱动板和引脚, 修正配置检查中的错误\n3. 在\"构建\"中编译, 成功后断开设备连接再烧录\n\npin-map.csv: 当前工程的外设引脚表\nbuild-plan.json: 目标与构建设置\n".into(),
            },
        ])
    }

    fn csv_cell(value: &str) -> String {
        let value = if value.starts_with(['=', '+', '-', '@']) {
            format!("'{value}")
        } else {
            value.to_owned()
        };
        format!("\"{}\"", value.replace('"', "\"\""))
    }
}

pub(crate) mod firmware_image {
    use object::{Object, ObjectSection, ObjectSymbol};

    pub(crate) fn verify_uninitialized(
        image: &object::File<'_>,
        symbols: &[&str],
    ) -> Result<(), String> {
        for name in symbols {
            let symbol = image
                .symbols()
                .find(|symbol| !symbol.is_undefined() && symbol.name().ok() == Some(*name))
                .ok_or_else(|| format!("固件缺少保留内存变量: {name}"))?;
            let index = symbol
                .section_index()
                .ok_or_else(|| format!("保留变量没有内存段: {name}"))?;
            let section = image
                .section_by_index(index)
                .map_err(|error| error.to_string())?;
            if section.kind() != object::SectionKind::UninitializedData
                || section.file_range().is_some_and(|(_, bytes)| bytes != 0)
                || symbol.size() == 0
            {
                return Err(format!(
                    "{name} 必须放在不含初始化数据的保留内存段, 避免启动时覆盖共享状态"
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn flash_image(elf: &[u8], base: u32, max: u64) -> Result<Vec<u8>, String> {
        let word = |offset: usize| -> Result<u32, String> {
            let bytes = elf.get(offset..offset + 4).ok_or("ELF 程序头越界")?;
            Ok(u32::from_le_bytes(bytes.try_into().unwrap()))
        };
        if elf.get(..6) != Some(&[0x7f, b'E', b'L', b'F', 1, 1]) {
            return Err("需要 ELF32 小端固件".into());
        }
        let header = word(28)? as usize;
        let size = (word(40)? >> 16) as usize;
        let count = (word(44)? & 65535) as usize;
        if size < 32 || count == 0 {
            return Err("ELF 缺少有效加载段".into());
        }
        let mut image = Vec::new();
        let mut ranges = Vec::new();
        for i in 0..count {
            let at = header + i * size;
            if word(at)? != 1 {
                continue;
            }
            let offset = word(at + 4)? as usize;
            let load = word(at + 12)?;
            let bytes = word(at + 16)? as usize;
            if bytes == 0 {
                continue;
            }
            let start = load.checked_sub(base).ok_or("ELF 初始化数据不在 Flash")? as usize;
            let end = start.checked_add(bytes).ok_or("ELF 大小溢出")?;
            if end as u64 > max {
                return Err("固件超过选定 Flash 分区".into());
            }
            if ranges.iter().any(|&(a, b)| start < b && end > a) {
                return Err("ELF 加载段重叠".into());
            }
            let data = elf.get(offset..offset + bytes).ok_or("ELF 加载数据越界")?;
            ranges.push((start, end));
            image.resize(image.len().max(end), 0xff);
            image[start..end].copy_from_slice(data);
        }
        if image.is_empty() {
            return Err("ELF 没有可烧录数据".into());
        }
        Ok(image)
    }
}

pub mod flash_usage {
    use super::LayerBytes;
    use serde_json::Value;

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct FlashRegionUsage {
        pub id: String,
        pub used_bytes: u64,
        pub capacity_bytes: u64,
        pub layers: Option<LayerBytes>,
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
            if matches!(core, "cm7" | "rv32") && layout["layers"].is_object() {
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
            let single_core_span = spans.len() == 1 && spans[0].0 == core;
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
                let layers = single_core_span
                    .then(|| LayerBytes::from_value(&image["layerBreakdown"]))
                    .flatten()
                    .filter(|b| b.total() == used_bytes);
                regions.push(FlashRegionUsage {
                    id: id.into(),
                    used_bytes,
                    capacity_bytes: end - start,
                    layers,
                });
            }
        }
        if let Some((start, end)) = bounds(&layout["bootloader"]["loader"]) {
            let mut loader_used = 0u64;
            let mut found = false;
            for artifact in manifest["artifacts"].as_array().into_iter().flatten() {
                if artifact["kind"] == "bootloader-bin"
                    && let (Some(addr), Some(size)) =
                        (artifact["loadAddress"].as_u64(), artifact["size"].as_u64())
                    && addr >= start
                    && addr.checked_add(size).is_some_and(|e| e <= end)
                {
                    loader_used = loader_used.checked_add(size)?;
                    found = true;
                }
            }
            if found && !occupied.iter().any(|&(a, b)| start < b && end > a) {
                occupied.push((start, end));
                regions.push(FlashRegionUsage {
                    id: "loader".into(),
                    used_bytes: loader_used.min(end - start),
                    capacity_bytes: end - start,
                    layers: None,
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
}

pub mod seal {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::{collections::BTreeSet, fs, path::Path};

    fn sha256(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    pub fn rule_provenance(_workspace: &Path) -> Result<Value, String> {
        Ok(json!({
            "rulesVersion":"abd-foc-local",
            "baseRulesVersion":"abd-foc-local",
            "localChangesSha256":"",
            "commit":"local",
            "snapshotSha256":"",
            "sourceWorkspaceDirty":false,
            "files":[]
        }))
    }
    fn verified_file(root: &Path, item: &Value) -> Result<(std::path::PathBuf, Vec<u8>), String> {
        let path = Path::new(item["path"].as_str().ok_or("产物缺少路径")?)
            .canonicalize()
            .map_err(|error| error.to_string())?;
        if path == root || !path.starts_with(root) {
            return Err("构建文件路径越出当前任务目录".into());
        }
        let bytes = fs::read(&path).map_err(|error| error.to_string())?;
        if bytes.len() > 100 * 1024 * 1024 {
            return Err("构建文件超过大小上限".into());
        }
        Ok((path, bytes))
    }

    pub fn seal(
        workspace: &Path,
        output: &Path,
        input: &[u8],
        fingerprint: &str,
        generate_only: bool,
        mut result: Value,
    ) -> Result<Value, String> {
        let output = output.canonicalize().map_err(|error| error.to_string())?;
        let status = if generate_only { "generated" } else { "built" };
        if result["status"] != status || result["manifest"]["projectFingerprint"] != fingerprint {
            return Err("生成器状态或配置指纹与当前任务不一致".into());
        }
        if !generate_only && result["manifest"]["firmwareReady"] != true {
            return Err("编译任务尚未交付完整固件".into());
        }
        let provenance = rule_provenance(workspace)?;
        if provenance["rulesVersion"]
            .as_str()
            .is_none_or(str::is_empty)
        {
            return Err("缺少有效的规则来源清单".into());
        }
        let raw_project: Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
        let project = if crate::project_schema::is_v1(&raw_project) {
            let mut cfg = crate::project_schema::expand_project(&raw_project);
            crate::firmware_policy::initialize(&mut cfg);
            crate::build_view(&cfg)
        } else {
            raw_project
        };
        let artifacts = result["artifacts"].as_array_mut().ok_or("缺少产物列表")?;
        let mut names = BTreeSet::new();
        for artifact in artifacts.iter_mut() {
            let (path, bytes) = verified_file(&output, artifact)?;
            let digest = sha256(&bytes);
            if artifact["size"].as_u64() != Some(bytes.len() as u64) || artifact["sha256"] != digest
            {
                return Err("编译产物大小或摘要不匹配".into());
            }
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or("产物名称无效")?;
            if !names.insert(name.to_owned()) {
                return Err("产物名称重复".into());
            }
            artifact["name"] = name.into();
        }
        if !generate_only {
            let dep = crate::deployment::inspect(&project);
            let shared_memory = crate::communication::enabled(&project, "shared_memory");
            crate::communication::validate(&project)?;
            let platform =
                crate::platforms::for_project(&project).ok_or("当前 MCU 缺少平台适配包")?;
            for core in std::iter::once(platform.control_core.as_str())
                .chain(platform.communication_core.as_deref())
            {
                let is_external = dep.is_core_external(core)
                    || (shared_memory && Some(core) == platform.communication_core.as_deref());
                if is_external {
                    if artifacts.iter().any(|artifact| {
                        artifact["core"] == core && artifact["kind"] != "bootloader-bin"
                    }) {
                        return Err("外部保留核构建不能包含该核的烧录产物".into());
                    }
                    continue;
                }
                if artifacts
                    .iter()
                    .filter(|artifact| artifact["core"] == core && artifact["kind"] == "bin")
                    .count()
                    != 1
                {
                    return Err("缺少目标内核唯一的 BIN".into());
                }
            }
            if artifacts
                .iter()
                .filter(|artifact| artifact["kind"] == "hex")
                .count()
                != 1
            {
                return Err("缺少唯一的合并 HEX".into());
            }
        }
        if !generate_only {
            super::layer_usage::populate_manifest_layers(&output, &mut result["manifest"]);
            result["manifest"]["memoryRegions"] =
                Value::Array(super::memory_usage::collect(&output, &result["manifest"]));
        }
        let manifest = result["manifest"].as_object_mut().ok_or("缺少生成器清单")?;
        if let Some(files) = manifest
            .get_mut("generatedFiles")
            .and_then(Value::as_array_mut)
        {
            if files.len() > 1000 {
                return Err("生成源码数量超过上限".into());
            }
            for source in files {
                let (_, bytes) = verified_file(&output, source)?;
                source["sha256"] = sha256(&bytes).into();
                source["size"] = bytes.len().into();
            }
        }
        for (key, value) in json!({
            "configRulesVersion":provenance["rulesVersion"],
            "baseRulesVersion":provenance["baseRulesVersion"],
            "localRulesChangesSha256":provenance["localChangesSha256"],
            "sourceCommit":provenance["commit"],
            "sourceSnapshotSha256":provenance["snapshotSha256"],
            "sourceWorkspaceDirty":provenance["sourceWorkspaceDirty"],
            "configSha256":sha256(input),
            "buildId":output.file_name().and_then(|name|name.to_str()).ok_or("构建标识无效")?,
            "hardwareVerified":false,
            "validation":if generate_only{"source-generated-not-compiled"}else{"cross-compiled-not-hardware-tested"}
        }).as_object().unwrap() {
            manifest.insert(key.to_owned(), value.clone());
        }
        let manifest_path = output.join("build/manifest.json");
        if let Some(parent) = manifest_path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let manifest_bytes =
            serde_json::to_vec_pretty(&result["manifest"]).map_err(|error| error.to_string())?;
        fs::write(&manifest_path, &manifest_bytes).map_err(|error| error.to_string())?;
        result["artifacts"].as_array_mut().unwrap().push(json!({"name":"manifest.json","path":manifest_path,"kind":"manifest","size":manifest_bytes.len(),"sha256":sha256(&manifest_bytes)}));
        Ok(result)
    }
}
