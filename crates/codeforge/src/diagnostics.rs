pub fn friendly_error(error: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(error) else {
        if rtcore::diagnostics::split(error).1.is_some() {
            return error.to_owned();
        }
        if !error.contains(['\n', '\r']) && error.chars().count() <= 120 && error.starts_with("请")
        {
            return error.to_owned();
        }
        return rtcore::diagnostics::message(
            "生成或编译固件失败。",
            "请检查配置和构建环境。",
            error,
        );
    };
    let issues: Vec<String> = value["issues"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter(|issue| issue["level"] == "error")
                .filter_map(|issue| issue["message"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if issues.is_empty() {
        return rtcore::diagnostics::message("构建未完成。", "请检查构建环境。", error);
    }
    let preview = issues
        .first()
        .map(|first| first.chars().take(80).collect::<String>())
        .unwrap_or_default();
    rtcore::diagnostics::message(
        format!("配置有 {} 项问题，暂时无法构建。", issues.len()),
        format!("请先处理：{preview}"),
        issues.join("\n"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inspection_reports_keep_all_problems_without_showing_raw_json() {
        let message = friendly_error(
            r#"{"issues":[{"level":"error","message":"请选择电机"},{"level":"error","message":"请选择驱动板"}]}"#,
        );
        let (summary, detail) = rtcore::diagnostics::split(&message);
        assert!(summary.contains("2 项"));
        assert!(!summary.contains("\"issues\""));
        assert!(detail.unwrap().contains("请选择驱动板"));
    }

    #[test]
    fn missing_sdk_instructions_remain_visible() {
        let error = "请设置 STM32CUBE_H7 为已安装的 STM32CubeH7 SDK 目录。";
        assert_eq!(friendly_error(error), error);
    }
}
