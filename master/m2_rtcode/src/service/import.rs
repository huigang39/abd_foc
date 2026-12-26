use crate::{compiler::sdk, paths};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

pub(super) fn build_dependency(params: &Value) -> Result<String, String> {
    let source = Path::new(
        params["path"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("请选择目录或 ZIP 文件")?,
    );
    match params["op"].as_str() {
        Some("set_codebase") => return install_component("codebase", source, None),
        Some("set_sdk") => {
            if let Some(id) = params["platformId"].as_str().filter(|s| !s.is_empty()) {
                return install_component(id, source, None);
            }
        }
        _ => {}
    }
    let installed = install_detected(source, |_| Ok(None))?;
    Ok(format!("已导入 {}", super::updates::label(&installed)))
}

pub(super) fn install_detected(
    source: &Path,
    choose: impl FnOnce(&str) -> Result<Option<paths::ComponentVersion>, String>,
) -> Result<String, String> {
    let mut installed = String::new();
    install(
        source,
        &paths::data_directory().join("packages"),
        detect,
        |(id, root)| {
            let version = component_version(&id, &root, choose(&id)?);
            paths::BuildPaths::activate(&id, root, version)?;
            installed = id;
            Ok(())
        },
    )?;
    Ok(installed)
}

pub(super) fn component_version(
    id: &str,
    root: &Path,
    recorded: Option<paths::ComponentVersion>,
) -> Option<paths::ComponentVersion> {
    if let Some(version) = rt_shared::updates::sdk_version(id, root) {
        return Some(paths::ComponentVersion {
            version,
            ..recorded.unwrap_or_default()
        });
    }
    if recorded.is_some() || matches!(id, "stm32h7" | "hpm5e" | "psc3") {
        return recorded;
    }
    let label = if id == "codebase" {
        let doc: Value = serde_json::from_slice(&fs::read(root.join("library.json")).ok()?).ok()?;
        doc["version"].as_str().map(str::to_owned)
    } else {
        None
    };
    let version = label.or_else(|| {
        root.file_name()?
            .to_str()
            .filter(|s| !s.starts_with("pkg-"))
            .map(str::to_owned)
    })?;
    Some(paths::ComponentVersion {
        version,
        sha256: String::new(),
    })
}

pub(super) fn switch_component(id: &str, key: &Value) -> Result<String, String> {
    let config = paths::BuildPaths::load();
    let target = if key.is_null() {
        config.previous.get(id)
    } else {
        let requested = key.as_str().ok_or("版本标识无效")?;
        config
            .saved_versions(id)
            .into_iter()
            .find(|v| v.key(id) == requested)
    }
    .filter(|v| v.root.is_dir())
    .ok_or("所选版本已不可用, 保留当前组件")?;
    install_component(id, &target.root, target.version.clone())?;
    Ok(format!("已切换 {} 版本", super::updates::label(id)))
}

fn detect(root: &Path) -> Result<(String, PathBuf), String> {
    if paths::normalize_codebase_dir(root).is_ok() {
        return validate_library(root).map(|path| ("codebase".into(), path));
    }
    let mut matches = Vec::new();
    if let Ok(path) = sdk::validate_ssc_dir(root) {
        matches.push(("ethercat-ssc".into(), path));
    }
    for platform in &crate::platforms::registry().platforms {
        if let Ok(path) = sdk::validate_for_platform(platform, root) {
            matches.push((platform.id.clone(), path));
        }
    }
    match matches.len() {
        1 => Ok(matches.pop().unwrap()),
        0 => Err("未找到有效的源码库, 平台 SDK 或 EtherCAT SSC, 请检查文件是否完整".into()),
        _ => Err("检测到多个平台, 请分别选择各平台 SDK 目录或 ZIP".into()),
    }
}

pub(super) fn install_component(
    id: &str,
    source: &Path,
    version: Option<paths::ComponentVersion>,
) -> Result<String, String> {
    let store = paths::data_directory().join("packages").join(id);
    let activate = |root: PathBuf| {
        let version = component_version(id, &root, version);
        paths::BuildPaths::activate(id, root, version)
    };
    let label = match id {
        "codebase" => {
            install(source, &store, validate_library, activate)?;
            super::updates::label(id).to_owned()
        }
        "ethercat-ssc" => {
            install(source, &store, sdk::validate_ssc_dir, activate)?;
            "EtherCAT SSC".to_owned()
        }
        _ => {
            let reg = crate::platforms::registry();
            let platform = reg
                .platforms
                .iter()
                .find(|p| p.id == id)
                .ok_or("不支持的 SDK")?;
            install(
                source,
                &store,
                |path| sdk::validate_for_platform(platform, path),
                activate,
            )
            .map_err(|e| format!("{} SDK 导入失败, {e}", platform.name))?;
            format!("{} SDK", platform.name)
        }
    };
    Ok(format!("已导入 {label}"))
}

fn validate_library(dir: &Path) -> Result<PathBuf, String> {
    let root = paths::normalize_codebase_dir(dir)?;
    crate::generator::foc::library_identity(&root)?;
    Ok(root)
}

fn install<T>(
    source: &Path,
    store: &Path,
    validate: impl Fn(&Path) -> Result<T, String>,
    activate: impl FnOnce(T) -> Result<(), String>,
) -> Result<(), String> {
    if source.is_dir() {
        return activate(validate(source)?);
    }
    if !source.is_file()
        || !source
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Err("请选择存在的目录或 ZIP 文件".into());
    }
    fs::create_dir_all(store).map_err(|e| e.to_string())?;
    let staging = tempfile::Builder::new()
        .prefix("pkg-")
        .tempdir_in(store)
        .map_err(|e| e.to_string())?;
    extract(source, staging.path()).map_err(|e| format!("无法解压 ZIP, {e}"))?;
    let mut candidate = staging.path().to_owned();
    let mut result = validate(&candidate);
    for _ in 0..4 {
        if result.is_ok() || candidate.join("library.json").is_file() {
            break;
        }
        let mut dirs = fs::read_dir(&candidate)
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter(|e| e.file_name() != "__MACOSX" && e.path().is_dir());
        let Some(dir) = dirs.next() else { break };
        if dirs.next().is_some() {
            break;
        }
        candidate = dir.path();
        result = validate(&candidate);
    }
    activate(result?)?;
    let _ = staging.keep();
    Ok(())
}

fn extract(source: &Path, destination: &Path) -> io::Result<()> {
    let mut archive = zip::ZipArchive::new(fs::File::open(source)?)?;
    if archive.is_empty() || archive.len() > 100_000 || archive.has_overlapping_files()? {
        return Err(io::Error::other("压缩包为空, 文件过多或数据重叠"));
    }
    let mut remaining = 4_u64 * 1024 * 1024 * 1024;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let name = entry.name().replace('\\', "/");
        let path = Path::new(&name);
        if entry.is_symlink() {
            return Err(io::Error::other(format!(
                "组件包中不能包含符号链接: {name}"
            )));
        }
        if entry.enclosed_name().is_none()
            || name.contains(':')
            || path.components().any(|c| match c {
                Component::CurDir => false,
                Component::Normal(seg) => {
                    let seg = seg.to_string_lossy();
                    seg.ends_with(['.', ' ']) || rt_shared::fs_util::is_windows_reserved_name(&seg)
                }
                _ => true,
            })
        {
            return Err(io::Error::other(format!("组件包中的文件路径无效: {name}")));
        }
        let out = destination.join(path);
        if entry.is_dir() {
            fs::create_dir_all(out)?;
            continue;
        }
        let size = entry.size();
        remaining = remaining
            .checked_sub(size)
            .ok_or_else(|| io::Error::other("解压后超过 4 GiB"))?;
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::File::create_new(out)?;
        if io::copy(&mut entry.take(size + 1), &mut file)? != size {
            return Err(io::Error::other(format!("文件长度不符 {name}")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn archive(root: &Path, files: &[&str]) -> PathBuf {
        let source = root.join("测试组件.ZIP");
        let mut zip = zip::ZipWriter::new(fs::File::create(&source).unwrap());
        for file in files {
            zip.start_file(*file, SimpleFileOptions::default()).unwrap();
            zip.write_all(b"example").unwrap();
        }
        zip.finish().unwrap();
        source
    }

    #[test]
    fn sdk_metadata_supersedes_package_labels_without_losing_the_digest() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        assert!(component_version("hpm5e", root, None).is_none());
        fs::write(
            root.join("VERSION"),
            "VERSION_MAJOR=1\nVERSION_MINOR=14\nPATCHLEVEL=2",
        )
        .unwrap();
        let old = paths::ComponentVersion {
            version: "0.0.1".into(),
            sha256: "a".repeat(64),
        };
        let installed = component_version("hpm5e", root, Some(old.clone())).unwrap();
        assert_eq!(installed.version, "1.14.2");
        assert_eq!(installed.sha256, old.sha256);
        let local = component_version("hpm5e", root, None).unwrap();
        assert_eq!(local.version, installed.version);
        assert!(local.sha256.is_empty());
        assert_eq!(
            component_version("codebase", root, Some(old))
                .unwrap()
                .version,
            "0.0.1"
        );
    }

    #[test]
    fn directory_and_nested_zip_can_be_installed_independently() {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("packages");
        let src = archive(
            tmp.path(),
            &["release/ssc/ecat_def.h", "release/ssc/ecatslv.c"],
        );
        let mut roots = vec![];
        for _ in 0..2 {
            install(&src, &store, sdk::validate_ssc_dir, |root| {
                roots.push(root);
                Ok(())
            })
            .unwrap();
        }
        assert_ne!(roots[0], roots[1]);
        for root in &roots {
            assert!(root.join("ecatslv.c").is_file());
            install(root, &store, sdk::validate_ssc_dir, |selected| {
                assert_eq!(selected, *root);
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(fs::read_dir(store).unwrap().count(), 2);
    }

    #[test]
    fn component_archives_preserve_dotfiles_at_any_depth() {
        let tmp = tempfile::tempdir().unwrap();
        let files = [".clang-format", "slave/.clang-format", ".config/sdk.json"];
        let src = archive(tmp.path(), &files);
        let dest = tmp.path().join("unpacked");
        extract(&src, &dest).unwrap();
        for file in files {
            assert_eq!(fs::read(dest.join(file)).unwrap(), b"example");
        }
    }

    #[test]
    fn dotfiles_cannot_be_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("link.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&src).unwrap());
        zip.add_symlink(".clang-format", "outside", SimpleFileOptions::default())
            .unwrap();
        zip.finish().unwrap();
        let error = extract(&src, tmp.path()).unwrap_err();
        assert!(error.to_string().contains("符号链接"));
    }

    #[test]
    fn rejected_zips_leave_no_partial_installation() {
        let tmp = tempfile::tempdir().unwrap();
        let store = tmp.path().join("packages");
        for name in [
            "../outside",
            r"..\outside",
            "/absolute",
            "C:stream",
            "foo:bar",
            "a/../file",
            "../.clang-format",
            "slave/CON.txt",
            "NUL",
            "a/.../file",
            "a/trailing.",
            "a/trailing ",
        ] {
            let src = archive(tmp.path(), &[name]);
            assert!(
                install(
                    &src,
                    &store,
                    |p| Ok(p.to_owned()),
                    |_| panic!("activated invalid archive")
                )
                .is_err()
            );
            assert_eq!(fs::read_dir(&store).unwrap().count(), 0);
        }
        let src = archive(tmp.path(), &["slave/library.json"]);
        assert!(
            install(&src, &store, validate_library, |_| panic!(
                "activated invalid library"
            ))
            .is_err()
        );
        assert!(
            install(
                &src,
                &store,
                |p| Ok(p.to_owned()),
                |_| Err("write failed".into())
            )
            .is_err()
        );
        assert_eq!(fs::read_dir(store).unwrap().count(), 0);
    }
}
