use super::*;
use std::fs;

pub(super) fn read(root: &Path) -> Result<Platform, String> {
    let path = contained(root, "platform.json")?;
    if fs::metadata(&path).map_err(|e| e.to_string())?.len() > 4 * 1024 * 1024 {
        return Err("平台描述文件过大。".into());
    }
    let mut platform: Platform =
        serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
            .map_err(|e| format!("平台描述格式无效：{e}"))?;
    platform.validate()?;
    if platform.backend != Backend::Gcc {
        return Err("外部平台包须使用通用 GCC 构建接口。".into());
    }
    if platform.mcus.is_empty() {
        return Err("平台适配包缺少匹配的 MCU 能力定义。".into());
    }
    platform.root = Some(root.canonicalize().map_err(|e| e.to_string())?);
    let build = platform.build.as_ref().unwrap();
    for path in build
        .sources
        .iter()
        .map(|s| &s.path)
        .chain(std::iter::once(&build.linker))
        .chain(build.armclang.iter().map(|a| &a.linker))
    {
        if !platform.source(path)?.is_file() {
            return Err(format!("缺少平台文件：{path}"));
        }
    }
    for path in &build.include_dirs {
        if !platform.source(path)?.is_dir() {
            return Err(format!("缺少头文件目录：{path}"));
        }
    }
    Ok(platform)
}

pub fn install(source: &Path, destination: &Path) -> Result<String, String> {
    let platform = read(source)?;
    let current = Registry::load(destination);
    current.check_unique(&platform)?;
    let files = package_files(source)?;
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    let destination = destination.canonicalize().map_err(|e| e.to_string())?;
    let target = destination.join(&platform.id);
    if target.exists() {
        return Err("同名平台包已经存在。".into());
    }

    let staging = tempfile::Builder::new()
        .prefix(".install-")
        .tempdir_in(&destination)
        .map_err(|e| e.to_string())?;
    for (from, relative) in files {
        let to = staging.path().join(relative);
        fs::create_dir_all(to.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::copy(from, to).map_err(|e| e.to_string())?;
    }
    read(staging.path())?;
    fs::rename(staging.path(), &target).map_err(|e| e.to_string())?;
    Ok(format!("已安装 {}，重启后可选择。", platform.name))
}

pub fn package_files(root: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    fn visit(
        root: &Path,
        dir: &Path,
        depth: usize,
        files: &mut Vec<(PathBuf, PathBuf)>,
        bytes: &mut u64,
    ) -> Result<(), String> {
        if depth > 16 {
            return Err("平台包目录层级过深。".into());
        }
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let canonical = path.canonicalize().map_err(|e| e.to_string())?;
            if entry.file_type().map_err(|e| e.to_string())?.is_symlink()
                || !canonical.starts_with(root)
                || canonical != path
            {
                return Err("平台包不能包含符号链接或目录联接。".into());
            }
            if path.is_dir() {
                visit(root, &path, depth + 1, files, bytes)?;
            } else {
                *bytes += fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if files.len() >= 1024 || *bytes > 32 * 1024 * 1024 {
                    return Err("平台包超过 1024 个文件或 32 MiB，请将厂商 SDK 单独安装。".into());
                }
                let relative = path
                    .strip_prefix(root)
                    .map_err(|e| e.to_string())?
                    .to_path_buf();
                if !matches!(
                    path.extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .as_str(),
                    "c" | "h" | "s" | "ld" | "json" | "txt" | "md" | "inc"
                ) {
                    return Err(format!("平台包包含不支持的文件：{}", relative.display()));
                }
                files.push((path, relative));
            }
        }
        Ok(())
    }
    visit(&root, &root, 0, &mut files, &mut 0)?;
    files.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(files)
}
