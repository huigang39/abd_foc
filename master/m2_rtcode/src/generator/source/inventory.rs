use crate::generator::{array, text, write_json};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn source_path(file: &Value, firmware: &Path) -> Option<PathBuf> {
    let path = Path::new(text(&file["path"])).canonicalize().ok()?;
    (path.starts_with(firmware)
        && path.is_file()
        && (matches!(
            path.extension().and_then(|s| s.to_str()),
            Some("c" | "h" | "s" | "ld" | "sct" | "inc")
        ) || path
            .file_name()
            .is_some_and(|name| name == "configuration.json")))
    .then_some(path)
}

pub(crate) fn reconcile(root: &Path, files: &[Value]) -> Result<(), String> {
    let firmware = root
        .join("firmware")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let inventory = root.join("build/reports/source-inventory.json");
    let current: BTreeSet<_> = files
        .iter()
        .filter_map(|f| source_path(f, &firmware))
        .collect();

    for previous in [inventory.clone(), root.join("build/reports/manifest.json")]
        .into_iter()
        .filter(|path| path.is_file())
    {
        let previous: Value =
            serde_json::from_slice(&std::fs::read(previous).map_err(|e| e.to_string())?)
                .map_err(|e| format!("旧生成文件清单无效: {e}"))?;
        for file in array(&previous["generatedFiles"]) {
            let Some(path) = source_path(file, &firmware) else {
                continue;
            };
            if current.contains(&path) {
                continue;
            }
            std::fs::remove_file(&path)
                .map_err(|e| format!("无法移除旧生成文件 {}: {e}", path.display()))?;

            let mut parent = path.parent();
            while let Some(directory) =
                parent.filter(|p| *p != firmware && p.starts_with(&firmware))
            {
                if std::fs::remove_dir(directory).is_err() {
                    break;
                }
                parent = directory.parent();
            }
        }
    }
    write_json(
        &inventory,
        &json!({"schemaVersion":1,"generatedFiles":current.iter().map(|p| json!({"path":p})).collect::<Vec<_>>()}),
    )
}
