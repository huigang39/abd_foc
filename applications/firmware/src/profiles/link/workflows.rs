use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::LazyLock;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Definition {
    capabilities: Vec<String>,
    #[serde(default)]
    procedures: Vec<String>,
    timeout_path: Option<String>,
    workflow: Value,
}

static DEFINITIONS: LazyLock<Vec<Definition>> = LazyLock::new(|| {
    serde_json::from_str(include_str!(
        "../../../../../catalog/templates/joint-module.workflows.json"
    ))
    .expect("invalid workflow definitions")
});

impl Definition {
    fn available(&self, hardware: &Value, procedures: &[&str]) -> bool {
        self.capabilities.iter().all(|k| hardware[k] == "present")
            && (self.procedures.is_empty()
                || self
                    .procedures
                    .iter()
                    .any(|p| procedures.contains(&p.as_str())))
    }

    fn render(&self, config: &Value) -> Value {
        let mut workflow = self.workflow.clone();
        if let Some(us) = self
            .timeout_path
            .as_deref()
            .and_then(|path| config.pointer(path))
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.)
        {
            workflow["poll"]["timeoutSeconds"] = json!(us / 1e6 + 15.);
        }
        workflow
    }
}

pub(super) fn build(project: &Value, procedures: &[&str], foc: Option<&Value>) -> Vec<Value> {
    let hardware = &project["instances"]["hw-drivers"]["parameters"];
    let config = foc.map(|values| &values["config"]).unwrap_or(&Value::Null);
    DEFINITIONS
        .iter()
        .filter(|d| d.available(hardware, procedures))
        .map(|d| d.render(config))
        .collect()
}

#[test]
fn custom_workflow_uses_declared_prerequisites_and_device_timeout() {
    let definition: Definition = serde_json::from_value(json!({
        "capabilities":["sensor"],"procedures":["align","align_alt"],
        "timeoutPath":"/alignment/limit",
        "workflow":{"id":"align","poll":{"timeoutSeconds":50.}}
    }))
    .unwrap();
    let hardware = json!({"sensor":"present"});
    assert!(definition.available(&hardware, &["align_alt"]));
    assert!(!definition.available(&hardware, &[]));
    assert!(!definition.available(&Value::Null, &["align"]));
    assert_eq!(
        definition.render(&json!({"alignment":{"limit":1200000}}))["poll"]["timeoutSeconds"],
        16.2
    );
    assert_eq!(
        definition.render(&Value::Null)["poll"]["timeoutSeconds"],
        50.
    );
}
