pub mod assembly_reports {
    use serde_json::Value;
    use std::collections::HashSet;

    const METADATA: &[&str] = &[
        "name",
        "actuatorSn",
        "driverSn",
        "testedOn",
        "tester",
        "result",
        "notes",
    ];
    const SUMMARY: &[&str] = &["startupCurrentA", "backdriveTorqueNm"];
    const CONDITION: &[&str] = &[
        "busVoltageV",
        "busCurrentA",
        "velocityRpm",
        "torqueNm",
        "iqA",
        "durationS",
    ];
    const MEASUREMENTS: &[(&str, &[&str])] = &[
        ("rated", CONDITION),
        ("overload", CONDITION),
        (
            "stall",
            &["busVoltageV", "busCurrentA", "torqueNm", "iqA", "durationS"],
        ),
        ("kt", &["iqA", "torqueNm"]),
        ("tn", &["velocityRpm", "torqueNm"]),
        ("accuracy", &["referenceNm", "measuredNm"]),
        ("noise", &["minNm", "maxNm", "rmsNoiseNm"]),
        ("custom", &["value"]),
    ];

    fn rows(value: &Value) -> Result<&[Value], String> {
        let items = value.as_array().ok_or("实例报告及测点必须是列表")?;
        let mut ids = HashSet::new();
        for item in items {
            let id = item["id"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("实例报告或测点缺少有效 ID")?;
            if !ids.insert(id) {
                return Err("实例报告或测点 ID 重复".into());
            }
        }
        Ok(items)
    }

    fn fields(
        row: &Value,
        texts: &[&str],
        numbers: &[&str],
        others: &[&str],
    ) -> Result<(), String> {
        let keys = row.as_object().ok_or("实例报告条目必须是对象")?;
        if keys.len() != 1 + texts.len() + numbers.len() + others.len()
            || texts.iter().any(|k| !row[*k].is_string())
            || others.iter().any(|k| !keys.contains_key(*k))
        {
            return Err("实例报告字段无效".into());
        }
        for key in numbers {
            let value = keys.get(*key).ok_or("实例报告缺少测量字段")?;
            if value.is_null() {
                continue;
            }
            let value = value
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or("实例报告测量值必须是有效数值或留空")?;
            if matches!(
                *key,
                "startupCurrentA"
                    | "backdriveTorqueNm"
                    | "busVoltageV"
                    | "rmsNoiseNm"
                    | "durationS"
            ) && value < 0.0
            {
                return Err(format!("实例报告 {key} 不能为负数"));
            }
        }
        Ok(())
    }

    pub(crate) fn validate(catalog: &Value) -> Result<(), String> {
        let Some(reports) = catalog.get("assemblyReports") else {
            return Ok(());
        };
        let owners: HashSet<_> = catalog["assemblies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["id"].as_str())
            .collect();
        for report in rows(reports)? {
            let sections = MEASUREMENTS
                .iter()
                .copied()
                .filter(|(key, _)| !matches!(*key, "kt" | "tn") || report.get(*key).is_some());
            let rest: Vec<_> = std::iter::once("assemblyId")
                .chain(sections.clone().map(|(key, _)| key))
                .collect();
            fields(report, METADATA, SUMMARY, &rest)?;
            if !report["assemblyId"]
                .as_str()
                .is_some_and(|id| owners.contains(id))
            {
                return Err("实例报告关联的关节模组型号不存在".into());
            }
            if !matches!(
                report["result"].as_str(),
                Some("unassessed" | "pass" | "fail")
            ) {
                return Err("实例报告的测试结论无效".into());
            }
            for (kind, numbers) in sections {
                let text: &[&str] = if kind == "custom" {
                    &["name", "unit", "notes"]
                } else {
                    &[]
                };
                for row in rows(&report[kind])? {
                    fields(row, text, numbers, &[])?;
                    if kind == "noise"
                        && row["minNm"]
                            .as_f64()
                            .zip(row["maxNm"].as_f64())
                            .is_some_and(|(min, max)| min > max)
                    {
                        return Err("噪声最小值不能大于最大值".into());
                    }
                }
            }
        }
        Ok(())
    }
}

pub mod build_review {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::collections::{BTreeMap, HashSet};

    fn fields(value: &Value, keys: &[&str]) -> Result<(), String> {
        let object = value.as_object().ok_or("构建分析必须是对象")?;
        if object.len() != keys.len() || keys.iter().any(|key| !object.contains_key(*key)) {
            return Err("构建分析字段不符合契约".into());
        }
        Ok(())
    }

    fn text(value: &Value, maximum: usize, empty: bool) -> Result<&str, String> {
        value
            .as_str()
            .filter(|value| {
                value.len() <= maximum
                    && (empty || !value.trim().is_empty())
                    && !value.contains('\0')
            })
            .ok_or_else(|| "构建分析文本为空或超限".into())
    }

    fn array(value: &Value, maximum: usize) -> Result<&Vec<Value>, String> {
        value
            .as_array()
            .filter(|values| values.len() <= maximum)
            .ok_or_else(|| "构建分析列表无效或超限".into())
    }

    fn digest(value: &str) -> String {
        format!("{:x}", Sha256::digest(value.as_bytes()))
    }

    fn references(value: &Value, allowed: &HashSet<String>) -> Result<(), String> {
        let values = array(value, 16)?;
        if values.is_empty()
            || values
                .iter()
                .any(|value| value.as_str().is_none_or(|id| !allowed.contains(id)))
        {
            return Err("构建结论引用了不存在的证据".into());
        }
        Ok(())
    }

    fn comments(value: &str, hash_comments: bool) -> Vec<String> {
        let value = value
            .replace("??/", "\\")
            .replace("\\\r\n", "")
            .replace("\\\n", "");
        let bytes = value.as_bytes();
        let mut quote = 0u8;
        let mut escaped = false;
        let mut index = 0;
        let mut result = Vec::new();
        while index < bytes.len() {
            let byte = bytes[index];
            if quote != 0 {
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == quote {
                    quote = 0;
                }
            } else if byte == b'"' || byte == b'\'' {
                quote = byte;
            } else if (hash_comments && byte == b'#')
                || (byte == b'/' && matches!(bytes.get(index + 1), Some(b'/') | Some(b'*')))
            {
                let start = index;
                let line = byte == b'#' || bytes[index + 1] == b'/';
                index += if byte == b'#' { 1 } else { 2 };
                while index < bytes.len() {
                    if line && bytes[index] == b'\n' {
                        break;
                    }
                    if !line && bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                        index += 2;
                        break;
                    }
                    index += 1;
                }
                result.push(value[start..index].to_owned());
                continue;
            }
            index += 1;
        }
        result
    }

    fn adds_comments(before: &str, after: &str, hash_comments: bool) -> bool {
        let mut original = comments(before, hash_comments);
        for value in comments(after, hash_comments) {
            if let Some(index) = original.iter().position(|existing| *existing == value) {
                original.remove(index);
            } else {
                return true;
            }
        }
        false
    }

    pub fn validate(input: &Value) -> Result<Value, String> {
        fields(input, &["review", "sources", "evidenceIds"])?;
        let mut allowed = HashSet::new();
        for id in array(&input["evidenceIds"], 1600)? {
            allowed.insert(text(id, 160, false)?.to_owned());
        }
        let mut sources = BTreeMap::new();
        for source in array(&input["sources"], 16)? {
            fields(source, &["id", "name", "sha256", "content"])?;
            let id = text(&source["id"], 160, false)?;
            let content = text(&source["content"], 128 * 1024, true)?;
            let name = text(&source["name"], 240, false)?;
            if name.starts_with('/')
                || name.contains('\\')
                || name.split('/').any(|part| part == "..")
                || name.contains(':')
                || source["sha256"] != digest(content)
                || sources.insert(id.to_owned(), source.clone()).is_some()
            {
                return Err("构建源码标识, 摘要或相对路径无效".into());
            }
            allowed.insert(id.to_owned());
        }
        let review = &input["review"];
        fields(review, &["summary", "findings", "candidates", "questions"])?;
        text(&review["summary"], 6000, false)?;
        for finding in array(&review["findings"], 12)? {
            fields(finding, &["title", "kind", "explanation", "evidenceRefs"])?;
            text(&finding["title"], 300, false)?;
            text(&finding["explanation"], 6000, false)?;
            if !["observed", "inferred", "missing"].contains(&text(&finding["kind"], 40, false)?) {
                return Err("构建结论类型无效".into());
            }
            references(&finding["evidenceRefs"], &allowed)?;
        }
        for question in array(&review["questions"], 8)? {
            text(question, 1000, false)?;
        }
        let mut candidates = Vec::new();
        for candidate in array(&review["candidates"], 3)? {
            fields(candidate, &["title", "rationale", "evidenceRefs", "edits"])?;
            text(&candidate["title"], 300, false)?;
            text(&candidate["rationale"], 6000, false)?;
            references(&candidate["evidenceRefs"], &allowed)?;
            let edits = array(&candidate["edits"], 8)?;
            if edits.is_empty() {
                return Err("修复候选没有可审查的修改".into());
            }
            let mut changes: BTreeMap<String, Vec<(usize, usize, String)>> = BTreeMap::new();
            for edit in edits {
                fields(edit, &["sourceId", "expectedSha256", "oldText", "newText"])?;
                let id = text(&edit["sourceId"], 160, false)?;
                let source = sources.get(id).ok_or("修复候选越过已提供的源码")?;
                let name = source["name"].as_str().unwrap().to_ascii_lowercase();
                if ![".c", ".h", ".ld"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
                {
                    return Err("修复候选目前仅支持 C, 头文件或 GNU 链接脚本".into());
                }
                if edit["expectedSha256"] != source["sha256"] {
                    return Err("修复候选绑定的源码版本不匹配".into());
                }
                let old = text(&edit["oldText"], 16000, false)?;
                let new = text(&edit["newText"], 16000, true)?;
                if old == new {
                    return Err("修复候选没有变化".into());
                }
                let content = source["content"].as_str().unwrap();
                let start = content.find(old).ok_or("修复候选引用的原代码不存在")?;
                if content.rfind(old) != Some(start) {
                    return Err("修复候选的原代码匹配不唯一".into());
                }
                let list = changes.entry(id.to_owned()).or_default();
                if list
                    .iter()
                    .any(|(from, to, _)| start < *to && start + old.len() > *from)
                {
                    return Err("修复候选修改区间重叠".into());
                }
                list.push((start, start + old.len(), new.to_owned()));
            }
            let mut previews = Vec::new();
            for (id, mut edits) in changes {
                let source = &sources[&id];
                let mut content = source["content"].as_str().unwrap().to_owned();
                edits.sort_by_key(|edit| std::cmp::Reverse(edit.0));
                for (from, to, replacement) in edits {
                    content.replace_range(from..to, &replacement);
                }
                if adds_comments(
                    source["content"].as_str().unwrap(),
                    &content,
                    source["name"]
                        .as_str()
                        .unwrap()
                        .to_ascii_lowercase()
                        .ends_with(".ld"),
                ) {
                    return Err("修复候选在完整源码中新增了代码注释".into());
                }
                previews.push(json!({"sourceId":id,"name":source["name"],"oldSha256":source["sha256"],"newSha256":digest(&content),"content":content}));
            }
            let mut checked = candidate.clone();
            checked["preview"] = json!(previews);
            checked["applied"] = json!(false);
            checked["compiled"] = json!(false);
            checked["hardwareVerified"] = json!(false);
            candidates.push(checked);
        }
        let mut checked = review.clone();
        checked["candidates"] = json!(candidates);
        checked["validation"] = json!("rust-exact-source-edit-v1");
        Ok(checked)
    }
}
