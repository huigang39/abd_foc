use serde_json::Value;

pub const SCHEMA_V1: &str = "actuator-project/v1";

pub fn is_v1(doc: &Value) -> bool {
    doc["schema"] == SCHEMA_V1
        && doc["schemaVersion"] == 1
        && doc["board"].is_object()
        && doc["actuator"].is_object()
        && doc["firmware"].is_object()
}
