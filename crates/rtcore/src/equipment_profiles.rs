use super::{Configuration, items, string};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Profile {
    schema_version: u32,
    kind: String,
    asset: Value,
}
fn keys(kind: &str) -> Result<(&'static str, &'static str), String> {
    match kind {
        "driver" => Ok(("drivers", "activeDriverId")),
        "actuator" => Ok(("actuators", "activeActuatorId")),
        _ => Err("未知配置类型。".into()),
    }
}
impl Configuration {
    pub fn add_actuator_preset(&mut self, preset_id: &str) -> Result<String, String> {
        let profile = items(&super::catalog()["actuatorPresets"])
            .iter()
            .find(|profile| profile["asset"]["id"] == preset_id)
            .ok_or("未知执行器预设。")?
            .clone();
        self.import_equipment("actuator", profile)
    }

    pub fn export_equipment(&self, kind: &str) -> Result<Value, String> {
        keys(kind)?;
        let mut asset = self.selected(kind).clone();
        if !asset.is_object() {
            return Err("请先选择一个配置。".into());
        }
        if kind == "driver" {
            for module in [
                "bsp-platform",
                "bsp-peripherals",
                "bsp-drivers",
                "bsp-protection",
            ] {
                asset["hardware"][module] = self.parameters(module).clone();
            }
            if let Some(fields) = asset["hardware"]["bsp-drivers"].as_object_mut() {
                fields.remove("motorEncoderCapability");
            }
            asset["deployment"] =
                json!({"memory":self.0["memory"],"execution":self.0["execution"]});
        }
        Ok(json!({"schemaVersion":1,"kind":kind,"asset":asset}))
    }

    pub fn import_equipment(&mut self, kind: &str, document: Value) -> Result<String, String> {
        let (collection, active) = keys(kind)?;
        let profile: Profile =
            serde_json::from_value(document).map_err(|e| format!("配置文件格式无效：{e}"))?;
        if profile.schema_version != 1 || profile.kind != kind {
            return Err("配置版本或类型不匹配。".into());
        }
        let mut asset = profile.asset;
        if !asset.is_object() || asset["name"].as_str().is_none_or(|s| s.len() > 512) {
            return Err("配置缺少有效名称。".into());
        }
        if kind == "actuator" {
            if asset.get("torqueCalibrationEnabled").is_some_and(|value| !value.is_boolean()) {
                return Err("力矩标定启用状态无效。".into());
            }
            let enabled = crate::actuator::torque_calibration_enabled(&asset);
            asset["torqueCalibrationEnabled"] = json!(enabled);
            if !asset["motor"].is_object() || !asset["reducer"].is_object() {
                return Err("执行器缺少电机或减速器参数。".into());
            }
            if let Some(table) = asset.get("torqueCalibration") {
                let rows = table
                    .as_array()
                    .filter(|a| a.len() <= 32)
                    .ok_or("力矩标定应为最多 32 行的表格。")?;
                if rows.iter().any(|r| {
                    !r.is_object()
                        || ["currentA", "torqueNm"]
                            .iter()
                            .any(|k| !r[*k].is_null() && !r[*k].is_number())
                }) {
                    return Err("力矩标定表格式无效。".into());
                }
            }
        } else {
            if !asset["mcu"].is_string()
                || !asset["vendor"].is_string()
                || !asset["bindings"].is_array()
            {
                return Err("驱动板缺少 MCU、厂商或引脚配置。".into());
            }
            for module in [
                "bsp-platform",
                "bsp-peripherals",
                "bsp-drivers",
                "bsp-protection",
            ] {
                if !asset["hardware"][module].is_object() {
                    return Err(format!("驱动板缺少 {module} 配置。"));
                }
            }
            if !asset["hardware"]["bsp-peripherals"]["resources"].is_array()
                || !asset["hardware"]["bsp-platform"]["coreConfigs"].is_object()
            {
                return Err("外设或内核配置格式无效。".into());
            }
            if let Some(plan) = asset.get("deployment")
                && (!plan["memory"].is_object() || !plan["execution"]["assignments"].is_object())
            {
                return Err("驱动板部署配置无效。".into());
            }
        }
        let id = (1..)
            .map(|i| format!("{kind}-{i}"))
            .find(|id| {
                !items(&self.0["catalog"][collection])
                    .iter()
                    .any(|a| a["id"] == *id)
            })
            .unwrap();
        asset["id"] = json!(id);
        let mut candidate = self.clone();
        candidate.0["catalog"][collection]
            .as_array_mut()
            .ok_or("配置列表无效。")?
            .push(asset);
        if kind == "driver" {
            candidate.select_board(&id)?;
        } else {
            candidate.0["catalog"][active] = json!(id);
        }
        *self = Configuration::parse(candidate.0)?;
        Ok(id)
    }
    pub fn duplicate_equipment(&mut self, kind: &str) -> Result<String, String> {
        let mut document = self.export_equipment(kind)?;
        document["asset"]["name"] = json!(format!("{} 副本", string(&document["asset"]["name"])));
        self.import_equipment(kind, document)
    }
}


