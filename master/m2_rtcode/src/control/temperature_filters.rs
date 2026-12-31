use serde_json::Value;

const FILTER: &str = "temperature_low_pass";

pub fn cutoff_frequencies_hz(project: &Value, period_us: u32) -> Result<[f64; 2], String> {
    let instance = &project["instances"]["algo-filter"];
    if instance["enabled"] != true || instance["runtimeEnabled"] != true {
        return Ok([0.0; 2]);
    }
    let mut filters = crate::configuration::items(&instance["parameters"]["children"])
        .iter()
        .filter(|child| {
            child["type"] == FILTER && child["compiled"] == true && child["enabled"] == true
        });
    let Some(filter) = filters.next() else {
        return Ok([0.0; 2]);
    };
    if filters.next().is_some() {
        return Err("温度低通滤波器不能重复启用".into());
    }
    let limit = 450_000.0 / f64::from(period_us.max(1));
    let cutoff = |key: &str, target: &str| {
        filter["parameters"][key]
            .as_f64()
            .filter(|hz| (0.001..=limit).contains(hz))
            .ok_or_else(|| format!("{target}温度滤波截止频率应在 0.001~{limit} Hz"))
    };
    Ok([
        cutoff("motorCutoffHz", "电机")?,
        cutoff("boardCutoffHz", "驱动板")?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_each_temperature_filter_channel() {
        let mut project = json!({
            "instances":{"algo-filter":{"enabled":true,"runtimeEnabled":true,"parameters":{
                "children":[{"type":FILTER,"compiled":true,"enabled":true,
                    "parameters":{"motorCutoffHz":0.8,"boardCutoffHz":1.0}}]
            }}}
        });
        let path = "/instances/algo-filter/parameters/children/0";
        assert_eq!(cutoff_frequencies_hz(&project, 20_000).unwrap(), [0.8, 1.0]);
        for (key, target, invalid) in [
            ("motorCutoffHz", "电机", 0.0),
            ("boardCutoffHz", "驱动板", 22.6),
        ] {
            project.pointer_mut(path).unwrap()["parameters"][key] = json!(invalid);
            assert!(
                cutoff_frequencies_hz(&project, 20_000)
                    .unwrap_err()
                    .contains(target)
            );
            project.pointer_mut(path).unwrap()["parameters"][key] = json!(0.8);
        }
        project.pointer_mut(path).unwrap()["enabled"] = json!(false);
        assert_eq!(cutoff_frequencies_hz(&project, 20_000).unwrap(), [0.0; 2]);
    }
}
