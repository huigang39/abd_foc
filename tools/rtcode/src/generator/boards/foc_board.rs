use crate::generator::{array, issue};
use crate::platforms::{self, Backend};
use serde_json::{Value, json};

pub fn effective_core_configs(project: &Value) -> Value {
    let mut cores = project["instances"]["hw-platform"]["parameters"]["coreConfigs"].clone();
    crate::cache_policy::apply(project["target"]["mcu"].as_str().unwrap_or(""), &mut cores);
    cores
}
pub fn effective_memory_policy(project: &Value) -> Value {
    match platforms::for_project(project).map(|p| p.backend) {
        Some(Backend::Stm32h7) => crate::generator::stm32_board::effective_memory_policy(project),
        Some(Backend::Hpm5e) => crate::generator::hpm_board::memory_policy(project),
        Some(Backend::Generic) => platforms::for_project(project)
            .unwrap()
            .memory_policy
            .clone(),
        None => Value::Null,
    }
}
pub fn inspect(project: &Value) -> Value {
    let Some(platform) = platforms::for_project(project) else {
        return json!({"ready":false,"issues":[issue("platform-missing", crate::terminal::tr("Select a supported MCU or import a device definition under Help → Developer settings.", "当前 MCU 暂未支持, 请选择已支持的型号; 自定义支持可在\"帮助 → 开发者设置\"中导入"), "hw-platform")]});
    };
    let mut report = match platform.backend {
        Backend::Stm32h7 => crate::generator::stm32_board::inspect(project),
        Backend::Hpm5e => crate::generator::hpm_board::inspect(project),
        Backend::Generic => crate::generator::generic_board::inspect(project, platform),
    };
    let mut issues = array(&report["issues"]).to_vec();
    if report["encoder"].is_object() {
        for (kind, key, output, default) in [
            (
                "encoder_timeout",
                "motorTimeoutMs",
                "motor_fresh_timeout_us",
                1000,
            ),
            (
                "encoder_timeout",
                "outputTimeoutMs",
                "output_fresh_timeout_us",
                1000,
            ),
            (
                "encoder_checksum",
                "failureDurationMs",
                "checksum_failure_us",
                0,
            ),
        ] {
            let fallback = report["encoder"][output].as_u64().unwrap_or(default) as u32;
            match crate::fault_timing::resolve(project, kind, key, fallback) {
                Ok(us) => report["encoder"][output] = json!(us),
                Err(message) => issues.push(issue(
                    "fault-time",
                    &message,
                    &format!("design.faults.{kind}.{key}"),
                )),
            }
        }
    }
    if crate::generator::foc_policy::ethercat_enabled(project) && !platform.supports("ethercat") {
        issues.push(issue(
            "platform-capability",
            "此平台适配包尚未提供 EtherCAT 支持",
            "app-communication",
        ));
    }
    if crate::generator::foc_policy::canfd_enabled(project) && !platform.supports("canfd") {
        issues.push(issue(
            "platform-capability",
            "此平台适配包尚未提供 CAN-FD 支持",
            "app-communication",
        ));
    }
    for constraint in &platform.constraints {
        if !constraint.accepts(project) {
            issues.push(issue(
                "platform-constraint",
                &constraint.message,
                &constraint
                    .path
                    .trim_start_matches("/instances/")
                    .replace("/parameters/", ".")
                    .replace('/', "."),
            ));
        }
    }
    report["issues"] = json!(issues);
    report["ready"] = json!(issues.is_empty());
    report["platformId"] = json!(platform.id);
    report
}
