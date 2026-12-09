use crate::configuration::{items, mcu_definition, string};
use serde_json::{Value, json};

pub fn supports_neo_stack(project: &Value) -> bool {
    crate::configuration::canonical_mcu(string(&project["target"]["mcu"])) == "STM32H745"
        && project["target"]["board"] == "NEO"
}

pub fn neo_stack(project: &Value) -> Option<&'static str> {
    if !supports_neo_stack(project) {
        return None;
    }
    if enabled(project, "shared_memory") {
        Some("neofsa-cm4")
    } else if enabled(project, "ethercat") {
        Some("generated")
    } else {
        None
    }
}

pub fn select_neo_stack(project: &mut Value, stack: &str) -> Result<(), String> {
    if !supports_neo_stack(project) {
        return Err("当前驱动板不支持 neofsa 固件组合。".into());
    }
    let (transport, protocol, title) = match stack {
        "neofsa-cm4" => ("shared_memory", "neo_shared_memory", "共享内存"),
        "generated" => ("ethercat", "ethercat", "EtherCAT"),
        _ => return Err("未知的固件方案。".into()),
    };
    if neo_stack(project) == Some(stack)
        && (project["build"]["bootloader"]["enabled"] == true) == (stack == "generated")
    {
        return Ok(());
    }
    let mut next = project.clone();
    let module = &mut next["instances"]["app-communication"];
    module["enabled"] = json!(true);
    module["runtimeEnabled"] = json!(true);
    let params = &mut module["parameters"];
    let mut bus = items(&params["buses"])
        .iter()
        .find(|bus| bus["id"] == params["protocolBusId"])
        .or_else(|| items(&params["buses"]).first())
        .cloned()
        .unwrap_or_else(|| json!({"id":"comms-1"}));
    bus["name"] = json!(title);
    bus["transport"] = json!(transport);
    bus["protocol"] = json!(protocol);
    params["protocolBusId"] = bus["id"].clone();
    params["buses"] = json!([bus]);
    params["bus"] = json!(transport);
    params["protocol"] = json!(protocol);
    next["design"]["protocol"]["transport"] = json!(transport);
    configure_neo_stack(&mut next);
    validate(&next)?;
    crate::bootloader::resolve(&next)?;
    *project = next;
    Ok(())
}

pub fn configure_neo_stack(project: &mut Value) {
    let Some(stack) = neo_stack(project) else {
        return;
    };
    let definition = mcu_definition("STM32H745");
    if items(&project["memory"]["layout"]["banks"]).is_empty() {
        project["memory"]["layout"] = definition["memory"]["layout"].clone();
        project["memory"]["layout"]["board"] = json!("NEO");
        project["memory"]["layout"]["mcu"] = json!("STM32H745");
    }
    let placement = |bank: u8, sectors: &[u8]| {
        json!({
            "bankId":format!("internal-flash-{bank}"),
            "sectorIds":sectors.iter().map(|sector| format!("bank{bank}-sector{sector}")).collect::<Vec<_>>(),
            "budgetKiB":null
        })
    };
    if stack == "neofsa-cm4" {
        project["build"]
            .as_object_mut()
            .unwrap()
            .remove("bootloader");
        project["memory"]
            .as_object_mut()
            .unwrap()
            .remove("firmware");
        project["memory"]["placementMode"] = json!("layers");
        for (name, sector) in [
            ("hardware", 4),
            ("foc", 5),
            ("app", 6),
            ("parameters", 1),
            ("motion-calibration", 2),
            ("fault-records", 3),
        ] {
            project["memory"]["placements"][name] = placement(1, &[sector]);
        }
        project["execution"]["bootCore"] = json!("cm7");
        if let Some(assignments) = project["execution"]["assignments"].as_object_mut() {
            for core in assignments.values_mut() {
                *core = json!("cm7");
            }
        }
        project["execution"]["assignments"]["app-communication"] = json!("cm7");
    } else {
        project["memory"]["placementMode"] = json!("firmware");
        project["memory"]["firmware"] =
            json!({"cm7":placement(1, &[1,2]),"cm4":placement(2, &[0])});
        for (name, sector) in [
            ("parameters", 3),
            ("motion-calibration", 4),
            ("fault-records", 5),
        ] {
            project["memory"]["placements"][name] = placement(1, &[sector]);
        }
        for name in ["hardware", "foc", "app"] {
            project["memory"]["placements"][name] =
                json!({"bankId":"","sectorIds":[],"budgetKiB":null});
        }
        let boot_placement = |bank, sectors: &[u8]| {
            let mut value = placement(bank, sectors);
            value.as_object_mut().unwrap().remove("budgetKiB");
            value
        };
        project["build"]["bootloader"] = json!({"enabled":true,"core":"cm7","regions":{
            "loader":boot_placement(1,&[0]),
            "journal-a":boot_placement(1,&[6]),"journal-b":boot_placement(1,&[7]),
            "package-a":boot_placement(2,&[1,2,3]),"package-b":boot_placement(2,&[4,5,6])
        }});
        project["execution"]["assignments"]["app-communication"] = json!("cm4");
    }
}

pub fn supports_shared_memory(project: &Value) -> bool {
    items(&mcu_definition(string(&project["target"]["mcu"]))["cores"]).len() == 2
}

pub fn enabled(project: &Value, transport: &str) -> bool {
    let module = &project["instances"]["app-communication"];
    module["enabled"] == true
        && module["runtimeEnabled"] == true
        && (module["parameters"]["bus"] == transport
            || items(&module["parameters"]["buses"])
                .iter()
                .any(|bus| bus["transport"] == transport))
}

pub fn validate(project: &Value) -> Result<(), String> {
    if !enabled(project, "shared_memory") {
        return Ok(());
    }
    if !supports_shared_memory(project) {
        return Err("共享内存通信仅适用于双核 MCU。".into());
    }
    if enabled(project, "ethercat") {
        return Err("共享内存复用原 CM4 固件，不能同时生成 EtherCAT 通信固件。".into());
    }
    if project["build"]["bootloader"]["enabled"] == true {
        return Err(
            "复用 neofsa CM4 时须保留原 Bootloader；生成新版 Bootloader 请选择生成 ABD-FOC 方案。"
                .into(),
        );
    }
    if crate::configuration::canonical_mcu(string(&project["target"]["mcu"])) != "STM32H745"
        || project["target"]["board"] != "NEO"
    {
        return Err("当前共享内存协议适配 NEO 的 STM32H745 CM4 通信固件。".into());
    }
    if project["execution"]["assignments"]["app-communication"] != "cm7" {
        return Err("复用 CM4 固件时，共享内存通信接口须在 CM7 运行。".into());
    }
    if project["execution"]["bootCore"] != "cm7"
        || project["execution"]["assignments"]
            .as_object()
            .into_iter()
            .flatten()
            .any(|(_, core)| core == "cm4")
    {
        return Err("复用 neofsa CM4 时，生成的硬件、算法和应用模块须全部在 CM7 运行。".into());
    }
    if items(&project["instances"]["app-communication"]["parameters"]["buses"]).len() != 1 {
        return Err("共享内存通信须独占主通信通道。".into());
    }
    Ok(())
}
