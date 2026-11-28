use serde_json::{Value, json};

pub const FAULTS: &[(u32, &str, &str)] = &[
    (1, "adc", "电流采样异常"),
    (2, "phase_current", "相电流过流"),
    (4, "bus_voltage", "母线欠压/过压"),
    (4096, "encoder_timeout", "编码器通信超时"),
    (8192, "encoder_checksum", "编码器数据校验失败"),
    (16, "command", "控制指令超时或无效"),
    (32, "numeric", "控制数值异常"),
    (64, "timing", "控制周期异常"),
    (128, "calibration", "校准检查未通过（设备未提供具体原因）"),
    (256, "hardware", "旧硬件故障位（未提供具体来源）"),
    (512, "phase_current_offset", "电流采样零偏超限"),
    (1024, "phase_loss", "电机缺相"),
    (2048, "encoder_electrical_offset", "需要电角度校准"),
    (16384, "calibration_travel", "校准转动行程异常"),
    (32768, "calibration_direction", "校准编码器方向不一致"),
    (65536, "calibration_angle", "校准电角度偏差超限"),
    (131072, "calibration_output", "校准出轴运动不匹配"),
    (262144, "calibration_coherence", "校准测量结果过于分散"),
    (
        crate::temperature::MOTOR_FAULT,
        "motor_overtemperature",
        "电机过温",
    ),
    (
        crate::temperature::INVERTER_FAULT,
        "inverter_overtemperature",
        "逆变器过温",
    ),
];

pub const FAULT_CATEGORIES: [&str; 4] = ["机械", "硬件", "软件", "校准"];
pub const CALIBRATION_FAULTS: &[(u8, &str)] = &[
    (1, "calibration_travel"),
    (2, "calibration_direction"),
    (3, "calibration_angle"),
    (4, "calibration_output"),
    (5, "calibration_coherence"),
];

pub fn fault_category(kind: &str) -> &'static str {
    match kind {
        "motor_overtemperature" => "机械",
        "inverter_overtemperature" => "硬件",
        "calibration"
        | "encoder_electrical_offset"
        | "calibration_travel"
        | "calibration_direction"
        | "calibration_angle"
        | "calibration_output"
        | "calibration_coherence" => "校准",
        "adc"
        | "phase_current"
        | "bus_voltage"
        | "phase_loss"
        | "phase_current_offset"
        | "encoder_timeout"
        | "encoder_checksum"
        | "hardware"
        | "predriver" => "硬件",
        _ => "软件",
    }
}

pub fn fault_description(kind: &str) -> &'static str {
    match kind {
        "motor_overtemperature" => {
            "电机有效温度达到警告阈值时提示，达到过温阈值时关闭输出。降至恢复温度后才允许解除；无效温度不作为正常值，输出保持关闭。"
        }
        "inverter_overtemperature" => {
            "逆变器有效温度达到警告阈值时提示，达到过温阈值时关闭输出。降至恢复温度后才允许解除；无效温度不作为正常值，输出保持关闭。"
        }
        "adc" => {
            "电流 ADC 转换未完成、发生溢出，或采样值无效、达到配置的量程边界。检查采样通道、采样时序和电流检测电路。"
        }
        "phase_current" => {
            "任一相采样电流的绝对值超过有效电流上限。上限取电机、驱动器和电流采样可测范围中的最小值。"
        }
        "bus_voltage" => {
            "母线采样电压低于驱动器电压下限或高于上限；采样值无效或不大于 0 也会触发。当前欠压、过压共用此故障位。"
        }
        "phase_current_offset" => {
            "上电自动测量电流零点时，任一相 ADC 平均值偏离半量程的幅度超过零偏容差。检查零电流状态、传感器偏置和采样电路。"
        }
        "phase_loss" => {
            "输出使能且电机转动时，某相电流能量持续明显低于其余两相，达到配置的检测时间后报错。检测需要完整电角周期和足够电流，不能用于判断静止堵转。"
        }
        "encoder_timeout" => {
            "控制或校准所需的编码器未在规定时间内返回有效反馈，或反馈数据超过有效期。检查编码器供电、接线及通信。"
        }
        "encoder_checksum" => {
            "控制或校准所需的编码器数据帧校验失败、状态字段不符或角度数值无效。检查通信干扰、帧格式与编码器状态。"
        }
        "encoder_electrical_offset" => {
            "使用编码器电角度反馈时，尚未完成有效的电角度零位校准，或校准偏置、方向数据无效。完成校准或恢复同设备的有效校准备份。"
        }
        "command" => {
            "使能或校准期间控制指令超过配置的有效期，或请求了无效的控制模式、互相冲突的使能与校准操作。检查指令更新周期及请求状态。"
        }
        "numeric" => {
            "指令、采样换算、电流环、速度环或调制运算出现无效数值（NaN、无穷大），或 PWM 占空比超出允许范围。检查参数、输入数据和计算结果。"
        }
        "timing" => {
            "执行预算限制一次控制中断的处理耗时；最大间隔限制相邻两次控制中断的间隔。100% 为一个 PWM 触发的采样中断周期，不乘电流环分频。"
        }
        "calibration_travel" => {
            "校准扫角时，电机实际转动行程不足、过大或无法计算。检查轴是否受阻、校准电流、极对数及编码器反馈。"
        }
        "calibration_direction" => {
            "不同扫角周期测得的电机编码器方向不一致。检查编码器反馈和电机跟随情况。"
        }
        "calibration_angle" => {
            "同向重复测量或正反向测量的电角度偏差超过允许范围。检查编码器反馈、机械回差和扫角跟随情况。"
        }
        "calibration_output" => {
            "使用出轴速度反馈时，出轴反馈无效、转动行程与减速比不符或方向不一致。检查传动连接、减速比和出轴编码器。"
        }
        "calibration_coherence" => {
            "多轮电角度测量的集中程度不足，不能得到可靠零位。检查反馈噪声和运动重复性。"
        }
        _ => "",
    }
}

pub fn fault_unavailable_reason(kind: &str) -> Option<&'static str> {
    match kind {
        "hardware" | "predriver" => {
            Some("当前固件未接入对应的硬件保护输入，此条目无法检测实际运行故障，请移除。")
        }
        _ => None,
    }
}

pub fn fault_mask(kind: &str) -> Option<u32> {
    FAULTS.iter().find(|(_, id, _)| *id == kind).map(|f| f.0)
}

pub fn manual_recovery_required(kind: &str) -> bool {
    matches!(
        kind,
        "adc"
            | "encoder_timeout"
            | "encoder_checksum"
            | "command"
            | "numeric"
            | "timing"
            | "calibration"
            | "calibration_travel"
            | "calibration_direction"
            | "calibration_angle"
            | "calibration_output"
            | "calibration_coherence"
            | "hardware"
            | "phase_loss"
    )
}

pub fn fields() -> Value {
    json!([
        {"key":"adcRailPercent","label":"ADC 量程边界","group":"protection","type":"number","unit":"%","default":0.2,"min":0.001,"max":10},
        {"key":"calibrationStartS","label":"启动时间","group":"calibration","type":"number","unit":"s","default":1.2,"min":0.01,"max":30},
        {"key":"calibrationRampS","label":"电流斜坡","group":"calibration","type":"number","unit":"s","default":1,"min":0.01,"max":30},
        {"key":"calibrationSweepS","label":"扫角时间","group":"calibration","type":"number","unit":"s","default":1,"min":0.01,"max":30},
        {"key":"calibrationHoldS","label":"保持时间","group":"calibration","type":"number","unit":"s","default":1,"min":0.01,"max":30},
        {"key":"calibrationTravelMinPi","label":"最小电角行程","group":"calibration","type":"number","unit":"π","default":1,"min":0.01,"max":2},
        {"key":"calibrationTravelMaxPi","label":"最大电角行程","group":"calibration","type":"number","unit":"π","default":3,"min":2,"max":10},
        {"key":"calibrationRepeatDeg","label":"同向偏差上限","group":"calibration","type":"number","unit":"deg","default":30,"min":0.1,"max":90},
        {"key":"calibrationReverseDeg","label":"正反向偏差上限","group":"calibration","type":"number","unit":"deg","default":90,"min":0.1,"max":180},
        {"key":"calibrationOutputMinRatio","label":"出轴行程下限比","group":"calibration","type":"number","unit":"","default":0.25,"min":0.001,"max":1},
        {"key":"calibrationOutputMaxRatio","label":"出轴行程上限比","group":"calibration","type":"number","unit":"","default":4,"min":1,"max":10},
        {"key":"calibrationCoherence","label":"测量一致性下限","group":"calibration","type":"number","unit":"","default":0.5,"min":0.1,"max":1}
    ])
}

pub fn defaults() -> Value {
    let mut result = json!({});
    for field in fields().as_array().unwrap() {
        result[field["key"].as_str().unwrap()] = field["default"].clone();
    }
    result
}

pub fn fixed_rules() -> Value {
    json!({
        "watchdog":{"instance":"IWDG1","prescaler":32,"reload":249,"feed":"completed-control-frame"},
        "faultSelection":"only-project-fault-list",
        "invalidFrameHandling":"reject-without-unconfigured-fault",
        "temperatureValidity":"two-sampling-periods",
        "enableRequires":["valid-feedback","current-offset","electrical-alignment"],
        "controlOwnership":"exclusive-first-owner-jlink-first-on-tie",
        "phaseLoss":{"minWindowUs":10000,"maxWindowUs":10000000,"minSamples":32,"minElectricalTurns":1,
            "otherPhaseMinRmsA":0.5,"relativeEnergyMax":0.09,"energyFloorA2":0.0025,"coverageMin":0.95},
        "calibration":{"sweepsPerPolePair":2,"minimumOutputTravelRad":0.000001},
        "ethercat":{"qspiPrescaler":19,"accessTimeoutMs":2,"resetLowMs":20,"resetWaitMs":100,"startupTimeoutMs":200,
            "mailboxAddress":0x38000400u32,"statusAddress":0x38000600u32},
        "mailboxLeaseRangeUs":[20000,1000000],"faultCodes":"fixed-bitmask-project-code-is-label-only"
    })
}

pub fn initialize(project: &mut Value) {
    crate::cache_policy::initialize(project);
    crate::control_timing::initialize(project);
    migrate_encoder_faults(project);
    migrate_calibration_faults(project);
    let old = project
        .get("firmwarePolicy")
        .cloned()
        .unwrap_or(Value::Null);
    if project.get("firmwarePolicy").is_none() {
        project["firmwarePolicy"] = defaults();
    }
    let timeout = old
        .get("commandTimeoutMs")
        .or_else(|| {
            project
                .pointer("/instances/app-communication/parameters/timeoutMs")
                .filter(|value| !value.is_null())
        })
        .or_else(|| {
            project
                .pointer("/instances/app-comms/parameters/timeoutMs")
                .filter(|value| !value.is_null())
        })
        .cloned()
        .unwrap_or(json!(100));
    for fault in project
        .pointer_mut("/design/faults")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .filter(|fault| fault["detection"]["kind"] == "command")
    {
        if let Some(detection) = fault["detection"].as_object_mut() {
            detection
                .entry("timeoutMs")
                .or_insert_with(|| timeout.clone());
        }
    }
    if matches!(
        project["build"]["firmwareTarget"].as_str(),
        Some("foc-v1" | "minimum-foc-v1")
    ) {
        for id in ["app-communication", "app-comms"] {
            if let Some(parameters) = project
                .pointer_mut(&format!("/instances/{id}/parameters"))
                .and_then(Value::as_object_mut)
            {
                parameters.remove("timeoutMs");
                for bus in parameters
                    .get_mut("buses")
                    .and_then(Value::as_array_mut)
                    .into_iter()
                    .flatten()
                {
                    if let Some(bus) = bus.as_object_mut() {
                        bus.remove("timeoutMs");
                    }
                }
            }
        }
    }
    crate::schedule::initialize(project);
    if let Some(policy) = project["firmwarePolicy"].as_object_mut() {
        for key in [
            "commandTimeoutMs",
            "feedbackPeriodUs",
            "temperatureFreshUs",
            "inverterDividerOhm",
            "motorDividerOhm",
        ] {
            policy.remove(key);
        }
    }
    let mut resource_paths: Vec<_> = ["bsp-peripherals", "hw-board"]
        .iter()
        .map(|id| format!("/instances/{id}/parameters/resources"))
        .collect();
    for index in 0..project["catalog"]["drivers"].as_array().map_or(0, Vec::len) {
        for id in ["bsp-peripherals", "hw-board"] {
            resource_paths.push(format!("/catalog/drivers/{index}/hardware/{id}/resources"));
        }
    }
    for path in resource_paths {
        let Some(resources) = project.pointer_mut(&path).and_then(Value::as_array_mut) else {
            continue;
        };
        for resource in resources
            .iter_mut()
            .filter(|r| r["preset"] == "temperature")
        {
            let motor = resource["name"] != "逆变器温度";
            let key = if motor {
                "motorDividerOhm"
            } else {
                "inverterDividerOhm"
            };
            if let Some(settings) = resource["settings"].as_object_mut() {
                settings.entry("dividerOhm").or_insert_with(|| {
                    old.get(key)
                        .cloned()
                        .unwrap_or(json!(if motor { 10000 } else { 3300 }))
                });
            }
        }
    }
}

fn migrate_calibration_faults(project: &mut Value) {
    let Some(faults) = project
        .pointer_mut("/design/faults")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    let legacy: Vec<_> = faults
        .iter()
        .filter(|f| f["detection"]["kind"] == "calibration")
        .cloned()
        .collect();
    faults.retain(|f| f["detection"]["kind"] != "calibration");
    for original in legacy {
        for (_, kind) in CALIBRATION_FAULTS {
            if faults.iter().any(|f| f["detection"]["kind"] == *kind) {
                continue;
            }
            let mut fault = original.clone();
            let id = (1u32..)
                .map(|n| format!("fault-{kind}-{n}"))
                .find(|id| !faults.iter().any(|f| f["id"] == *id))
                .unwrap();
            let code = (0x4001u32..)
                .find(|code| !faults.iter().any(|f| f["code"] == *code))
                .unwrap();
            fault["id"] = json!(id);
            fault["code"] = json!(code);
            fault["name"] = json!(kind.to_uppercase());
            fault["detection"]["kind"] = json!(kind);
            faults.push(fault);
        }
    }
}

fn migrate_encoder_faults(project: &mut Value) {
    let Some(faults) = project
        .pointer_mut("/design/faults")
        .and_then(Value::as_array_mut)
    else {
        return;
    };
    let old: Vec<_> = faults
        .iter()
        .filter(|f| f["detection"]["kind"] == "encoder")
        .cloned()
        .collect();
    faults.retain(|f| f["detection"]["kind"] != "encoder");
    for original in old {
        for kind in ["encoder_timeout", "encoder_checksum"] {
            if faults.iter().any(|f| f["detection"]["kind"] == kind) {
                continue;
            }
            let mut fault = original.clone();
            if faults.iter().any(|f| f["id"] == fault["id"]) {
                let id = (1u32..)
                    .map(|n| format!("fault-{kind}-{n}"))
                    .find(|id| !faults.iter().any(|f| f["id"] == *id))
                    .unwrap();
                fault["id"] = json!(id);
            }
            if faults.iter().any(|f| f["code"] == fault["code"]) {
                let code = (0x4001u32..)
                    .find(|code| !faults.iter().any(|f| f["code"] == *code))
                    .unwrap();
                fault["code"] = json!(code);
            }
            fault["name"] = json!(format!(
                "{}_{}",
                original["name"].as_str().unwrap_or("ENCODER"),
                if kind == "encoder_timeout" {
                    "TIMEOUT"
                } else {
                    "CHECKSUM"
                }
            ));
            fault["detection"]["kind"] = json!(kind);
            faults.push(fault);
        }
    }
}

pub fn command_timeout_us(project: &Value) -> Result<u32, String> {
    let mut faults = project["design"]["faults"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|fault| fault["detection"]["kind"] == "command");
    let Some(fault) = faults.next() else {
        return Ok(0);
    };
    if faults.next().is_some() {
        return Err("指令故障不能重复添加。".into());
    }
    let timeout = fault["detection"]["timeoutMs"]
        .as_f64()
        .filter(|ms| ms.is_finite() && (20.0..=1000.0).contains(ms) && ms.fract() == 0.0)
        .ok_or("请在故障中设置超时时间：20～1000 ms 的整数。")?;
    Ok((timeout * 1000.0) as u32)
}

pub fn resolve(project: &Value) -> Result<Value, String> {
    let definitions = fields();
    let defaults = defaults();
    let value = project.get("firmwarePolicy").unwrap_or(&defaults);
    let map = value.as_object().ok_or("固件策略格式无效。")?;
    for key in map.keys() {
        if !definitions
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["key"] == *key)
        {
            return Err(format!("不支持的固件策略：{key}。"));
        }
    }
    for field in definitions.as_array().unwrap() {
        let key = field["key"].as_str().unwrap();
        let number = value[key]
            .as_f64()
            .ok_or_else(|| format!("请填写{}。", field["label"].as_str().unwrap()))?;
        if !number.is_finite()
            || number < field["min"].as_f64().unwrap()
            || number > field["max"].as_f64().unwrap()
            || (field["integer"] == true && number.fract() != 0.0)
        {
            return Err(format!(
                "{}应为 {}～{}{}。",
                field["label"].as_str().unwrap(),
                field["min"],
                field["max"],
                if field["integer"] == true {
                    "的整数"
                } else {
                    ""
                }
            ));
        }
    }
    if value["calibrationStartS"].as_f64() < value["calibrationRampS"].as_f64() {
        return Err("校准启动时间不能短于电流斜坡。".into());
    }
    if value["calibrationTravelMaxPi"].as_f64() <= value["calibrationTravelMinPi"].as_f64() {
        return Err("校准最大行程必须大于最小行程。".into());
    }
    Ok(value.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectable_faults_have_codes_and_implemented_detection_conditions() {
        use crate::configuration::{catalog, items, label};
        let mut masks = std::collections::HashSet::new();
        for preset in items(&catalog()["faults"]) {
            let kind = preset["id"].as_str().unwrap();
            if fault_unavailable_reason(kind).is_some() {
                assert!(preset["template"].is_null(), "Unavailable fault: {kind}");
            }
            if preset["template"].is_null() {
                continue;
            }
            let &(mask, _, title) = FAULTS.iter().find(|(_, id, _)| *id == kind).unwrap();
            assert!(masks.insert(mask), "Duplicate code: {kind}");
            assert!(!fault_description(kind).is_empty(), "No condition: {kind}");
            assert_eq!(label(&preset["title"]), title);
        }
    }

    #[test]
    fn legacy_calibration_selection_expands_without_overwriting_specific_settings() {
        let mut p = json!({"design":{"faults":[
            {"id":"old","code":17000,"name":"CALIBRATION","action":"stop","latched":true,"recovery":"command","detection":{"kind":"calibration"}},
            {"id":"custom","code":17001,"name":"Custom","action":"stop","latched":true,"recovery":"command","detection":{"kind":"calibration_angle"}}
        ]}});
        let custom = p["design"]["faults"][1].clone();
        initialize(&mut p);
        let faults = p["design"]["faults"].as_array().unwrap();
        assert_eq!(faults.len(), 5);
        assert_eq!(faults[0], custom);
        assert_eq!(
            faults
                .iter()
                .map(|f| f["id"].as_str().unwrap())
                .collect::<std::collections::HashSet<_>>()
                .len(),
            5
        );
        assert_eq!(
            faults
                .iter()
                .map(|f| f["code"].as_u64().unwrap())
                .collect::<std::collections::HashSet<_>>()
                .len(),
            5
        );
        for (_, kind) in CALIBRATION_FAULTS {
            let f = faults
                .iter()
                .find(|f| f["detection"]["kind"] == *kind)
                .unwrap();
            assert_eq!(f["action"], "stop");
            assert!(manual_recovery_required(kind));
        }
        let once = p.clone();
        initialize(&mut p);
        assert_eq!(p, once);
    }

    #[test]
    fn encoder_protection_migration_preserves_selection_and_settings() {
        let mut project = json!({"design":{"faults":[]}});
        initialize(&mut project);
        assert_eq!(project["design"]["faults"], json!([]));
        let original = json!({"id":"existing-encoder","code":16385,"name":"ENCODER",
            "source":"bsp-drivers","severity":"error","action":"stop","latched":true,
            "recovery":"command","description":"custom","detection":{"kind":"encoder"}});
        project["design"]["faults"] = json!([original]);
        initialize(&mut project);
        let faults = project["design"]["faults"].as_array().unwrap();
        assert_eq!(faults.len(), 2);
        assert_ne!(faults[0]["id"], faults[1]["id"]);
        assert_ne!(faults[0]["code"], faults[1]["code"]);
        for (fault, kind) in faults.iter().zip(["encoder_timeout", "encoder_checksum"]) {
            assert_eq!(fault["detection"]["kind"], kind);
            for field in [
                "source",
                "severity",
                "action",
                "latched",
                "recovery",
                "description",
            ] {
                assert_eq!(fault[field], original[field]);
            }
        }
        let migrated = project.clone();
        initialize(&mut project);
        assert_eq!(project, migrated);
        project["design"]["faults"]
            .as_array_mut()
            .unwrap()
            .push(original);
        initialize(&mut project);
        assert_eq!(project, migrated);
    }

    #[test]
    fn communication_settings_migrate_without_enabling_a_fault() {
        let original = json!({"build":{"firmwareTarget":"foc-v1"},
            "firmwarePolicy":{"commandTimeoutMs":250,"feedbackPeriodUs":5000},
            "instances":{"app-communication":{"parameters":{"timeoutMs":100,"buses":[{"id":"ethercat","timeoutMs":100}]}}},
            "design":{"faults":[]}});
        for configured in [false, true] {
            let mut project = original.clone();
            if configured {
                project["design"]["faults"] = json!([{"detection":{"kind":"command"}}]);
            }
            initialize(&mut project);
            assert_eq!(
                command_timeout_us(&project).unwrap(),
                if configured { 250000 } else { 0 }
            );
            assert_eq!(
                project["design"]["faults"].as_array().unwrap().len(),
                usize::from(configured)
            );
            assert!(project["firmwarePolicy"].get("commandTimeoutMs").is_none());
            assert!(project["firmwarePolicy"].get("feedbackPeriodUs").is_none());
            assert!(
                project["instances"]["app-communication"]["parameters"]
                    .get("timeoutMs")
                    .is_none()
            );
            assert_eq!(
                project["instances"]["app-communication"]["parameters"]["buses"][0],
                json!({"id":"ethercat"})
            );
            let migrated = project.clone();
            initialize(&mut project);
            assert_eq!(project, migrated);
        }
        let mut project = original;
        project["design"]["faults"] = json!([{"detection":{"kind":"command","timeoutMs":400}}]);
        initialize(&mut project);
        assert_eq!(command_timeout_us(&project).unwrap(), 400000);
    }

    #[test]
    fn command_fault_requires_one_valid_timeout() {
        let mut project =
            json!({"design":{"faults":[{"detection":{"kind":"command","timeoutMs":100}}]}});
        assert_eq!(command_timeout_us(&project).unwrap(), 100000);
        for invalid in [
            Value::Null,
            json!(0),
            json!(19),
            json!(1001),
            json!(20.5),
            json!("100"),
        ] {
            project["design"]["faults"][0]["detection"]["timeoutMs"] = invalid;
            assert!(command_timeout_us(&project).is_err());
        }
        project["design"]["faults"][0]["detection"]["timeoutMs"] = json!(100);
        let duplicate = project["design"]["faults"][0].clone();
        project["design"]["faults"]
            .as_array_mut()
            .unwrap()
            .push(duplicate);
        assert!(command_timeout_us(&project).is_err());
    }

    #[test]
    fn temperature_settings_migrate_without_adding_faults_or_overwriting_channel_values() {
        let resources = json!([
            {"preset":"temperature","name":"逆变器温度","settings":{}},
            {"preset":"temperature","name":"电机温度 UV 相","settings":{}},
            {"preset":"temperature","name":"电机温度 VW 相","settings":{"dividerOhm":9999}}
        ]);
        let mut p = json!({"firmwarePolicy":defaults(),"build":{"firmwareTarget":"foc-v1"},"design":{"faults":[],"schedule":{"tasks":[]}},
            "instances":{"bsp-peripherals":{"parameters":{"resources":resources}}},
            "catalog":{"drivers":[{"hardware":{"bsp-peripherals":{"resources":resources}}}]}});
        let policy = p["firmwarePolicy"].as_object_mut().unwrap();
        policy.insert("temperaturePeriodUs".into(), json!(10000));
        policy.insert("temperatureFreshUs".into(), json!(500000));
        policy.insert("inverterDividerOhm".into(), json!(4700));
        policy.insert("motorDividerOhm".into(), json!(12000));
        initialize(&mut p);
        assert_eq!(
            crate::schedule::temperature_frequency_hz(&p).unwrap(),
            100.0
        );
        assert!(p["firmwarePolicy"].get("temperaturePeriodUs").is_none());
        assert!(p["firmwarePolicy"].get("temperatureFreshUs").is_none());
        assert!(p["firmwarePolicy"].get("motorDividerOhm").is_none());
        for resources in [
            &p["instances"]["bsp-peripherals"]["parameters"]["resources"],
            &p["catalog"]["drivers"][0]["hardware"]["bsp-peripherals"]["resources"],
        ] {
            assert_eq!(resources[0]["settings"]["dividerOhm"], 4700);
            assert_eq!(resources[1]["settings"]["dividerOhm"], 12000);
            assert_eq!(resources[2]["settings"]["dividerOhm"], 9999);
        }
        assert_eq!(p["design"]["faults"], json!([]));
        assert!(resolve(&p).is_ok());
        let migrated = p.clone();
        initialize(&mut p);
        assert_eq!(p, migrated);
    }

    #[test]
    fn explicit_policy_rejects_missing_unknown_and_invalid_values() {
        let mut p = json!({});
        initialize(&mut p);
        assert!(resolve(&p).is_ok());
        p["firmwarePolicy"]["adcRailPercent"] = json!(0);
        assert!(resolve(&p).is_err());
        p["firmwarePolicy"] = defaults();
        p["firmwarePolicy"]
            .as_object_mut()
            .unwrap()
            .remove("adcRailPercent");
        assert!(resolve(&p).is_err());
        p["firmwarePolicy"] = defaults();
        p["firmwarePolicy"]["unknown"] = json!(true);
        assert!(resolve(&p).is_err());
    }
}
