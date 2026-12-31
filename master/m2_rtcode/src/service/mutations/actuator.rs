mod defaults;
pub(super) mod hardware;

use super::{ProjectService, configuration};
use serde_json::{Value, json};

impl ProjectService {
    pub(super) fn apply_actuator_preset(&mut self, id: &str) -> Result<(), String> {
        let catalog = configuration::catalog();
        let asset = catalog["actuatorPresets"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|preset| {
                preset
                    .get("asset")
                    .filter(|v| v.is_object())
                    .unwrap_or(preset)
            })
            .find(|asset| asset["id"].as_str() == Some(id))
            .ok_or_else(|| format!("找不到执行器预设 {id}"))?;
        let actuator_idx = self.active_equipment_index("actuators");
        let driver_idx = self.active_equipment_index("drivers");
        let prev_defaults = crate::project_schema::build_default_faults(&self.configuration);
        apply(
            &mut self.configuration,
            actuator_idx,
            driver_idx,
            asset.clone(),
            catalog["boardPresets"]
                .as_array()
                .map_or(&[], Vec::as_slice),
        )?;
        crate::project_schema::sync_default_faults(&mut self.configuration, &prev_defaults);
        self.normalize_current();
        Ok(())
    }
}

fn apply(
    config: &mut Value,
    actuator_idx: usize,
    driver_idx: usize,
    mut asset: Value,
    boards: &[Value],
) -> Result<(), String> {
    let board_cfg = asset
        .as_object_mut()
        .and_then(|obj| obj.remove("boardConfig"))
        .unwrap_or_default();
    if board_cfg.is_object() {
        let has_tq = hardware::configure(config, driver_idx, boards, &asset, &board_cfg)?;
        if has_tq
            && let Some(limit) = asset["reducer"]["maxOutputTorqueNm"]
                .as_f64()
                .filter(|n| *n > 0.)
        {
            config["instances"]["algo-control"]["parameters"]["torqueLimitNm"] = json!(limit);
            config["instances"]["algo-control"]["parameters"]["torqueDobLimitNm"] =
                json!((limit * 0.6).round().max(1.0));
        }
        let max_out_v = match (
            asset["motor"]["maxVelocityRpm"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0),
            asset["reducer"]["ratio"]
                .as_f64()
                .filter(|v| v.is_finite() && *v >= 1.0),
        ) {
            (Some(rpm), Some(ratio)) => Some((rpm / ratio) * (std::f64::consts::PI / 30.0)),
            _ => None,
        };
        defaults::apply(
            config,
            has_tq,
            asset["motor"]["ratedCurrentA"].as_f64(),
            asset["motor"]["polePairs"].as_f64(),
            asset["reducer"]["ratio"].as_f64(),
            max_out_v,
        );
    }
    let id = asset["id"].clone();
    let catalog = &mut config["catalog"];
    if !catalog["actuators"].is_array() {
        catalog["actuators"] = json!([]);
    }
    if let Some(actuators) = catalog["actuators"].as_array_mut() {
        if let Some(active) = actuators.get_mut(actuator_idx) {
            *active = asset;
        } else {
            actuators.push(asset);
        }
    }
    catalog["activeActuatorId"] = id.clone();
    if let Some(assemblies) = catalog["assemblies"].as_array_mut() {
        for assembly in assemblies {
            assembly["actuatorId"] = id.clone();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
