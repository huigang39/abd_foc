use super::*;

const TRANSPORTS: [(&str, &str, &str); 3] = [
    ("canfd", "raw", "CAN-FD"),
    ("ethercat", "ethercat", "EtherCAT"),
    ("shared_memory", "neo_shared_memory", "共享内存"),
];

pub(super) fn selection(project: &Value) -> Vec<&'static str> {
    let module = &project["instances"]["app-communication"];
    if module["enabled"] != true {
        return Vec::new();
    }
    let params = &module["parameters"];
    let buses = configuration::items(&params["buses"]);
    TRANSPORTS
        .iter()
        .filter_map(|&(key, _, _)| {
            (buses.iter().any(|bus| bus["transport"] == key) || params["bus"] == key).then_some(key)
        })
        .collect()
}

pub(super) fn select(project: &mut Value, requested: &[Value]) -> Result<(), String> {
    if requested
        .iter()
        .any(|v| !TRANSPORTS.iter().any(|&(key, _, _)| v == key))
    {
        return Err("通信通道无效".into());
    }
    let old = selection(project);
    let mut selected = TRANSPORTS
        .into_iter()
        .filter(|(key, _, _)| requested.iter().any(|v| v == key))
        .collect::<Vec<_>>();
    if selected.len() > 1 && selected.iter().any(|(key, _, _)| *key == "shared_memory") {
        let keep_shared = !old.contains(&"shared_memory");
        selected.retain(|(key, _, _)| (*key == "shared_memory") == keep_shared);
    }
    let timeout = project["design"]["protocol"]["timeoutMs"]
        .as_u64()
        .or_else(|| project["instances"]["app-communication"]["parameters"]["timeoutMs"].as_u64())
        .unwrap_or(50);
    let module = &mut project["instances"]["app-communication"];
    module["enabled"] = json!(!selected.is_empty());
    module["runtimeEnabled"] = module["enabled"].clone();
    let params = &mut module["parameters"];
    let current = configuration::items(&params["buses"]);
    let mut buses = Vec::new();
    for &(key, protocol, title) in &selected {
        let mut entry = current
            .iter()
            .find(|b| b["transport"] == key)
            .cloned()
            .unwrap_or_else(|| json!({}));
        if entry["id"].as_str().is_none_or(str::is_empty) {
            let id = (1..)
                .map(|n| format!("comms-{n}"))
                .find(|id| !current.iter().chain(&buses).any(|b| b["id"] == *id))
                .unwrap();
            entry["id"] = json!(id);
        }
        entry["transport"] = json!(key);
        entry["protocol"] = json!(protocol);
        entry["name"] = json!(title);
        entry["timeoutMs"] = json!(timeout);
        buses.push(entry);
    }
    let primary = buses
        .iter()
        .find(|b| b["transport"] == params["bus"])
        .or_else(|| buses.first());
    if let Some(bus) = primary {
        params["bus"] = bus["transport"].clone();
        params["protocol"] = bus["protocol"].clone();
        params["timeoutMs"] = json!(timeout);
        params["protocolBusId"] = bus["id"].clone();
    } else {
        params["bus"] = json!("unselected");
        params["protocol"] = json!("raw");
        params["protocolBusId"] = json!("");
    }
    params["buses"] = Value::Array(buses);
    let transport = params["bus"].clone();
    let dp = &mut project["design"]["protocol"];
    dp["transport"] = transport;
    if !selected.is_empty() {
        for (key, default) in [
            ("nodeId", 1),
            ("bitrate", 1_000_000),
            ("dataBitrate", 4_000_000),
        ] {
            if dp[key].is_null() {
                dp[key] = json!(default);
            }
        }
        dp["timeoutMs"] = json!(timeout);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independently_select_buses_and_reopen_both() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let file = root.join("projects/YITA_100P/YITA_100P.rtcode.json");
        let mut state = ProjectService::new(root.into(), Some(&file)).unwrap();
        for selected in [
            json!(["ethercat"]),
            json!(["canfd"]),
            json!([]),
            json!(["ethercat", "canfd"]),
        ] {
            let result = state
                .apply_mutation(&json!({"op":"set_communication_selection","buses":selected}))
                .unwrap();
            let expected = if selected.as_array().unwrap().len() == 2 {
                json!(["canfd", "ethercat"])
            } else {
                selected
            };
            assert_eq!(result["communicationSelection"], expected);
        }
        state
            .apply_mutation(&json!({"op":"set_canfd_config","nodeId":23}))
            .unwrap();
        let v3 = state.build_project_state()["v3"].clone();
        let reopened = crate::project_v3::expand_v3_to_internal(&v3);
        assert_eq!(selection(&reopened), ["canfd", "ethercat"]);
        for transport in selection(&reopened) {
            assert!(crate::communication::enabled(&reopened, transport));
        }
        let params = &reopened["instances"]["app-communication"]["parameters"];
        assert_ne!(params["buses"][0]["id"], params["buses"][1]["id"]);
        assert_eq!(reopened["design"]["protocol"]["nodeId"], 23);
        for keep in ["canfd", "ethercat"] {
            let mut p = reopened.clone();
            select(&mut p, &[json!(keep)]).unwrap();
            assert_eq!(selection(&p), [keep]);
            assert_eq!(p["design"]["protocol"]["transport"], keep);
            assert_eq!(
                p["instances"]["app-communication"]["parameters"]["buses"]
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
        }
    }
}
