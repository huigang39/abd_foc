//! Select an existing folder or install one ZIP without changing the active package on failure.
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
    let mut installed = String::new();
    install(
        source,
        &paths::data_directory().join("packages"),
        detect,
        |(id, root)| {
            paths::BuildPaths::activate(&id, root, None)?;
            installed = id;
            Ok(())
        },
    )?;
    Ok(format!("已导入 {}", super::updates::label(&installed)))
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
        0 => Err("未找到有效的源码库、平台 SDK 或 EtherCAT SSC，请检查文件是否完整".into()),
        _ => Err("检测到多个平台，请分别选择各平台 SDK 目录或 ZIP".into()),
    }
}

pub(super) fn install_component(
    id: &str,
    source: &Path,
    version: Option<paths::ComponentVersion>,
) -> Result<String, String> {
    let store = paths::data_directory().join("packages").join(id);
    let activate = |root| paths::BuildPaths::activate(id, root, version);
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
            let platform = crate::platforms::registry()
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
            .map_err(|e| format!("{} SDK 导入失败，{e}", platform.name))?;
            format!("{} SDK", platform.name)
        }
    };
    Ok(format!("已导入{label}"))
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
    extract(source, staging.path()).map_err(|e| format!("无法解压 ZIP，{e}"))?;
    // Accept the package root directly, or a single enclosing release directory.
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
        return Err(io::Error::other("压缩包为空、文件过多或数据重叠"));
    }
    let mut remaining = 4_u64 * 1024 * 1024 * 1024;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let name = entry.name().replace('\\', "/");
        let path = Path::new(&name);
        if entry.is_symlink()
            || entry.enclosed_name().is_none()
            || name.contains(':')
            || path
                .components()
                .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(io::Error::other(format!("不支持的链接或路径 {name}")));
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
        let src = archive(tmp.path(), &["codebase/library.json"]);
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
