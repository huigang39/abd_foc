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
    let path = Path::new(item["path"].as_str().ok_or("产物缺少路径。")?)
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if path == root || !path.starts_with(root) {
        return Err("构建文件路径越出当前任务目录。".into());
    }
    let bytes = fs::read(&path).map_err(|error| error.to_string())?;
    if bytes.len() > 100 * 1024 * 1024 {
        return Err("构建文件超过大小上限。".into());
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
        return Err("生成器状态或配置指纹与当前任务不一致。".into());
    }
    if !generate_only && result["manifest"]["firmwareReady"] != true {
        return Err("编译任务尚未交付完整固件。".into());
    }
    let provenance = rule_provenance(workspace)?;
    if provenance["rulesVersion"]
        .as_str()
        .is_none_or(str::is_empty)
    {
        return Err("缺少有效的规则来源清单。".into());
    }
    let project: Value = serde_json::from_slice(input).map_err(|e| e.to_string())?;
    let artifacts = result["artifacts"].as_array_mut().ok_or("缺少产物列表。")?;
    let mut names = BTreeSet::new();
    for artifact in artifacts.iter_mut() {
        let (path, bytes) = verified_file(&output, artifact)?;
        let digest = sha256(&bytes);
        if artifact["size"].as_u64() != Some(bytes.len() as u64) || artifact["sha256"] != digest {
            return Err("编译产物大小或摘要不匹配。".into());
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("产物名称无效。")?;
        if !names.insert(name.to_owned()) {
            return Err("产物名称重复。".into());
        }
        artifact["name"] = name.into();
    }
    if !generate_only {
        let shared_memory = abd_core::communication::enabled(&project, "shared_memory");
        abd_core::communication::validate(&project)?;
        let platform =
            abd_core::platforms::for_project(&project).ok_or("当前 MCU 缺少平台适配包。")?;
        for core in std::iter::once(platform.control_core.as_str())
            .chain(platform.communication_core.as_deref())
        {
            if shared_memory && Some(core) == platform.communication_core.as_deref() {
                if artifacts.iter().any(|artifact| artifact["core"] == core) {
                    return Err("共享内存构建不能包含已有通信核的烧录产物。".into());
                }
                continue;
            }
            if artifacts
                .iter()
                .filter(|artifact| artifact["core"] == core && artifact["kind"] == "bin")
                .count()
                != 1
            {
                return Err("缺少目标内核唯一的 BIN。".into());
            }
        }
        if artifacts
            .iter()
            .filter(|artifact| artifact["kind"] == "hex")
            .count()
            != 1
        {
            return Err("缺少唯一的合并 HEX。".into());
        }
    }
    let manifest = result["manifest"]
        .as_object_mut()
        .ok_or("缺少生成器清单。")?;
    if let Some(files) = manifest
        .get_mut("generatedFiles")
        .and_then(Value::as_array_mut)
    {
        if files.len() > 1000 {
            return Err("生成源码数量超过上限。".into());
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
        "buildId":output.file_name().and_then(|name|name.to_str()).ok_or("构建标识无效。")?,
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
