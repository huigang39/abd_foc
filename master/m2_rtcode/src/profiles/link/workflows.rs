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
        "../../../catalog/templates/joint-module.workflows.json"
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
        if workflow["id"] == "load_torque_zero" {
            let zero = &config["torque"]["zero"];
            workflow["progressView"]["warmupCycles"] = zero["warmup_cycles"].clone();
            workflow["progressView"]["pairs"] = zero["pairs"].clone();
        }
        if workflow["id"] == "friction_id" && !config.is_null() {
            let fric_cfg = config["friction_configured"] == true;
            let cog_cfg = config["cogging_configured"] == true;
            let mask = (if fric_cfg { 16u64 } else { 0 }) | (if cog_cfg { 4096u64 } else { 0 });
            if mask != 0 {
                workflow["completedMask"] = json!(mask);
            }
            if !fric_cfg {
                if let Some(obj) = workflow.as_object_mut() {
                    obj.remove("variants");
                }
                if let Some(poll) = workflow["poll"].as_object_mut() {
                    poll.remove("previewScopeModel");
                }
                if let Some(confirm) = workflow["onConfirm"].as_object_mut() {
                    confirm.remove("commitScopeModel");
                }
                if let Some(archive) = workflow["archive"].as_object_mut() {
                    archive.remove("report");
                }
            }
        }
        if let Some(us) = self
            .timeout_path
            .as_deref()
            .and_then(|path| config.pointer(path))
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.)
        {
            workflow["poll"]["timeoutSeconds"] = json!(us / 1e6 + 15.);
            if workflow["id"] == "friction_id" {
                let per_point = us / 1e6 + 1800. + 25. * 18.;
                for v in workflow["variants"].as_array_mut().into_iter().flatten() {
                    let n = if v["id"] == "all" { 4. } else { 1. };
                    v["timeoutSeconds"] = json!(n * per_point + 15.);
                }
            }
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
