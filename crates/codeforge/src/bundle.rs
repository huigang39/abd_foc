use serde_json::json;

pub struct BundleFile {
    pub name: &'static str,
    pub contents: String,
}

pub fn configuration_bundle(p: &rtcore::Project) -> Result<Vec<BundleFile>, String> {
    let issues = rtcore::validation::validate(p);
    if issues
        .iter()
        .any(|issue| issue.severity == rtcore::Severity::Error)
    {
        return Err("工程配置存在错误,请先在配置检查中解决后再导出。".into());
    }
    let document = crate::project_document(p);
    let configuration = serde_json::to_string_pretty(&document).map_err(|e| e.to_string())?;
    let mut pins = String::from("resource,peripheral,signal,pin\n");
    if let Some(resources) =
        document["instances"]["bsp-peripherals"]["parameters"]["resources"].as_array()
    {
        for resource in resources {
            if let Some(ports) = resource["pins"].as_object() {
                for (signal, pin) in ports {
                    let fields = [
                        resource["id"].as_str().unwrap_or(""),
                        resource["instance"].as_str().unwrap_or(""),
                        signal,
                        pin.as_str().unwrap_or(""),
                    ];
                    pins.push_str(&fields.map(csv_cell).join(","));
                    pins.push('\n');
                }
            }
        }
    }
    Ok(vec![
        BundleFile {
            name: "project.foc.json",
            contents: configuration,
        },
        BundleFile {
            name: "build-plan.json",
            contents: json!({"firmwareReady":false,"artifactKind":"configuration-only", "project":p.name, "configurationDigest":p.digest(), "target":document["target"], "build":document["build"]})
                .to_string(),
        },
        BundleFile {
            name: "pin-map.csv",
            contents: pins,
        },
        BundleFile {
            name: "README.txt",
            contents: "这是工程配置备份，尚未编译为可烧录固件。\n\n1. 在 ABD-FOC 中选择“打开工程”，打开 project.foc.json。\n2. 核对电机、驱动板和引脚，修正配置检查中的错误。\n3. 在“构建”中编译，成功后断开设备连接再烧录。\n\npin-map.csv：当前工程的外设引脚表。\nbuild-plan.json：目标与构建设置。\n".into(),
        },
    ])
}

fn csv_cell(value: &str) -> String {
    let value = if value.starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_owned()
    };
    format!("\"{}\"", value.replace('"', "\"\""))
}
