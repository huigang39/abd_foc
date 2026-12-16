use serde_json::{Value, json};

const FILTER: &str = "temperature_low_pass";

pub fn initialize(project: &mut Value) {
    let configured = project["compatibility"]["temperatureFilterPolicy"] == "configurable-v1";
    let Some(instance) = project.pointer_mut("/instances/algo-filter") else {
        return;
    };
    if !instance["parameters"]["children"].is_array() {
        instance["parameters"]["children"] = json!([]);
    }
    let children = instance["parameters"]["children"].as_array_mut().unwrap();
    if let Some(filter) = children.iter_mut().find(|child| child["type"] == FILTER) {
        if let Some(parameters) = filter["parameters"].as_object_mut()
            && let Some(shared) = parameters.remove("cutoffHz")
        {
            parameters
                .entry("motorCutoffHz")
                .or_insert_with(|| shared.clone());
            parameters.entry("boardCutoffHz").or_insert(shared);
        }
    } else if !configured {
        children.push(
            crate::configuration::child_definition("algo-filter", FILTER)["template"].clone(),
        );
        instance["enabled"] = json!(true);
        instance["runtimeEnabled"] = json!(true);
    }
    if !configured {
        project["compatibility"]["temperatureFilterPolicy"] = json!("configurable-v1");
    }
}

pub fn time_constants_us(project: &Value, period_us: u32) -> Result<[u32; 2], String> {
    let instance = &project["instances"]["algo-filter"];
    if instance["enabled"] != true || instance["runtimeEnabled"] != true {
        return Ok([0; 2]);
    }
    let mut filters = crate::configuration::items(&instance["parameters"]["children"])
        .iter()
        .filter(|child| {
            child["type"] == FILTER && child["compiled"] == true && child["enabled"] == true
        });
    let Some(filter) = filters.next() else {
        return Ok([0; 2]);
    };
    if filters.next().is_some() {
        return Err("温度低通滤波器不能重复启用".into());
    }
    let limit = 450_000.0 / f64::from(period_us.max(1));
    let time_constant = |key: &str, target: &str| {
        filter["parameters"][key]
            .as_f64()
            .filter(|hz| (0.001..=limit).contains(hz))
            .map(|hz| (1_000_000.0 / (std::f64::consts::TAU * hz)).round() as u32)
            .ok_or_else(|| format!("{target}温度滤波截止频率应在 0.001~{limit} Hz"))
    };
    Ok([
        time_constant("motorCutoffHz", "电机")?,
        time_constant("boardCutoffHz", "驱动板")?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_preserves_a_separate_cutoff_and_validates_each_channel() {
        let mut project = json!({
            "instances":{"algo-filter":{"enabled":true,"runtimeEnabled":true,"parameters":{
                "children":[{"type":FILTER,"compiled":true,"enabled":true,
                    "parameters":{"cutoffHz":0.8,"boardCutoffHz":1.0}}]
            }}}
        });
        initialize(&mut project);
        initialize(&mut project);
        let path = "/instances/algo-filter/parameters/children/0";
        assert_eq!(
            project.pointer(path).unwrap()["parameters"],
            json!({"motorCutoffHz":0.8,"boardCutoffHz":1.0})
        );
        assert_eq!(
            time_constants_us(&project, 20_000).unwrap(),
            [198944, 159155]
        );
        for (key, target, invalid) in [
            ("motorCutoffHz", "电机", 0.0),
            ("boardCutoffHz", "驱动板", 22.6),
        ] {
            project.pointer_mut(path).unwrap()["parameters"][key] = json!(invalid);
            assert!(
                time_constants_us(&project, 20_000)
                    .unwrap_err()
                    .contains(target)
            );
            project.pointer_mut(path).unwrap()["parameters"][key] = json!(0.8);
        }
        project.pointer_mut(path).unwrap()["enabled"] = json!(false);
        assert_eq!(time_constants_us(&project, 20_000).unwrap(), [0; 2]);
    }
}
