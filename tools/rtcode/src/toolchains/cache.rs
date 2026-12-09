use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub(super) fn path(root: &Path) -> PathBuf {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    abd_core::paths::data_directory()
        .join("toolchains")
        .join(format!("{}.json", super::path_id("workspace", &root)))
}

fn bundle(root: &Path) -> String {
    crate::compiler::sha256(
        &fs::read(root.join("runtime/build-environment.json")).unwrap_or_default(),
    )
}

pub(super) fn load(path: &Path, root: &Path) -> Option<Vec<Value>> {
    if fs::metadata(path).ok()?.len() > 2 * 1024 * 1024 {
        return None;
    }
    let saved: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    if saved["format"] != "abd-toolchains/2" || saved["bundle"] != bundle(root) {
        return None;
    }
    let mut items = saved["items"].as_array()?.clone();
    for item in &mut items {
        if item["id"].as_str()?.is_empty()
            || item["version"].as_str()?.is_empty()
            || item["driver"].as_str()?.is_empty()
        {
            return None;
        }
        let executable = item["executable"].as_str()?.to_owned();
        if !Path::new(&executable).is_file() {
            item["supported"] = false.into();
            item["reason"] =
                format!("已缓存的编译器文件不存在：{executable}。请点击“重新扫描”后选择可用安装。")
                    .into();
        }
    }
    Some(items)
}

pub(super) fn save(path: &Path, root: &Path, items: &[Value]) -> Result<(), String> {
    let parent = path.parent().ok_or("编译器缓存目录无效。")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temp = parent.join(format!(".toolchains-{}.tmp", uuid::Uuid::new_v4()));
    let bytes = serde_json::to_vec(
        &json!({"format":"abd-toolchains/2", "bundle":bundle(root), "items":items}),
    )
    .map_err(|error| error.to_string())?;
    let result = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|error| format!("无法保存本机编译器列表：{}。{error}", path.display()))
}
