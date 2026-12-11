pub use rtlink::jlink::symbols::Symbols;
use rtlink::MemoryVariable;
use std::{
    collections::HashMap,
    path::Path,
    sync::{OnceLock, RwLock},
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MemoryImage {
    pub build: [u8; 32],
    pub core: u32,
}

fn registry() -> &'static RwLock<HashMap<u64, MemoryImage>> {
    static MAP: OnceLock<RwLock<HashMap<u64, MemoryImage>>> = OnceLock::new();
    MAP.get_or_init(|| RwLock::new(HashMap::new()))
}

fn manifest_image(path: &Path, sha256: &str) -> Option<MemoryImage> {
    let directory = path.parent()?;
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(directory.join("manifest.json")).ok()?).ok()?;
    let hex = manifest.pointer("/identity/buildId")?.as_str()?;
    if hex.len() != 64 {
        return None;
    }
    let mut build = [0u8; 32];
    for (index, slot) in build.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    let relative = path
        .strip_prefix(directory)
        .ok()?
        .to_string_lossy()
        .replace('\\', "/");
    manifest["artifacts"]
        .as_array()?
        .iter()
        .find_map(|artifact| {
            if artifact["sha256"].as_str()? != sha256
                && artifact["path"].as_str()? != relative
            {
                return None;
            }
            if artifact["sha256"].as_str()? != sha256 {
                return None;
            }
            let core = match artifact["core"].as_str() {
                None | Some("cm7") => 0,
                Some("cm4") => 1,
                _ => return None,
            };
            Some(MemoryImage { build, core })
        })
}

pub fn load(path: &Path) -> Result<Symbols, String> {
    let symbols = rtlink::jlink::symbols::load(path)?;
    if let Some(image) = manifest_image(path, &symbols.sha256)
        && let Ok(mut map) = registry().write()
    {
        for var in &symbols.variables {
            map.insert(var.id, image.clone());
        }
    }
    Ok(symbols)
}

pub fn image_for(variable: &MemoryVariable) -> Option<MemoryImage> {
    registry()
        .read()
        .ok()
        .and_then(|map| map.get(&variable.id).cloned())
}
