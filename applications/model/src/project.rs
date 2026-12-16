use serde_json::Value;

pub const SCHEMA_V3: &str = "actuator-project/v3";

pub fn is_v3(doc: &Value) -> bool {
    doc["schema"] == SCHEMA_V3
        && doc["schemaVersion"] == 3
        && doc["board"].is_object()
        && doc["actuator"].is_object()
        && doc["firmware"].is_object()
}
