use serde_json::Value;
use std::path::Path;

pub struct DriverModule {
    pub record: Value,
}

pub fn validate_input(
    _project: &Value,
    _driver_input: &Value,
    _rules_version: &str,
    _fingerprint: &str,
) -> Result<Vec<DriverModule>, String> {
    Ok(Vec::new())
}

pub fn register(
    _build_root: &Path,
    _manifest: &mut Value,
    _modules: &mut Vec<DriverModule>,
    _driver_sha256: &str,
) -> Result<(), String> {
    Ok(())
}

pub fn generate_source(_descriptor: &Value, _symbol: &str) -> Result<Value, String> {
    Err("驱动源码集成未接入。".into())
}

pub fn verify_linked(
    _manifest: &Value,
    _symbols: &Value,
    _elf: &[u8],
    _bin: &[u8],
) -> Result<(), String> {
    Ok(())
}
