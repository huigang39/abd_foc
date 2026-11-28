use super::*;
const LAYERS: &[&str] = &["hardware", "foc", "app"];
pub(super) fn check_shape(project: &Value) -> Result<(), String> {
    let versions = &project["layerVersions"];
    required(versions, &["selected", "releases"], "layerVersions")?;
    required(&versions["selected"], LAYERS, "layerVersions.selected")?;
    strings(&versions["selected"], LAYERS, "层版本选择")?;
    super::super::shape::unique_rows(&versions["releases"], 100_000, "层版本")?;
    for release in array(&versions["releases"]) {
        required(
            release,
            &[
                "id",
                "layer",
                "version",
                "interfaceVersion",
                "requires",
                "notes",
                "snapshot",
            ],
            "层版本",
        )?;
        strings(
            release,
            &["id", "layer", "version", "interfaceVersion", "notes"],
            "层版本",
        )?;
        choice(&release["layer"], LAYERS, "版本所属层")?;
        if text(&release["version"]).trim().is_empty() {
            return Err("层版本标签必须非空。".into());
        }
        required(&release["requires"], LAYERS, "层接口依赖")?;
        strings(&release["requires"], LAYERS, "层接口依赖")?;
        let layer = text(&release["layer"]);
        if release["requires"][layer] != "" {
            return Err("层版本不应要求自身层的接口版本。".into());
        }
        let snapshot = &release["snapshot"];
        let mut keys = vec!["instances", "provenance"];
        if layer == "hardware" {
            keys.extend(["target", "memoryLayout"]);
        }
        if layer == "foc" {
            keys.push("compatibility");
        }
        super::super::shape::exact(snapshot, &keys, "层快照")?;
        let modules = array(&catalog()["modules"])
            .iter()
            .filter(|m| m["layer"] == layer)
            .collect::<Vec<_>>();
        super::super::shape::exact(
            &snapshot["instances"],
            &modules.iter().map(|m| text(&m["id"])).collect::<Vec<_>>(),
            "快照模块",
        )?;
        for module in modules {
            let id = text(&module["id"]);
            let Some(instance) = snapshot["instances"].get(id) else {
                if matches!(id, "alg-compensator" | "alg-filter") {
                    continue;
                }
                return Err("层快照缺少模块。".into());
            };
            required(
                instance,
                &["enabled", "runtimeEnabled", "parameters"],
                "快照模块",
            )?;
            if !instance["enabled"].is_boolean() || !instance["runtimeEnabled"].is_boolean() {
                return Err("快照模块开关必须是布尔值。".into());
            }
            super::super::shape::exact(
                &instance["parameters"],
                &array(&module["params"])
                    .iter()
                    .map(|p| text(&p["key"]))
                    .collect::<Vec<_>>(),
                "快照参数",
            )?;
            for field in array(&module["params"]) {
                if let Some(value) = instance["parameters"].get(text(&field["key"])) {
                    super::super::shape::parameter(
                        value,
                        field,
                        &format!("{id}.{}", text(&field["key"])),
                    )?;
                }
            }
        }
        let provenance = snapshot["provenance"]
            .as_object()
            .ok_or("快照来源必须是对象。")?;
        for (path, source) in provenance {
            if !array(&catalog()["modules"]).iter().any(|m| {
                m["layer"] == layer
                    && array(&m["params"])
                        .iter()
                        .any(|p| path == &format!("{}.{}", text(&m["id"]), text(&p["key"])))
            }) || source != "user" && source != "example"
            {
                return Err("快照参数来源或所属层无效。".into());
            }
        }
        if layer == "hardware" {
            required(
                &snapshot["target"],
                &["vendor", "mcu", "board"],
                "快照硬件目标",
            )?;
            for field in array(&metadata()["targetFields"]) {
                super::super::shape::parameter(
                    &snapshot["target"][text(&field["key"])],
                    field,
                    "target",
                )?;
            }
        }
    }
    Ok(())
}
fn matches(project: &Value, release: &Value) -> bool {
    let layer = text(&release["layer"]);
    let snapshot = &release["snapshot"];
    for module in array(&catalog()["modules"])
        .iter()
        .filter(|m| m["layer"] == layer)
    {
        let id = text(&module["id"]);
        let old = &snapshot["instances"][id];
        let current = &project["instances"][id];
        if current["enabled"] != old.get("enabled").cloned().unwrap_or(false.into())
            || current["runtimeEnabled"]
                != old.get("runtimeEnabled").cloned().unwrap_or(false.into())
        {
            return false;
        }
        for p in array(&module["params"]) {
            let key = text(&p["key"]);
            if current["parameters"][key]
                != old["parameters"]
                    .get(key)
                    .unwrap_or(&p["defaultValue"])
                    .clone()
            {
                return false;
            }
        }
    }
    if layer == "hardware"
        && (snapshot["target"] != project["target"]
            || snapshot
                .get("memoryLayout")
                .is_some_and(|v| *v != project["memory"]["layout"]))
    {
        return false;
    }
    let current: serde_json::Map<_, _> = project["provenance"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.iter())
        .filter(|(path, _)| {
            array(&catalog()["modules"])
                .iter()
                .any(|m| m["layer"] == layer && path.starts_with(&format!("{}.", text(&m["id"]))))
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if Value::Object(current) != snapshot["provenance"] {
        return false;
    }
    if layer == "foc"
        && snapshot
            .get("compatibility")
            .is_some_and(|v| *v != project["compatibility"])
    {
        return false;
    }
    true
}
pub(super) fn validate(project: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let versions = &project["layerVersions"];
    let mut selected = HashMap::new();
    let mut report = |id: &str, level: &str, title: &str, message: String, layer: &str| {
        let mut value = issue(
            &format!("layer-version-{id}"),
            level,
            title,
            message,
            "",
            "",
        );
        value["designPage"] = "versions".into();
        value["layer"] = layer.into();
        issues.push(value);
    };
    for layer in LAYERS {
        let id = text(&versions["selected"][*layer]);
        if id.is_empty() {
            continue;
        }
        let Some(release) = array(&versions["releases"])
            .iter()
            .find(|r| r["id"] == id && r["layer"] == *layer)
        else {
            report(
                &format!("selection-{layer}"),
                "error",
                "层版本引用无效",
                "所选版本不存在或属于其他层。".into(),
                layer,
            );
            continue;
        };
        selected.insert(*layer, release);
        if !matches(project, release) {
            report(
                &format!("modified-{layer}"),
                "warning",
                "当前配置与所选版本不同",
                "当前参数、编译包含、运行开关或硬件目标已偏离快照。".into(),
                layer,
            );
        }
        if text(&release["interfaceVersion"]).is_empty() {
            report(
                &format!("interface-{layer}"),
                "pending",
                "接口版本未知",
                "填写独立的接口标识。".into(),
                layer,
            );
        }
    }
    let mut labels = HashSet::new();
    for (i, r) in array(&versions["releases"]).iter().enumerate() {
        if !labels.insert((text(&r["layer"]), text(&r["version"]))) {
            report(
                &format!("duplicate-label-{i}"),
                "warning",
                "层版本号重复",
                "同一标签对应多个快照，请使用不同标签区分。".into(),
                text(&r["layer"]),
            );
        }
    }
    for layer in LAYERS {
        let Some(release) = selected.get(layer) else {
            continue;
        };
        for dependency in LAYERS.iter().filter(|d| *d != layer) {
            let expected = text(&release["requires"][*dependency]);
            let provided = selected
                .get(dependency)
                .map(|r| text(&r["interfaceVersion"]))
                .unwrap_or("");
            let id = format!("compatibility-{layer}-{dependency}");
            if expected.is_empty() || provided.is_empty() {
                report(
                    &id,
                    "pending",
                    "层接口兼容性未知",
                    "需要明确接口要求及对方所选接口版本。".into(),
                    layer,
                );
            } else if expected != provided {
                report(
                    &id,
                    "error",
                    "层接口声明不匹配",
                    format!("要求接口“{expected}”，所选接口为“{provided}”。"),
                    layer,
                );
            } else {
                report(
                    &id,
                    "info",
                    "层接口声明匹配",
                    format!("声明的接口标识“{expected}”一致；不代表实现或运行验证。"),
                    layer,
                );
            }
        }
    }
    issues
}
