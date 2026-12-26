use crate::{
    compiler::sha256,
    compiler_foc::{Runner, external},
    generator::{array, text},
};
use object::read::archive::ArchiveFile;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

const FORMAT: &str = "abd-firmware-layer/1";
pub const LAYERS: [(&str, &str); 3] = crate::execution::LAYERS;

pub(crate) fn module_layer(id: &str) -> &'static str {
    match crate::configuration::module(id)["layer"].as_str() {
        Some("algo") => "algo",
        Some("app") => "app",
        _ => "hw",
    }
}

pub(crate) struct Package {
    pub document: Value,
    archives: BTreeMap<String, Vec<u8>>,
}

fn title(layer: &str) -> &str {
    LAYERS
        .iter()
        .find(|(id, _)| *id == layer)
        .map_or(layer, |(_, title)| title)
}

fn safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && matches!(
            Path::new(name).components().collect::<Vec<_>>().as_slice(),
            [Component::Normal(_)]
        )
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    if fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len()
        > limit
    {
        return Err(format!("层包文件过大: {}", path.display()));
    }
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn summary(path: &Path, layer: &str) -> Result<Value, String> {
    parse_summary(&read_limited(path, 1024 * 1024)?, layer)
}

fn parse_summary(bytes: &[u8], layer: &str) -> Result<Value, String> {
    let document: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("层包清单无效: {e}"))?;
    if document["format"] != FORMAT
        || document["layer"] != layer
        || text(&document["version"]).is_empty()
        || document["contract"].as_object().is_none()
        || array(&document["archives"]).is_empty()
        || array(&document["archives"]).len() > 16
    {
        return Err(format!("请选择有效的{}编译包", title(layer)));
    }
    Ok(document)
}

pub fn selection(path: &Path, layer: &str) -> Result<Value, String> {
    let path = path.canonicalize().map_err(|e| e.to_string())?;
    let bytes = read_limited(&path, 1024 * 1024)?;
    let document = parse_summary(&bytes, layer)?;
    Ok(
        json!({"path":external(&path),"manifestSha256":sha256(&bytes),"version":document["version"]}),
    )
}

pub(crate) fn load(project: &Value) -> Result<BTreeMap<String, Package>, String> {
    let mut packages = BTreeMap::new();
    for (layer, _) in LAYERS {
        let selected = &project["build"]["layerPackages"][layer];
        if selected.is_null() {
            continue;
        }
        let path = text(&selected["path"]);
        let path = Path::new(path)
            .canonicalize()
            .map_err(|e| format!("{}编译包: {e}", title(layer)))?;
        let bytes = read_limited(&path, 1024 * 1024)?;
        let document = parse_summary(&bytes, layer)?;
        if selected["manifestSha256"] != sha256(&bytes)
            || selected["version"] != document["version"]
        {
            return Err(format!(
                "{}编译包在选择后已改变, 请重新选择该版本",
                title(layer)
            ));
        }
        let mut archives = BTreeMap::new();
        for entry in array(&document["archives"]) {
            let core = text(&entry["core"]);
            let name = text(&entry["file"]);
            if !safe_name(core)
                || core.len() > 64
                || !safe_name(name)
                || archives.contains_key(core)
            {
                return Err("层包包含无效或重复的内核与归档路径".into());
            }
            let root = path.parent().unwrap();
            let archive = root.join(name).canonicalize().map_err(|e| e.to_string())?;
            if !archive.starts_with(root) {
                return Err("层包归档不在包目录内".into());
            }
            let bytes = read_limited(&archive, 128 * 1024 * 1024)?;
            if entry["sha256"] != sha256(&bytes) {
                return Err(format!("{}归档校验失败: {name}", title(layer)));
            }
            members(&bytes)?;
            archives.insert(core.to_owned(), bytes);
        }
        packages.insert(layer.to_owned(), Package { document, archives });
    }
    Ok(packages)
}

fn members(bytes: &[u8]) -> Result<Vec<(String, &[u8])>, String> {
    let archive = ArchiveFile::parse(bytes).map_err(|e| format!("层包归档损坏: {e}"))?;
    if archive.is_thin() {
        return Err("层包必须包含完整目标文件, 不能引用包外文件".into());
    }
    let mut names = BTreeSet::new();
    let mut result = Vec::new();
    for member in archive.members() {
        let member = member.map_err(|e| e.to_string())?;
        let name = std::str::from_utf8(member.name()).map_err(|e| e.to_string())?;
        if !safe_name(name)
            || !name.ends_with(".o")
            || !names.insert(name.to_owned())
            || names.len() > 4096
        {
            return Err("层包归档包含无效, 重复或过多的目标文件".into());
        }
        result.push((
            name.to_owned(),
            member.data(bytes).map_err(|e| e.to_string())?,
        ));
    }
    if result.is_empty() {
        return Err("层包归档为空".into());
    }
    Ok(result)
}

impl Package {
    pub(crate) fn check(&self, contract: &Value, cores: &BTreeSet<String>) -> Result<(), String> {
        let layer = title(text(&self.document["layer"]));
        for (key, description) in [
            ("target", "MCU 型号"),
            ("compiler", "编译器或浮点 ABI"),
            ("configuration", "工程配置"),
            ("interfaces", "模块接口"),
            ("sdk", "平台 SDK 接口"),
        ] {
            if self.document["contract"][key] != contract[key] {
                return Err(format!(
                    "{layer}编译包与当前{description}不兼容, 请重新编译该层或选择匹配的版本"
                ));
            }
        }
        if self.archives.keys().cloned().collect::<BTreeSet<_>>() != *cores {
            return Err(format!("{layer}编译包的目标核与本次装配不一致"));
        }
        Ok(())
    }

    pub(crate) fn extract(
        &self,
        root: &Path,
        layer: &str,
        core: &str,
    ) -> Result<Vec<PathBuf>, String> {
        let Some(bytes) = self.archives.get(core) else {
            return Ok(Vec::new());
        };
        let directory = root
            .join("build/layers")
            .join(layer)
            .join(core)
            .join("objects");
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        members(bytes)?
            .into_iter()
            .map(|(name, bytes)| {
                let path = directory.join(name);
                crate::generator::write(&path, bytes)?;
                Ok(path)
            })
            .collect()
    }

    pub(crate) fn copy_archive(
        &self,
        root: &Path,
        layer: &str,
        core: &str,
    ) -> Result<Value, String> {
        let bytes = self.archives.get(core).ok_or("层包缺少目标核")?;
        let directory = root.join("build/layers").join(layer);
        let name = format!("{layer}_{core}.a");
        crate::generator::write(&directory.join(&name), bytes)?;
        Ok(json!({"core":core,"file":name,"sha256":sha256(bytes),"bytes":bytes.len()}))
    }
}

fn hash_directory(
    root: &Path,
    directory: &Path,
    hashes: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    for entry in fs::read_dir(directory).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.is_dir() {
            hash_directory(root, &path, hashes)?;
        } else if path.extension().is_some_and(|e| e == "h") {
            hash_interface(root, &path, hashes)?;
        }
    }
    Ok(())
}

fn hash_interface(
    root: &Path,
    path: &Path,
    hashes: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let name = path
        .strip_prefix(root)
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    if hashes.contains_key(&name) {
        return Ok(());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    hashes.insert(name, sha256(&bytes));
    for line in String::from_utf8_lossy(&bytes).lines() {
        if let Some(include) = line
            .trim()
            .strip_prefix("#include \"")
            .and_then(|s| s.strip_suffix('"'))
            && include.ends_with(".inc")
        {
            let dependency = path
                .parent()
                .unwrap()
                .join(include)
                .canonicalize()
                .map_err(|e| e.to_string())?;
            if !dependency.starts_with(root) {
                return Err("模块接口包含包目录外的片段".into());
            }
            hash_interface(root, &dependency, hashes)?;
        }
    }
    Ok(())
}

pub(crate) fn contract(
    root: &Path,
    project: &Value,
    selected: &Value,
    sdk: &Path,
    sdk_include_dirs: &[PathBuf],
) -> Result<Value, String> {
    let mut configuration = project.clone();
    configuration["build"] = Value::Null;
    configuration["layerVersions"] = Value::Null;
    let mut interfaces = BTreeMap::new();
    hash_directory(root, &root.join("firmware"), &mut interfaces)?;
    let mut sdk_headers = BTreeMap::new();
    for directory in sdk_include_dirs {
        hash_directory(sdk, directory, &mut sdk_headers)?;
    }
    Ok(json!({"target":project["target"]["mcu"],
        "compiler":{"driver":selected["driver"],"version":selected["version"],"target":selected["target"],"floatAbi":"hard","lto":project["build"]["lto"]},
        "configuration":crate::model::configuration_fingerprint(&configuration),
        "interfaces":sha256(&serde_json::to_vec(&interfaces).unwrap()),
        "sdk":sha256(&serde_json::to_vec(&sdk_headers).unwrap())}))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn create_archive(
    runner: &Runner<'_>,
    file_cache: &crate::incremental::FileHashCache,
    full: bool,
    archiver: &Path,
    archiver_key: &str,
    arm: bool,
    root: &Path,
    layer: &str,
    core: &str,
    objects: &[PathBuf],
) -> Result<Value, String> {
    let directory = root.join("build/layers").join(layer);
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let name = format!("{layer}_{core}.a");
    let destination = directory.join(&name);
    let sig_path = directory.join(format!("{layer}_{core}.a.sig"));
    let mode_flag: String = if arm { "--create" } else { "rcs" }.into();
    let mut record_args = vec![mode_flag.clone(), external(&destination)];
    record_args.extend(objects.iter().map(|p| external(p)));
    if let Some(first_obj) = objects.first()
        && !full
        && crate::incremental::is_link_up_to_date(
            file_cache,
            &destination,
            &destination,
            &sig_path,
            archiver_key,
            &record_args,
            first_obj,
            objects,
        )
    {
        runner.record(archiver, &record_args);
        let bytes = fs::read(&destination).map_err(|e| e.to_string())?;
        return Ok(json!({"core":core,"file":name,"sha256":sha256(&bytes),"bytes":bytes.len()}));
    }
    crate::incremental::invalidate(&sig_path)?;
    let temporary = directory.join(format!("{}.a", uuid::Uuid::new_v4()));
    let mut args = vec![mode_flag, external(&temporary)];
    args.extend(objects.iter().map(|p| external(p)));
    runner.run(archiver, args)?;
    let bytes = fs::read(&temporary).map_err(|e| e.to_string())?;
    members(&bytes)?;
    fs::write(&destination, &bytes).map_err(|e| e.to_string())?;
    fs::remove_file(temporary).map_err(|e| e.to_string())?;
    if let Some(first_obj) = objects.first() {
        crate::incremental::save_link_signature(
            file_cache,
            &sig_path,
            archiver_key,
            &record_args,
            first_obj,
            objects,
        );
    }
    Ok(json!({"core":core,"file":name,"sha256":sha256(&bytes),"bytes":bytes.len()}))
}

pub(crate) fn write_package(
    root: &Path,
    layer: &str,
    contract: &Value,
    library: &Value,
    archives: &[Value],
    imported: Option<&Package>,
) -> Result<Value, String> {
    let directory = root.join("build/layers").join(layer);
    let document = json!({"format":FORMAT,"layer":layer,
        "version":imported.map_or(&library["version"], |p| &p.document["version"]),
        "codeLibrary":imported.map_or(library, |p| &p.document["codeLibrary"]),
        "contract":contract,"archives":archives});
    let path = directory.join(format!("{layer}.abdlayer.json"));
    let bytes = serde_json::to_vec_pretty(&document).map_err(|e| e.to_string())?;
    crate::generator::write(&path, &bytes)?;
    Ok(
        json!({"kind":"layer-package","layer":layer,"path":path,"sha256":sha256(&bytes),"size":bytes.len(),"version":document["version"],"reused":imported.is_some()}),
    )
}

pub(crate) fn write_identity(root: &Path, build_id: &str) -> Result<PathBuf, String> {
    let values = (0..32)
        .map(|i| format!("0x{}", &build_id[i * 2..i * 2 + 2]))
        .collect::<Vec<_>>()
        .join(",");
    crate::generator::write(
        &root.join("firmware/s2_hardware/board/config/build_identity.h"),
        "#ifndef BUILD_IDENTITY_H\n#define BUILD_IDENTITY_H\n#include <stdint.h>\nvoid firmware_build_identity(uint8_t output[32]);\n#endif\n",
    )?;
    let source = root.join("build/build_identity.c");
    crate::generator::write(
        &source,
        format!(
            "#include \"build_identity.h\"\nvoid firmware_build_identity(uint8_t output[32]) {{\n    static const uint8_t identity[32] = {{{values}}};\n    for (unsigned i = 0; i < 32; ++i)\n        output[i] = identity[i];\n}}\n"
        ),
    )?;
    Ok(source)
}

#[cfg(test)]
mod ownership {
    use super::module_layer;

    #[test]
    fn package_layer_follows_the_execution_catalog() {
        for module in crate::configuration::items(&crate::configuration::catalog()["modules"]) {
            let id = module["id"].as_str().unwrap();
            assert_eq!(module_layer(id), module["layer"].as_str().unwrap(), "{id}");
        }
        assert_eq!(module_layer("common"), "hw");
        assert_eq!(module_layer("actuator"), "hw");
    }
}
