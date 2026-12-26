use super::Lang;
use serde_json::Value;

#[derive(Debug, PartialEq)]
pub struct Issue<'a> {
    pub level: &'a str,
    pub path: &'a str,
    pub message: &'a str,
}

pub fn issues(doc: &Value) -> Vec<Issue<'_>> {
    let mut result = Vec::new();
    for key in [
        "",
        "/issues",
        "/sourceIssues",
        "/integrationIssues",
        "/parameters/issues",
        "/policy/issues",
        "/adapter/issues",
        "/validation/issues",
        "/errors",
        "/unsupported",
    ] {
        let Some(values) = doc.pointer(key).and_then(Value::as_array) else {
            continue;
        };
        for item in values {
            let Some(message) = item
                .as_str()
                .or_else(|| item["message"].as_str())
                .or_else(|| item["error"].as_str())
                .or_else(|| item["title"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let path = item["path"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| item["moduleId"].as_str())
                .unwrap_or("");
            let level = item["level"].as_str().unwrap_or("error");
            if result.iter().any(|i: &Issue| {
                i.message == message
                    && (i.path == path || path.is_empty())
                    && (i.level == level || key == "/unsupported")
            }) {
                continue;
            }
            result.push(Issue {
                level,
                path,
                message,
            });
        }
    }
    result.sort_by_key(|issue| match issue.level {
        "error" => 0,
        "pending" | "warning" => 1,
        _ => 2,
    });
    result
}

impl Issue<'_> {
    pub fn describe(&self, lang: Lang) -> String {
        let msg = self.message;
        if msg == "源码片段路径无效" {
            return lang.text(
                "rtcode could not read the source file list in codebase/library.json.\nUse the rtcode build that matches this workspace, then restart RTStudio and retry.",
                "rtcode 无法读取 codebase/library.json 中的源码文件列表.\n请使用与当前源码库配套的 rtcode, 重启 RTStudio 后重新编译."
            ).to_owned();
        }
        if self.path == "library" || self.path.is_empty() || msg.starts_with(self.path) {
            return msg.to_owned();
        }
        format!("{} · {msg}", self.path)
    }
}

pub fn explain(doc: &Value, lang: Lang) -> String {
    let source = doc
        .get("details")
        .filter(|v| v.is_object() || v.is_array())
        .unwrap_or(doc);
    let problems = issues(source);
    if problems.is_empty() {
        let fallback = lang.text(
            "No diagnostic was returned. Run rtcode inspect on this project to check its configuration.",
            "未收到具体原因, 请在配置页查看工程检查结果.",
        );
        return [
            source["message"].as_str(),
            source["error"].as_str(),
            doc["message"].as_str(),
            doc["error"].as_str(),
            source.as_str(),
        ]
        .into_iter()
        .flatten()
        .find(|s| !s.trim().is_empty() && !matches!(*s, "validation_failed" | "operation_failed"))
        .unwrap_or(fallback)
        .to_owned();
    }
    let multiple = problems.len() > 1;
    problems
        .iter()
        .enumerate()
        .map(|(i, issue)| {
            let line = issue.describe(lang);
            if multiple {
                format!("{}. {line}", i + 1)
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn message(raw: &str, lang: Lang) -> String {
    let trimmed = raw.trim();
    if (trimmed.starts_with('{') || trimmed.starts_with('['))
        && let Ok(doc) = serde_json::from_str::<Value>(trimmed)
        && (doc.is_object() || doc.is_array())
    {
        return explain(&doc, lang);
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn one_actionable_error_for_repeated_library_issue() {
        let problem = json!({"id":"foc-library","path":"library","level":"error","message":"源码片段路径无效"});
        let report = json!({"issues":[problem],"sourceIssues":[problem],"unsupported":["源码片段路径无效"],"parameters":{"config":{"kp_d":0.56}}});
        for language in [Lang::En, Lang::Zh] {
            let text = message(&report.to_string(), language);
            assert_eq!(text.matches("codebase/library.json").count(), 1);
            assert!(text.contains("rtcode") && text.contains("RTStudio"));
            assert!(!text.contains("kp_d"));
            assert_eq!(text.lines().count(), 2);
        }
    }

    #[test]
    fn keep_distinct_parameters_and_show_blockers_first() {
        let problem = json!({"details":{"issues":[{"level":"warning","message":"check baud rate"}],"parameters":{"issues":[{"path":"motor.R","message":"must be positive"},{"path":"motor.L","message":"must be positive"}]}}});
        assert_eq!(
            explain(&problem, Lang::En),
            "1. motor.R · must be positive\n2. motor.L · must be positive\n3. check baud rate"
        );
        assert_eq!(
            message("main.c:14: error: unknown type", Lang::En),
            "main.c:14: error: unknown type"
        );
        assert_eq!(
            message("[build] file not found", Lang::Zh),
            "[build] file not found"
        );
    }
}
