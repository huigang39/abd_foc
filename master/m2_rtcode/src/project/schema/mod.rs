mod compact;
mod expand;
mod faults;
#[cfg(test)]
mod tests;

pub use compact::compact_project;
pub use expand::expand_project;
pub(crate) use faults::{build_default_faults, instantiate_catalog_fault, sync_default_faults};

use serde_json::{Map, Value, json};

pub use rt_shared::model::project::{SCHEMA_V1, is_v1};

pub(crate) fn canonical_child_rank(mod_id: &str, kind: &str) -> usize {
    match (mod_id, kind) {
        ("algo-compensator", "friction") => 0,
        ("algo-compensator", "harmonic_reducer_torque_harmonic") => 1,
        ("algo-compensator", "torque_thermal_gradient") => 2,
        ("algo-compensator", "angle_delay") => 3,
        ("algo-compensator", "current_calibration") => 4,
        ("algo-filter", "temperature_low_pass") => 0,
        ("algo-filter", "load_torque_low_pass") => 1,
        ("algo-filter", "harmonic_reducer_load_torque_motor_velocity_notch") => 2,
        ("algo-observer", "flux") => 0,
        ("algo-observer", "smo") => 1,
        _ => 99,
    }
}

pub(crate) fn normalize_module_children(mod_id: &str, children: &mut Vec<Value>) {
    if mod_id == "algo-observer" {
        children.retain(|c| c["type"].as_str() != Some("torque_dob"));
    }
    if mod_id == "algo-compensator" {
        children.retain(|c| !matches!(c["type"].as_str(), Some("cogging" | "vibration_damping")));
        for child in children.iter_mut() {
            if child["type"].as_str() == Some("friction") {
                child["name"] = json!("摩擦与齿槽补偿");
                if !child["parameters"].is_object() {
                    child["parameters"] = json!({});
                }
                let limit_default = child["parameters"]["limitA"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(1.0);
                if child["parameters"]
                    .get("coggingGain")
                    .is_none_or(Value::is_null)
                {
                    child["parameters"]["coggingGain"] = json!(1);
                }
                if child["parameters"]
                    .get("coggingLimitA")
                    .is_none_or(Value::is_null)
                {
                    child["parameters"]["coggingLimitA"] = json!(limit_default);
                }
            }
        }
    }
    if matches!(mod_id, "algo-compensator" | "algo-filter" | "algo-observer") {
        children.sort_by_key(|c| canonical_child_rank(mod_id, c["type"].as_str().unwrap_or("")));
    }
}

pub(crate) fn json_num_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(na), Value::Number(nb)) => match (na.as_f64(), nb.as_f64()) {
            (Some(fa), Some(fb)) => {
                let za = if fa == 0.0 { 0.0 } else { fa };
                let zb = if fb == 0.0 { 0.0 } else { fb };
                za.to_bits() == zb.to_bits()
            }
            _ => na == nb,
        },
        (Value::Array(aa), Value::Array(ab)) => {
            aa.len() == ab.len() && aa.iter().zip(ab.iter()).all(|(x, y)| json_num_eq(x, y))
        }
        (Value::Object(oa), Value::Object(ob)) => {
            oa.len() == ob.len()
                && oa
                    .iter()
                    .all(|(k, va)| ob.get(k).is_some_and(|vb| json_num_eq(va, vb)))
        }
        _ => a == b,
    }
}

const MOTOR_KEYS: &[&str] = &[
    "polePairs",
    "statorSlots",
    "resistanceOhm",
    "inductanceDH",
    "inductanceQH",
    "fluxWb",
    "torqueConstantNmA",
    "ratedCurrentA",
    "maxCurrentA",
    "ratedVelocityRpm",
    "maxVelocityRpm",
    "ntcModel",
    "inertiaKgM2",
    "ratedTorqueNm",
    "maxTorqueNm",
    "warningTemperatureC",
    "maxTemperatureC",
];

const MOTOR_REQUIRED_NULLABLE: &[&str] = &[
    "resistanceOhm",
    "inductanceDH",
    "inductanceQH",
    "fluxWb",
    "torqueConstantNmA",
    "ratedCurrentA",
    "maxCurrentA",
    "maxVelocityRpm",
];

const REDUCER_KEYS: &[&str] = &[
    "type",
    "ratio",
    "efficiency",
    "backlashArcmin",
    "ratedOutputTorqueNm",
    "maxOutputTorqueNm",
    "peakTorqueMargin",
];

const REDUCER_REQUIRED_NULLABLE: &[&str] = &["efficiency", "backlashArcmin", "maxOutputTorqueNm"];

fn is_motor_encoder_key(k: &str) -> bool {
    matches!(k, "encoderCapability" | "encoderBits") || k.starts_with("motorEncoder")
}

fn is_output_encoder_key(k: &str) -> bool {
    k.starts_with("outputEncoder")
}

fn is_torque_sensor_key(k: &str) -> bool {
    k == "torqueCapability" || k.starts_with("torqueSensor")
}

fn non_empty_str(v: &Value) -> Option<String> {
    v.as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

fn compress_sector_ids(mcu_def: &Value, bank_id: &str, sids: &[String]) -> Option<[String; 2]> {
    if sids.is_empty() {
        return None;
    }
    if sids.len() == 1 {
        return Some([sids[0].clone(), sids[0].clone()]);
    }
    let banks = mcu_def["memory"]["layout"]["banks"].as_array()?;
    let bank = banks
        .iter()
        .find(|b| b["id"].as_str() == Some(bank_id))
        .or_else(|| banks.first())?;
    let all_ids: Vec<&str> = bank["sectors"]
        .as_array()?
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    let i0 = all_ids.iter().position(|s| *s == sids[0])?;
    let i1 = all_ids.iter().position(|s| *s == sids[sids.len() - 1])?;
    if i0 <= i1 && all_ids[i0..=i1].len() == sids.len() {
        let matches_all = all_ids[i0..=i1]
            .iter()
            .zip(sids.iter())
            .all(|(a, b)| *a == b.as_str());
        if matches_all {
            return Some([sids[0].clone(), sids[sids.len() - 1].clone()]);
        }
    }
    None
}

fn expand_sector_range(mcu_def: &Value, bank_id: &str, start_id: &str, end_id: &str) -> Vec<Value> {
    if let Some(banks) = mcu_def["memory"]["layout"]["banks"].as_array()
        && let Some(bank) = banks
            .iter()
            .find(|b| b["id"].as_str() == Some(bank_id))
            .or_else(|| banks.first())
        && let Some(sectors) = bank["sectors"].as_array()
    {
        let all_ids: Vec<&str> = sectors.iter().filter_map(|s| s["id"].as_str()).collect();
        if let (Some(i0), Some(i1)) = (
            all_ids.iter().position(|s| *s == start_id),
            all_ids.iter().position(|s| *s == end_id),
        ) {
            let (lo, hi) = if i0 <= i1 { (i0, i1) } else { (i1, i0) };
            return all_ids[lo..=hi].iter().map(|s| json!(s)).collect();
        }
    }
    if start_id == end_id {
        vec![json!(start_id)]
    } else {
        vec![json!(start_id), json!(end_id)]
    }
}

fn filter_schema_module_params(mod_id: &str, raw: &Map<String, Value>) -> Map<String, Value> {
    let catalog = crate::configuration::catalog();
    let Some(modules) = catalog["modules"].as_array() else {
        return raw.clone();
    };
    let Some(module) = modules.iter().find(|m| m["id"].as_str() == Some(mod_id)) else {
        return raw.clone();
    };
    let Some(params) = module["params"].as_array() else {
        return raw.clone();
    };
    let mut filtered = Map::new();
    for p in params {
        if let Some(key) = p["key"].as_str()
            && let Some(val) = raw.get(key)
        {
            filtered.insert(key.to_owned(), val.clone());
        }
    }
    filtered
}

fn prune_same_as_default(
    src: &Map<String, Value>,
    defaults: Option<&Map<String, Value>>,
    always_keep: &[&str],
) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in src {
        if always_keep.contains(&k.as_str()) {
            out.insert(k.clone(), v.clone());
            continue;
        }
        let same = defaults
            .and_then(|d| d.get(k))
            .is_some_and(|dv| json_num_eq(dv, v));
        if !same && !v.is_null() {
            out.insert(k.clone(), v.clone());
        } else if !same
            && defaults
                .and_then(|d| d.get(k))
                .is_some_and(|dv| !dv.is_null())
        {
            out.insert(k.clone(), Value::Null);
        }
    }
    out
}
