pub mod drivers;
pub mod foc;
pub mod sdk;
pub(crate) mod generic;
pub(crate) mod hpm;
pub(crate) use rtcode_engine::{incremental, workers};
pub use rtcode_engine::process;
mod progress;
mod stm32;
pub mod toolchains;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

fn artifact(path: &Path, kind: &str, extra: Value) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let mut v = json!({"kind":kind,"path":path,"size":bytes.len(),"sha256":sha256(&bytes)});
    if let Some(fields) = extra.as_object() {
        for (k, value) in fields {
            v[k] = value.clone();
        }
    }
    Ok(v)
}

pub(crate) fn text(path: &Path) -> String {
    let value = path.to_string_lossy();

    #[cfg(windows)]
    {
        if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
            return format!(r"\\{unc}");
        }
        if let Some(local) = value.strip_prefix(r"\\?\") {
            return local.to_owned();
        }
    }
    value.into_owned()
}
pub fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn format_size(bytes: usize) -> String {
    if bytes >= 1_000_000 {
        let mb = bytes as f64 / 1_000_000.0;
        let text = format!("{mb:.2}");
        format!("{}MB", text.trim_end_matches('0').trim_end_matches('.'))
    } else if bytes >= 10_000 {
        format!("{}KB", (bytes + 500) / 1_000)
    } else if bytes >= 1_000 {
        let kb = bytes as f64 / 1_000.0;
        let text = format!("{kb:.1}");
        format!("{}KB", text.trim_end_matches('0').trim_end_matches('.'))
    } else {
        format!("{bytes}B")
    }
}
pub use rtcode_engine::hex::encode_hex;

pub fn compile(
    workspace: &Path,
    assets: &Path,
    root: &Path,
    manifest: &mut Value,
    project: &Value,
    progress: &(dyn Fn(&str) + Sync),
) -> Result<Value, String> {
    crate::compiler_foc::compile(workspace, assets, root, manifest, project, false, progress)
}
