use super::*;
use crate::Section;

impl ProjectService {
    pub(super) fn collect_validation_data(&self, view: &Value) -> Value {
        let mut issues = Vec::new();
        let mut page_counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut total_errors = 0usize;
        let mut total_warnings = 0usize;
        let mut first_error_msg = String::new();
        let mut first_error_page = String::new();
        let mut first_warn_msg = String::new();
        let mut first_warn_page = String::new();

        for err in model_validation::validate_project(view) {
            if err["level"].as_str() == Some("error") {
                total_errors += 1;
                let mod_id = err["moduleId"].as_str().unwrap_or("");
                let param = err["paramKey"].as_str().unwrap_or("");
                let msg = err["message"]
                    .as_str()
                    .unwrap_or("参数校验未通过")
                    .to_owned();
                let page = module_param_to_page(mod_id, param);
                *page_counts.entry(page.to_owned()).or_insert(0) += 1;
                if first_error_msg.is_empty() {
                    first_error_msg = msg.clone();
                    first_error_page = page.to_owned();
                }
                issues.push(json!({
                    "page": page,
                    "moduleId": mod_id,
                    "field": if !mod_id.is_empty() && !param.is_empty() {
                        format!("{mod_id}.{param}")
                    } else {
                        String::new()
                    },
                    "severity": "error",
                    "message": msg
                }));
            }
        }
        if let Ok(parsed) = configuration::Configuration::parse(self.configuration.clone()) {
            let proj = crate::Project::from_configuration(parsed);
            for issue in config_validation::validate(&proj) {
                let sev = match issue.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                };
                let page = match issue.section {
                    Section::Overview | Section::Scope => "overview",
                    Section::Target | Section::Power => "board",
                    Section::Motor | Section::Feedback => "actuator",
                    Section::Control => "algo-control",
                    Section::Fault => "app-fault",
                    Section::Communication => "app-communication",
                    Section::Build | Section::Debug => "build",
                };
                if sev == "error" {
                    total_errors += 1;
                    *page_counts.entry(page.to_owned()).or_insert(0) += 1;
                    if first_error_msg.is_empty() {
                        first_error_msg = issue.message.clone();
                        first_error_page = page.to_owned();
                    }
                } else {
                    total_warnings += 1;
                    if first_warn_msg.is_empty() {
                        first_warn_msg = issue.message.clone();
                        first_warn_page = page.to_owned();
                    }
                }
                issues.push(json!({
                    "page": page,
                    "moduleId": "",
                    "field": issue.field,
                    "severity": sev,
                    "message": issue.message
                }));
            }
        }

        json!({
            "totalErrors": total_errors,
            "totalWarnings": total_warnings,
            "firstErrorMessage": first_error_msg,
            "firstErrorPage": first_error_page,
            "firstWarningMessage": first_warn_msg,
            "firstWarningPage": first_warn_page,
            "pageCounts": page_counts,
            "issues": issues
        })
    }
}
