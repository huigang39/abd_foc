use super::*;
use crate::project_schema::json_num_eq;

pub(super) fn fingerprint(project: &Value) -> String {
    crate::compiler::sha256(crate::model::canonical(project).as_bytes())
}

impl ProjectService {
    pub(super) fn start_tracking(&mut self) {
        self.saved_configuration = self.configuration.clone();
        self.build_baseline = crate::project_schema::compact_project(&self.configuration);
        self.build_baseline_fingerprint = fingerprint(&self.build_baseline);
        self.saved_fingerprint = self.build_baseline_fingerprint.clone();
    }

    pub(super) fn accept_build(&mut self) {
        self.build_baseline = crate::project_schema::compact_project(&self.configuration);
        self.build_baseline_fingerprint = fingerprint(&self.build_baseline);
    }

    pub(super) fn reconcile_with_saved(&mut self) {
        if self.saved_configuration.is_null() {
            return;
        }
        reconcile_configuration(&mut self.configuration, &self.saved_configuration);
    }
}

fn sync_keys_from_saved(
    cur_obj: &mut serde_json::Map<String, Value>,
    saved: &Value,
    keys: &[&str],
) {
    let saved_obj = saved.as_object();
    for &k in keys {
        match saved_obj.and_then(|m| m.get(k)) {
            Some(v) => {
                cur_obj.insert(k.to_owned(), v.clone());
            }
            None => {
                cur_obj.remove(k);
            }
        }
    }
}

fn reorder_strings_like_saved(cur: &mut Value, saved: &Value) {
    let (Some(cur_arr), Some(saved_arr)) = (cur.as_array_mut(), saved.as_array()) else {
        return;
    };
    if cur_arr.len() != saved_arr.len() {
        return;
    }
    let cur_set: std::collections::BTreeSet<&str> =
        cur_arr.iter().filter_map(Value::as_str).collect();
    let saved_set: std::collections::BTreeSet<&str> =
        saved_arr.iter().filter_map(Value::as_str).collect();
    if cur_set != saved_set || cur_set.len() != cur_arr.len() {
        return;
    }
    let saved_order: Vec<&str> = saved_arr.iter().filter_map(Value::as_str).collect();
    let mut indexed: Vec<(usize, Value)> = cur_arr.drain(..).enumerate().collect();
    indexed.sort_by_key(|(idx, val)| {
        val.as_str()
            .and_then(|s| saved_order.iter().position(|&sv| sv == s))
            .map_or((1usize, *idx), |pos| (0usize, pos))
    });
    *cur_arr = indexed.into_iter().map(|(_, v)| v).collect();
}

fn reconcile_module_children(cur: &mut Value, saved: &Value, mod_id: &str) {
    let saved_children = saved["instances"][mod_id]["parameters"]["children"].as_array();
    if mod_id == "algo-compensator"
        && let Some(arr) = cur["instances"][mod_id]["parameters"]["children"].as_array_mut()
    {
        let saved_had_cur_cal = saved_children.is_some_and(|sc| {
            sc.iter()
                .any(|c| c["type"].as_str() == Some("current_calibration"))
        });
        if !saved_had_cur_cal {
            arr.retain(|c| {
                if c["type"].as_str() != Some("current_calibration") {
                    return true;
                }
                c["compiled"].as_bool() == Some(true)
                    || c["enabled"].as_bool() == Some(true)
                    || c["parameters"]["pwmEnabled"].as_bool() == Some(true)
            });
        }
    }

    let Some(saved_arr) = saved_children else {
        if let Some(cur_obj) = cur["instances"][mod_id]["parameters"].as_object_mut()
            && cur_obj
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
        {
            cur_obj.remove("children");
        }
        return;
    };

    let Some(cur_arr) = cur["instances"][mod_id]["parameters"]["children"].as_array_mut() else {
        return;
    };

    let cur_types: std::collections::BTreeSet<String> = cur_arr
        .iter()
        .filter_map(|c| c["type"].as_str().map(str::to_owned))
        .collect();
    let saved_types_set: std::collections::BTreeSet<String> = saved_arr
        .iter()
        .filter_map(|c| c["type"].as_str().map(str::to_owned))
        .collect();
    if cur_types != saved_types_set || cur_arr.len() != saved_arr.len() {
        return;
    }

    for ch in cur_arr.iter_mut() {
        let Some(kind) = ch["type"].as_str().map(str::to_owned) else {
            continue;
        };
        if let Some(saved_ch) = saved_arr
            .iter()
            .find(|sc| sc["type"].as_str() == Some(kind.as_str()))
            && ch["id"].as_str() == Some(kind.as_str())
        {
            if saved_ch["id"].is_string() {
                ch["id"] = saved_ch["id"].clone();
            }
            if saved_ch["name"].is_string() {
                ch["name"] = saved_ch["name"].clone();
            }
        }
    }

    let saved_types: Vec<&str> = saved_arr
        .iter()
        .filter_map(|c| c["type"].as_str())
        .collect();
    let mut indexed: Vec<(usize, Value)> = cur_arr.drain(..).enumerate().collect();
    indexed.sort_by_key(|(idx, val)| {
        val["type"]
            .as_str()
            .and_then(|t| saved_types.iter().position(|&st| st == t))
            .map_or((1usize, *idx), |pos| (0usize, pos))
    });
    *cur_arr = indexed.into_iter().map(|(_, v)| v).collect();
}

fn reconcile_configuration(cur: &mut Value, saved: &Value) {
    let same_equipment = crate::model::active_equipment(cur, "drivers")["id"]
        == crate::model::active_equipment(saved, "drivers")["id"]
        && crate::model::active_equipment(cur, "actuators")["id"]
            == crate::model::active_equipment(saved, "actuators")["id"];
    if !same_equipment {
        return;
    }

    for mod_id in ["algo-compensator", "algo-filter", "algo-observer"] {
        reconcile_module_children(cur, saved, mod_id);
    }

    if crate::sensorless::selection(cur) == "none"
        && crate::sensorless::selection(saved) == "none"
        && let Some(obs_params) = cur["instances"]["algo-observer"]["parameters"].as_object_mut()
    {
        sync_keys_from_saved(
            obs_params,
            &saved["instances"]["algo-observer"]["parameters"],
            &[
                "sensorlessObserver",
                "sensorlessStartup",
                "startupStrategy",
                "startupCurrentA",
                "handoffElectricalHz",
                "startupAccelerationHzS",
                "handoffTimeMs",
                "hfiFrequencyHz",
                "hfiVoltageV",
                "hfiPolarityCurrentA",
            ],
        );
    }

    {
        reorder_strings_like_saved(
            &mut cur["instances"]["algo-calibration"]["parameters"]["procedures"],
            &saved["instances"]["algo-calibration"]["parameters"]["procedures"],
        );
        let cur_procs: Vec<String> =
            cur["instances"]["algo-calibration"]["parameters"]["procedures"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
        let saved_procs: Vec<String> =
            saved["instances"]["algo-calibration"]["parameters"]["procedures"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
        let has_proc =
            |list: &[String], names: &[&str]| list.iter().any(|p| names.contains(&p.as_str()));
        let saved_cal_params = saved["instances"]["algo-calibration"]["parameters"].clone();
        if let Some(cal_params) = cur["instances"]["algo-calibration"]["parameters"].as_object_mut()
        {
            if !has_proc(&cur_procs, &["electrical_zero"])
                && !has_proc(&saved_procs, &["electrical_zero"])
            {
                sync_keys_from_saved(
                    cal_params,
                    &saved_cal_params,
                    &["electricalZeroCurrentA", "electricalZeroVelocityRadS"],
                );
            }
            if !has_proc(
                &cur_procs,
                &["motor_encoder_nonlinear", "output_encoder_nonlinear"],
            ) && !has_proc(
                &saved_procs,
                &["motor_encoder_nonlinear", "output_encoder_nonlinear"],
            ) {
                sync_keys_from_saved(
                    cal_params,
                    &saved_cal_params,
                    &[
                        "nonlinearCurrentA",
                        "nonlinearVelocityRadS",
                        "nonlinearSource",
                    ],
                );
            }
            if !has_proc(&cur_procs, &["friction"]) && !has_proc(&saved_procs, &["friction"]) {
                sync_keys_from_saved(
                    cal_params,
                    &saved_cal_params,
                    &[
                        "frictionModel",
                        "coggingCurrentA",
                        "frictionVelocityRadS",
                        "frictionHeatRate",
                        "frictionHeatLimitA",
                    ],
                );
            }
            if !has_proc(&cur_procs, &["harmonic_reducer_torque_ripple"])
                && !has_proc(&saved_procs, &["harmonic_reducer_torque_ripple"])
            {
                sync_keys_from_saved(
                    cal_params,
                    &saved_cal_params,
                    &[
                        "harmonicReducerTorqueRippleVelocityRadS",
                        "harmonicReducerTorqueRippleCurrentA",
                    ],
                );
            }
            let cur_tq_zero =
                crate::deployment::calibration_faults::procedure_enabled(cur, "torque_zero");
            let saved_tq_zero =
                crate::deployment::calibration_faults::procedure_enabled(saved, "torque_zero");
            if !cur_tq_zero
                && !saved_tq_zero
                && let Some(cal_params) =
                    cur["instances"]["algo-calibration"]["parameters"].as_object_mut()
            {
                sync_keys_from_saved(
                    cal_params,
                    &saved_cal_params,
                    &[
                        "torqueZeroVelocityRadS",
                        "torqueZeroTravelRad",
                        "torqueZeroCurrentA",
                    ],
                );
            }
        }
    }

    {
        let cur_comm = communication::selection(cur);
        let saved_comm = communication::selection(saved);
        if cur_comm.is_empty() && saved_comm.is_empty() {
            cur["instances"]["app-communication"] = saved["instances"]["app-communication"].clone();
            cur["design"]["protocol"] = saved["design"]["protocol"].clone();
        } else if cur_comm == saved_comm {
            let saved_buses = saved["instances"]["app-communication"]["parameters"]["buses"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(cur_buses) =
                cur["instances"]["app-communication"]["parameters"]["buses"].as_array_mut()
            {
                for bus in cur_buses.iter_mut() {
                    let Some(tr) = bus["transport"].as_str().map(str::to_owned) else {
                        continue;
                    };
                    if let Some(sb) = saved_buses
                        .iter()
                        .find(|b| b["transport"].as_str() == Some(tr.as_str()))
                    {
                        if sb["id"].is_string() {
                            bus["id"] = sb["id"].clone();
                        }
                        if sb["name"].is_string() {
                            bus["name"] = sb["name"].clone();
                        }
                        if sb.get("timeoutMs").is_none()
                            && bus
                                .get("timeoutMs")
                                .is_some_and(|v| json_num_eq(v, &json!(50)))
                            && let Some(obj) = bus.as_object_mut()
                        {
                            obj.remove("timeoutMs");
                        }
                    }
                }
            }
            let primary_transport =
                cur["instances"]["app-communication"]["parameters"]["bus"].clone();
            if let Some(primary_id) = cur["instances"]["app-communication"]["parameters"]["buses"]
                .as_array()
                .and_then(|arr| {
                    arr.iter()
                        .find(|b| b["transport"] == primary_transport)
                        .or_else(|| arr.first())
                })
                .and_then(|b| b.get("id"))
                .cloned()
            {
                cur["instances"]["app-communication"]["parameters"]["protocolBusId"] = primary_id;
            }
            let saved_proto_tr = saved["design"]["protocol"]["transport"]
                .as_str()
                .unwrap_or("unselected");
            if !cur_comm.contains(&"canfd") && saved_proto_tr == "unselected" {
                cur["design"]["protocol"] = saved["design"]["protocol"].clone();
            }
        }
    }

    {
        let cur_tq = cur["instances"]["hw-drivers"]["parameters"]["torqueCapability"]
            .as_str()
            .unwrap_or("absent")
            == "present";
        let saved_tq = saved["instances"]["hw-drivers"]["parameters"]["torqueCapability"]
            .as_str()
            .unwrap_or("absent")
            == "present";
        let cur_enc = cur["instances"]["hw-drivers"]["parameters"]["encoderCapability"]
            .as_str()
            .unwrap_or("absent")
            == "present";
        let saved_enc = saved["instances"]["hw-drivers"]["parameters"]["encoderCapability"]
            .as_str()
            .unwrap_or("absent")
            == "present";

        if (!cur_tq && !saved_tq) || (!cur_enc && !saved_enc) {
            let saved_drv = &saved["instances"]["hw-drivers"]["parameters"];
            if let Some(cur_drv) = cur["instances"]["hw-drivers"]["parameters"].as_object_mut() {
                if !cur_tq && !saved_tq {
                    let tq_keys: Vec<String> = cur_drv
                        .keys()
                        .filter(|k| k.starts_with("torqueSensor"))
                        .cloned()
                        .collect();
                    for k in tq_keys {
                        match saved_drv.get(&k) {
                            Some(v) => {
                                cur_drv.insert(k, v.clone());
                            }
                            None => {
                                cur_drv.remove(&k);
                            }
                        }
                    }
                }
                if !cur_enc && !saved_enc {
                    let enc_keys: Vec<String> = cur_drv
                        .keys()
                        .filter(|k| {
                            *k == "encoderBits"
                                || k.starts_with("motorEncoder")
                                || k.starts_with("outputEncoder")
                        })
                        .cloned()
                        .collect();
                    for k in enc_keys {
                        match saved_drv.get(&k) {
                            Some(v) => {
                                cur_drv.insert(k, v.clone());
                            }
                            None => {
                                cur_drv.remove(&k);
                            }
                        }
                    }
                }
            }
            let hw_drv_clone = cur["instances"]["hw-drivers"]["parameters"].clone();
            if let Some(drivers) = cur["catalog"]["drivers"].as_array_mut() {
                for d in drivers {
                    if d["hardware"].is_object() {
                        d["hardware"]["hw-drivers"] = hw_drv_clone.clone();
                    }
                }
            }
        }
    }

    reorder_strings_like_saved(
        &mut cur["instances"]["app-state"]["parameters"]["cia402Modes"],
        &saved["instances"]["app-state"]["parameters"]["cia402Modes"],
    );
    reorder_strings_like_saved(
        &mut cur["instances"]["app-sdo"]["parameters"]["zeroing"],
        &saved["instances"]["app-sdo"]["parameters"]["zeroing"],
    );

    if let (Some(cur_faults), Some(saved_faults)) = (
        cur["design"]["faults"].as_array_mut(),
        saved["design"]["faults"].as_array(),
    ) {
        let cur_kset: std::collections::BTreeSet<String> = cur_faults
            .iter()
            .filter_map(|f| f["detection"]["kind"].as_str().map(str::to_owned))
            .collect();
        let saved_kset: std::collections::BTreeSet<String> = saved_faults
            .iter()
            .filter_map(|f| f["detection"]["kind"].as_str().map(str::to_owned))
            .collect();
        if cur_kset == saved_kset && cur_faults.len() == saved_faults.len() {
            let saved_kinds: Vec<&str> = saved_faults
                .iter()
                .filter_map(|f| f["detection"]["kind"].as_str())
                .collect();
            let mut indexed: Vec<(usize, Value)> = cur_faults.drain(..).enumerate().collect();
            indexed.sort_by_key(|(idx, val)| {
                val["detection"]["kind"]
                    .as_str()
                    .and_then(|k| saved_kinds.iter().position(|&sk| sk == k))
                    .map_or((1usize, *idx), |pos| (0usize, pos))
            });
            *cur_faults = indexed.into_iter().map(|(_, v)| v).collect();
        }
    }

    if deployment::inspect(cur) == deployment::inspect(saved)
        && let Some(cur_build) = cur["build"].as_object_mut()
    {
        sync_keys_from_saved(cur_build, &saved["build"], &["deployment"]);
        if cur_build
            .get("bootloader")
            .and_then(|b| b["enabled"].as_bool())
            != Some(true)
            && saved["build"]["bootloader"]["enabled"].as_bool() != Some(true)
        {
            sync_keys_from_saved(cur_build, &saved["build"], &["bootloader"]);
        }
        if cur_build
            .get("activeProfile")
            .and_then(Value::as_str)
            .is_none_or(|s| s.is_empty() || s.starts_with("auto:"))
        {
            sync_keys_from_saved(cur_build, &saved["build"], &["activeProfile"]);
        }
    }

    if cur["memory"]["placementMode"].as_str() != Some("layers")
        && saved["memory"]["placementMode"].as_str() != Some("layers")
    {
        cur["memory"]["placements"] = saved["memory"]["placements"].clone();
    } else if cur["memory"]["placementMode"].as_str() == Some("layers")
        && saved["memory"]["placementMode"].as_str() == Some("layers")
    {
        if saved["memory"].get("firmware").is_none()
            && let Some(mem) = cur["memory"].as_object_mut()
        {
            mem.remove("firmware");
        }
        if let Some(cur_pl) = cur["memory"]["placements"].as_object_mut() {
            for (region, p_val) in cur_pl.iter_mut() {
                if saved["memory"]["placements"][region]
                    .get("budgetKiB")
                    .is_none()
                    && p_val.get("budgetKiB") == Some(&Value::Null)
                    && let Some(obj) = p_val.as_object_mut()
                {
                    obj.remove("budgetKiB");
                }
            }
        }
    }

    reconcile_module_catalog_defaults(cur, saved);
    snap_equal_numbers(cur, saved);
}

fn reconcile_module_catalog_defaults(cur: &mut Value, saved: &Value) {
    let catalog = crate::configuration::catalog();
    let Some(cat_modules) = catalog["modules"].as_array() else {
        return;
    };
    let Some(cur_insts) = cur["instances"].as_object_mut() else {
        return;
    };
    for (mod_id, cur_mod) in cur_insts.iter_mut() {
        let saved_mod = &saved["instances"][mod_id];
        if saved_mod.get("runtimeEnabled").is_none()
            && cur_mod.get("runtimeEnabled") == cur_mod.get("enabled")
            && let Some(m_obj) = cur_mod.as_object_mut()
        {
            m_obj.remove("runtimeEnabled");
        }
        let cal_enabled =
            mod_id == "algo-calibration" && cur_mod["enabled"].as_bool() == Some(true);
        let Some(cat_params) = cat_modules
            .iter()
            .find(|m| m["id"].as_str() == Some(mod_id.as_str()))
            .and_then(|m| m["params"].as_array())
        else {
            continue;
        };
        let saved_params = saved_mod["parameters"].as_object();
        let Some(cur_params) = cur_mod["parameters"].as_object_mut() else {
            continue;
        };
        for p in cat_params {
            let Some(key) = p["key"].as_str() else {
                continue;
            };
            if cal_enabled
                && matches!(
                    key,
                    "electricalZeroCurrentA"
                        | "nonlinearCurrentA"
                        | "frictionModel"
                        | "coggingCurrentA"
                )
            {
                continue;
            }
            if saved_params.is_some_and(|sp| sp.contains_key(key)) {
                continue;
            }
            let Some(def_val) = p.get("default").filter(|d| !d.is_null()) else {
                continue;
            };
            if cur_params
                .get(key)
                .is_some_and(|cv| json_num_eq(cv, def_val))
            {
                cur_params.remove(key);
            }
        }
    }
}

fn snap_equal_numbers(cur: &mut Value, saved: &Value) {
    match (cur, saved) {
        (cur_num @ Value::Number(_), saved_num @ Value::Number(_)) => {
            if json_num_eq(cur_num, saved_num) {
                *cur_num = saved_num.clone();
            }
        }
        (Value::Array(ca), Value::Array(sa)) => {
            for (c_item, s_item) in ca.iter_mut().zip(sa.iter()) {
                snap_equal_numbers(c_item, s_item);
            }
        }
        (Value::Object(co), Value::Object(so)) => {
            for (k, c_val) in co.iter_mut() {
                if let Some(s_val) = so.get(k) {
                    snap_equal_numbers(c_val, s_val);
                }
            }
        }
        _ => {}
    }
}

pub(super) fn accept_indexed_edit(base: &mut Value, before: &Value, after: &Value) {
    if json_num_eq(before, after) {
        return;
    }
    match (base, before, after) {
        (Value::Object(base), Value::Object(old), Value::Object(new)) => {
            for key in old.keys().filter(|key| !new.contains_key(*key)) {
                base.remove(key);
            }
            for (key, value) in new {
                match (base.get_mut(key), old.get(key)) {
                    (Some(slot), Some(previous)) => accept_indexed_edit(slot, previous, value),
                    (_, None) => {
                        base.insert(key.clone(), value.clone());
                    }
                    (None, Some(_)) => {}
                }
            }
        }
        (Value::Array(base), Value::Array(old), Value::Array(new))
            if old.len() == new.len() && base.len() == old.len() =>
        {
            for ((slot, previous), value) in base.iter_mut().zip(old).zip(new) {
                accept_indexed_edit(slot, previous, value);
            }
        }
        (slot, old, new) if json_num_eq(slot, old) => *slot = new.clone(),
        _ => {}
    }
}
