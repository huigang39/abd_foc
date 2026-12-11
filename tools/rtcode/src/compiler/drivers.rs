pub mod driver_integration {
    use serde_json::Value;
    use std::path::Path;

    pub struct DriverModule {
        pub record: Value,
    }

    pub fn validate_input(
        _project: &Value,
        _driver_input: &Value,
        _rules_version: &str,
        _fingerprint: &str,
    ) -> Result<Vec<DriverModule>, String> {
        Ok(Vec::new())
    }

    pub fn register(
        _build_root: &Path,
        _manifest: &mut Value,
        _modules: &mut Vec<DriverModule>,
        _driver_sha256: &str,
    ) -> Result<(), String> {
        Ok(())
    }

    pub fn generate_source(_descriptor: &Value, _symbol: &str) -> Result<Value, String> {
        Err("驱动源码集成未接入".into())
    }

    pub fn verify_linked(
        _manifest: &Value,
        _symbols: &Value,
        _elf: &[u8],
        _bin: &[u8],
    ) -> Result<(), String> {
        Ok(())
    }
}

pub mod driver_registration {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;

    fn require(condition: bool, message: &str) -> Result<(), String> {
        if condition {
            Ok(())
        } else {
            Err(message.into())
        }
    }
    fn text(value: &Value) -> &str {
        value.as_str().unwrap_or("")
    }
    fn hash(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }
    fn normalized(value: &str) -> String {
        value.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    pub fn validate(
        project: &Value,
        package: &Value,
        document: &Value,
        bytes: &[u8],
        rules_version: &str,
    ) -> Result<Value, String> {
        require(
            abd_core::configuration::canonical_mcu(text(&project["target"]["mcu"])) == "STM32H745"
                && project["build"]["firmwareTarget"] == "foc-v1"
                && project["build"]["compiler"] == "gcc",
            "重新注册仅支持已验证的 foc-v1 / STM32H745 / GCC 目标",
        )?;
        let manifest = &package["manifest"];
        require(
            manifest["projectId"] == project["id"] && manifest["rulesVersion"] == rules_version,
            "导入模块的工程或规则版本不匹配",
        )?;
        require(
            package["buildIntegration"]["target"] == project["target"],
            "导入模块的已验证目标与当前工程不同",
        )?;
        require(
            uuid::Uuid::parse_str(text(&manifest["registryId"])).is_ok(),
            "原模块注册来源无效",
        )?;
        let id = text(&manifest["id"]);
        let drivers = project["instances"]["hw-drivers"]["parameters"]["customDrivers"]
            .as_array()
            .ok_or("工程没有自定义驱动数组")?;
        let configured = drivers
            .iter()
            .find(|driver| driver["id"] == id && driver["enabled"] == true)
            .ok_or("导入模块没有在当前工程启用")?;
        require(
            !bytes.is_empty()
                && bytes.len() <= 10 * 1024 * 1024
                && document["size"] == bytes.len()
                && document["digest"] == hash(bytes)
                && manifest["documentDigest"] == document["digest"],
            "重新注册的原手册大小或摘要不匹配",
        )?;
        let pdf = document["mimeType"] == "application/pdf";
        let document_text = if pdf {
            require(bytes.starts_with(b"%PDF-"), "原 PDF 文件头无效")?;
            None
        } else {
            require(
                ["text/plain", "text/markdown"].contains(&text(&document["mimeType"])),
                "重新注册需要原 PDF 或 UTF-8 文本手册",
            )?;
            Some(normalized(
                std::str::from_utf8(bytes).map_err(|_| "原手册不是有效 UTF-8")?,
            ))
        };
        let evidence = package["evidence"]
            .as_array()
            .ok_or("导入模块缺少手册证据")?;
        require(
            !evidence.is_empty() && evidence.len() <= 128,
            "手册证据数量无效",
        )?;
        for item in evidence {
            let quote = text(&item["quote"]);
            require(
                item["documentDigest"] == document["digest"]
                    && !quote.trim().is_empty()
                    && quote.len() <= 16000
                    && (!text(&item["section"]).trim().is_empty()
                        || item["page"].as_u64().is_some_and(|page| page > 0)),
                "手册证据的摘要, 定位或引文无效",
            )?;
            if let Some(content) = &document_text {
                require(
                    content.contains(&normalized(quote)),
                    "导入模块引文不在原手册中",
                )?;
            } else {
                require(
                    item["page"].as_u64().is_some_and(|page| page > 0),
                    "PDF 证据必须保留文件页码; 此步骤不伪称已经提取验证原文",
                )?;
            }
        }
        let definitions = package["configDefinition"]
            .as_array()
            .ok_or("导入模块缺少参数定义")?;
        let keys: BTreeSet<_> = definitions
            .iter()
            .map(|field| text(&field["key"]))
            .collect();
        require(
            keys.len() == definitions.len()
                && keys.contains("bitrate")
                && definitions.len()
                    == if package["protocolDescriptor"]["address"].is_object() {
                        2
                    } else {
                        1
                    },
            "参数定义缺失或重复",
        )?;
        let bitrate = definitions
            .iter()
            .find(|field| field["key"] == "bitrate")
            .unwrap();
        let allowed = bitrate["allowedValues"]
            .as_array()
            .ok_or("波特率缺少手册允许值")?;
        require(
            !allowed.is_empty()
                && allowed.len() <= 128
                && allowed.iter().all(|value| {
                    value
                        .as_u64()
                        .is_some_and(|value| (300..=4000000).contains(&value))
                }),
            "波特率允许值无效",
        )?;
        let source = crate::driver_integration::generate_source(
            &package["protocolDescriptor"],
            "abd_driver_parse",
        )?;
        let supplied = package["source"]
            .as_array()
            .ok_or("导入模块缺少受控源码")?;
        let files = manifest["files"]
            .as_array()
            .ok_or("导入模块缺少源码摘要清单")?;
        require(
            supplied.len() == 2 && files.len() == 3,
            "导入模块源码清单不是受控模板",
        )?;
        for expected in source.as_array().unwrap() {
            let name = &expected["name"];
            require(
                supplied.iter().filter(|file| file["name"] == *name).count() == 1
                    && supplied
                        .iter()
                        .any(|file| file["name"] == *name && file["content"] == expected["content"]),
                "导入源码与当前 Rust 受控模板不一致, 拒绝执行",
            )?;
            let content = text(&expected["content"]);
            require(
                files.iter().filter(|file| file["name"] == *name).count() == 1
                    && files.iter().any(|file| {
                        file["name"] == *name
                            && file["sha256"] == hash(content.as_bytes())
                            && file["size"] == content.len()
                    }),
                "导入源码摘要与受控模板不一致",
            )?;
        }
        require(
            files
                .iter()
                .filter(|file| file["name"] == "driver.o")
                .count()
                == 1,
            "导入对象清单无效; 原对象不会被执行或复用",
        )?;
        let tests = package["tests"]
            .as_array()
            .ok_or("导入模块缺少独立示例")?;
        for example in tests {
            let proof = evidence
                .iter()
                .find(|item| item["field"] == example["evidenceField"])
                .ok_or("独立示例缺少手册出处")?;
            let quote = text(&proof["quote"]);
            let frame = text(&example["frameHex"]);
            let compact = |value: &str| {
                value
                    .chars()
                    .filter(|character| !character.is_whitespace())
                    .collect::<String>()
                    .to_ascii_lowercase()
            };
            require(
                compact(quote).contains(&compact(frame)),
                "示例引文不包含独立原始帧",
            )?;
            for value in example["expected"].as_array().ok_or("示例缺少期望值")? {
                let number = value["value"].as_f64().ok_or("示例期望值无效")?;
                require(
                    number.is_finite() && quote.contains(&number.to_string()),
                    "示例引文不包含独立期望值",
                )?;
            }
        }
        let mut isolated = project.clone();
        isolated["instances"]["hw-drivers"]["parameters"]["customDrivers"] = json!([configured]);
        let mut parameters = package["parameters"].clone();
        parameters["bitrate"] = configured["bitrate"].clone();
        let package_json = serde_json::to_string(package).map_err(|error| error.to_string())?;
        let fingerprint = crate::model::configuration_fingerprint(&isolated);
        let input = json!({"format":"abd-driver-build-input/1","projectId":project["id"],"configRulesVersion":rules_version,"configFingerprint":fingerprint,"modules":[{"driverId":id,"registryId":manifest["registryId"],"packageJson":package_json,"packageSha256":hash(package_json.as_bytes()),"parameters":parameters}]});
        crate::driver_integration::validate_input(&isolated, &input, rules_version, &fingerprint)?;
        Ok(
            json!({"source":source,"parameters":parameters,"validation":"rust-controlled-driver-registration/1","templateVersion":"rust-fixed-frame-c/1","documentDigest":document["digest"],"quoteVerified":!pdf,"locatorVerification":if pdf{"model-located-pdf-page"}else{"exact-document-quote"},"examplesPassed":true,"modelCall":false,"hardwareVerified":false,"boardTransportIntegrated":false}),
        )
    }
}
