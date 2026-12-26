use crate::generator::{array, at, issue, text};
use crate::platforms::Platform;
use serde_json::{Value, json};

fn unsigned(value: &Value) -> Option<u32> {
    value
        .as_f64()
        .filter(|n| n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(n))
        .map(|n| n as u32)
}

pub fn inspect(project: &Value, platform: &Platform) -> Value {
    let board = &project["instances"]["hw-peripherals"]["parameters"];
    let driver = crate::model::active_equipment(project, "drivers");
    let resources = array(&board["resources"]);
    let mut issues = vec![];
    let phases: Vec<_> = ["u", "v", "w"]
        .into_iter()
        .filter_map(|role| {
            let rows: Vec<_> = resources
                .iter()
                .filter(|r| r["preset"] == "phase-current" && r["role"] == role)
                .collect();
            if rows.len() == 1 { Some(rows[0]) } else { None }
        })
        .collect();
    let buses: Vec<_> = resources
        .iter()
        .filter(|r| r["preset"] == "bus-voltage")
        .collect();
    if phases.len() != 3
        || buses.len() != 1
        || resources
            .iter()
            .filter(|r| r["preset"] == "phase-current")
            .count()
            != 3
    {
        issues.push(issue(
            "board-sampling",
            "请为三相电流分别选择 U, V, W 角色, 并配置一路母线电压采样",
            "hw-peripherals.resources",
        ));
    }
    let phase_cycles: Vec<_> = phases
        .iter()
        .map(|p| p["settings"]["sampleCycles"].clone())
        .collect();
    let mut parameters = json!({
        "pwm_hz":board["pwmHz"], "deadtime_ns":board["deadtimeNs"],
        "adc_clock_hz":board["adcClockHz"], "adc_bits":board["adcBits"],
        "phase_sample_cycles":phase_cycles,
        "bus_sample_cycles":buses.first().map(|b| &b["settings"]["sampleCycles"]),
        "adc_reference_v":board["adcReferenceV"], "bus_voltage_scale":driver["busVoltageScale"],
        "duty_min":at(project,"algo-modulation","dutyMin"), "duty_max":at(project,"algo-modulation","dutyMax"),
        "temperature_models":[0,0], "temperature_sample_cycles":[0,0], "temperature_divider_ohm":[0,0]
    });
    for key in ["pwm_hz", "deadtime_ns", "adc_clock_hz", "adc_bits"] {
        match unsigned(&parameters[key]) {
            Some(value) => parameters[key] = json!(value),
            None => issues.push(issue(
                "board-parameter",
                &format!("{key} 必须是 32 位非负整数"),
                "hw-peripherals",
            )),
        }
    }
    for key in [
        "pwm_hz",
        "adc_clock_hz",
        "adc_bits",
        "adc_reference_v",
        "bus_voltage_scale",
        "bus_sample_cycles",
    ] {
        if parameters[key]
            .as_f64()
            .is_none_or(|n| n <= 0.0 || !(n as f32).is_finite())
        {
            issues.push(issue(
                "board-parameter",
                &format!("驱动板缺少有效参数: {key}"),
                "hw-peripherals",
            ));
        }
    }
    if parameters["deadtime_ns"].as_u64().is_none()
        || phase_cycles
            .iter()
            .any(|v| v.as_f64().is_none_or(|n| n <= 0.0))
    {
        issues.push(issue(
            "board-sampling",
            "请填写有效死区和相电流采样周期",
            "hw-peripherals",
        ));
    }
    let sensors = &project["instances"]["hw-drivers"]["parameters"];
    let encoder = encoder(project, platform, &mut issues);
    let torque = crate::generator::foc_torque::inspect(project, &mut issues);
    let actuator = crate::model::active_equipment(project, "actuators");
    let mut models = [0u32; 2];
    let mut cycles = [0.0; 2];
    let mut dividers = [0.0; 2];
    for row in resources
        .iter()
        .filter(|r| r["preset"] == "temperature" && !text(&r["instance"]).is_empty())
    {
        let index = match text(&row["role"]) {
            "inverter" => 0,
            "motor" => 1,
            _ => {
                issues.push(issue(
                    "board-temperature",
                    "请选择温度通道角色: 驱动板或电机",
                    "hw-peripherals.resources",
                ));
                continue;
            }
        };
        let model = if index == 1 {
            &actuator["motor"]["ntcModel"]
        } else {
            &row["settings"]["ntcModel"]
        };
        let model = match text(model) {
            "PT5_25E2" => 1,
            "NCP15XV103J03RC" => 2,
            "CA_NTC24C018" => 3,
            _ => 0,
        };
        let cycle = row["settings"]["sampleCycles"].as_f64().unwrap_or(0.0);
        let divider = row["settings"]["dividerOhm"].as_f64().unwrap_or(0.0);
        if models[index] != 0
            || model == 0
            || cycle <= 0.0
            || !(1.0..=1e6).contains(&divider)
            || row["settings"]["adcBits"] != board["adcBits"]
        {
            issues.push(issue(
                "board-temperature",
                "温度通道重复或参数无效, 请检查 NTC, 分压电阻和 ADC 配置",
                "hw-peripherals.resources",
            ));
        }
        models[index] = model;
        cycles[index] = cycle;
        dividers[index] = divider;
    }
    for (kind, index) in [
        ("inverter_overtemperature", 0),
        ("motor_overtemperature", 1),
    ] {
        if models[index] == 0
            && array(&project["design"]["faults"])
                .iter()
                .any(|f| f["detection"]["kind"] == kind)
        {
            issues.push(issue(
                "board-temperature",
                "过温保护缺少对应温度采样通道",
                "hw-peripherals.resources",
            ));
        }
    }
    parameters["temperature_models"] = json!(models);
    parameters["temperature_sample_cycles"] = json!(cycles);
    parameters["temperature_divider_ohm"] = json!(dividers);
    if pin(project, text(&sensors["gateDriverEnablePin"])).is_none() {
        issues.push(issue(
            "board-gate",
            "请选择平台包已定义的驱动器使能引脚",
            "hw-drivers.gateDriverEnablePin",
        ));
    }
    let flash = flash(project, platform).unwrap_or_else(|e| {
        issues.push(issue("board-flash", &e, "memory"));
        Value::Null
    });
    json!({"id":platform.id,"ready":issues.is_empty(),"issues":issues,"hardwareVerified":false,
        "parameters":parameters,"encoder":encoder,"torque":torque,"flash":flash,
        "memoryPolicy":platform.memory_policy,"effectiveCoreConfigs":crate::generator::foc_board::effective_core_configs(project)})
}

fn encoder(project: &Value, platform: &Platform, issues: &mut Vec<Value>) -> Value {
    let p = &project["instances"]["hw-drivers"]["parameters"];
    if p["encoderCapability"] != "present" && p["outputEncoderCapability"] != "present" {
        return json!({});
    }
    if !platform.supports("encoder") {
        issues.push(issue(
            "platform-encoder",
            "此平台适配包尚未提供编码器支持",
            "hw-drivers.encoderCapability",
        ));
        return json!({});
    }
    let command = |prefix: &str| {
        array(&p[format!("{prefix}Commands")])
            .iter()
            .find(|c| c["purpose"] == "data")
            .cloned()
            .unwrap_or(Value::Null)
    };
    let motor = command("motorEncoder");
    let output = command("outputEncoder");
    if p["outputEncoderCapability"] == "absent" {
        return single_encoder(project, &motor, issues);
    }
    let byte = |v: &Value| u8::from_str_radix(text(v).trim(), 16).ok();
    let rate = p["motorEncoderRateHz"].as_f64().unwrap_or(0.0);
    if p["encoderCapability"] != "present"
        || p["outputEncoderCapability"] != "present"
        || p["motorEncoderInterface"] != "uart"
        || p["outputEncoderInterface"] != "uart"
        || p["motorEncoderResource"] != p["outputEncoderResource"]
        || rate <= 0.0
        || p["motorEncoderRateHz"] != p["outputEncoderRateHz"]
        || byte(&motor["requestHex"]).is_none()
        || byte(&motor["headerHex"]).is_none()
        || [(&motor, 1), (&output, 4)].iter().any(|(c, offset)| {
            c["frameBytes"] != 9
                || c["dataOffset"] != *offset
                || c["dataBits"] != 24
                || c["dataType"] != "unsigned"
                || c["byteOrder"] != "little"
                || c["checksum"] != "xor8"
        })
    {
        issues.push(issue(
            "platform-encoder",
            "当前编码器驱动需要共享 UART 的双轴 9 字节帧, 请选择匹配的编码器配置",
            "hw-drivers",
        ));
    }
    let resource = array(&project["instances"]["hw-peripherals"]["parameters"]["resources"])
        .iter()
        .find(|r| r["id"] == p["motorEncoderResource"]);
    if resource.is_none_or(|r| {
        instance(project, text(&r["instance"])).is_none()
            || ["TX", "RX", "DE"]
                .iter()
                .any(|key| pin(project, text(&r["pins"][key])).is_none())
    }) {
        issues.push(issue(
            "platform-encoder",
            "编码器 UART 或引脚缺少平台编号映射",
            "hw-drivers.motorEncoderResource",
        ));
    }
    if ["encoderBits", "outputEncoderBits"]
        .iter()
        .any(|key| p[key].as_u64().is_none_or(|v| !(1..=24).contains(&v)))
        || [&motor, &output].iter().any(|c| {
            c["valueScale"]
                .as_f64()
                .is_none_or(|v| v == 0.0 || !(v as f32).is_finite())
                || c["valueOffset"].as_f64().is_none()
        })
    {
        issues.push(issue(
            "platform-encoder",
            "编码器位宽, 比例或偏移无效",
            "hw-drivers",
        ));
    }
    let counts = |prefix: &str| {
        p[if prefix == "motorEncoder" {
            "encoderBits".to_owned()
        } else {
            format!("{prefix}Bits")
        }]
        .as_u64()
        .filter(|n| (1..=24).contains(n))
        .map(|n| 1u32 << n)
    };
    json!({"request_byte":byte(&motor["requestHex"]),"header_byte":byte(&motor["headerHex"]),"frame_bytes":9,
        "motor_offset":1,"output_offset":4,"status_offset":motor["statusOffset"],"status_mask":motor["statusMask"],
        "status_expected":motor["statusExpected"],"checksum_start":0,"motor_counts_per_rev":counts("motorEncoder"),
        "output_counts_per_rev":counts("outputEncoder"),"motor_scale_rad":motor["valueScale"],"output_scale_rad":output["valueScale"],
        "motor_offset_rad":motor["valueOffset"],"output_offset_rad":output["valueOffset"],"request_period_us":if rate>0.0 {(1e6/rate) as u32}else{0},
        "response_timeout_us":p["motorEncoderTimeoutUs"].as_u64().max(p["outputEncoderTimeoutUs"].as_u64()),
        "motor_fresh_timeout_us":p["motorEncoderTimeoutUs"],"output_fresh_timeout_us":p["outputEncoderTimeoutUs"],"startup_delay_us":motor["startupDelayUs"]})
}

fn single_encoder(project: &Value, command: &Value, issues: &mut Vec<Value>) -> Value {
    let p = &project["instances"]["hw-drivers"]["parameters"];
    let bytes = command["frameBytes"].as_u64().unwrap_or(0);
    let offset = if bytes == 10 { 1 } else { 0 };
    let bits = p["encoderBits"].as_u64().filter(|b| (1..=24).contains(b));
    let rate = p["motorEncoderRateHz"].as_f64().unwrap_or(0.0);
    let timeout = p["motorEncoderTimeoutUs"].as_u64().unwrap_or(0);
    let resource = array(&project["instances"]["hw-peripherals"]["parameters"]["resources"])
        .iter()
        .find(|r| r["id"] == p["motorEncoderResource"]);
    let byte = |key| u8::from_str_radix(text(&command[key]), 16).ok();
    if p["encoderCapability"] != "present"
        || p["motorEncoderInterface"] != "uart"
        || !matches!(bytes, 9 | 10)
        || command["dataOffset"] != 1 + offset
        || command["dataBits"] != 24
        || command["dataType"] != "unsigned"
        || command["byteOrder"] != "little"
        || command["checksum"] != "xor8"
        || command["checksumStart"] != offset
        || command["statusOffset"] != 7 + offset
        || bits.is_none()
        || byte("requestHex").is_none()
        || byte("headerHex").is_none()
        || !(1.0..=100_000.0).contains(&rate)
        || timeout == 0
        || timeout >= 0x80000000
        || command["valueScale"]
            .as_f64()
            .is_none_or(|v| !v.is_finite() || v == 0.0)
        || command["valueOffset"].as_f64().is_none()
        || resource.is_none_or(|r| {
            instance(project, text(&r["instance"])).is_none()
                || ["TX", "RX", "DE"]
                    .iter()
                    .any(|key| pin(project, text(&r["pins"][key])).is_none())
        })
    {
        issues.push(issue(
            "platform-encoder",
            "单轴编码器需要有效的 9/10 字节 XOR 帧, 位宽, 采样频率和 UART 引脚",
            "hw-drivers",
        ));
    }
    json!({"request_byte":byte("requestHex"), "header_byte":byte("headerHex"), "frame_bytes":bytes,
        "header_offset":offset,"motor_offset":1+offset,"output_offset":0,"status_offset":7+offset,
        "status_mask":command["statusMask"],"status_expected":command["statusExpected"],"checksum_start":offset,
        "motor_counts_per_rev":bits.map(|b| 1u32<<b),"output_counts_per_rev":0,
        "motor_scale_rad":command["valueScale"],"output_scale_rad":0,"motor_offset_rad":command["valueOffset"],"output_offset_rad":0,
        "request_period_us":if rate>0.0 {(1e6/rate) as u32} else {0},"response_timeout_us":timeout,
        "motor_fresh_timeout_us":timeout,"output_fresh_timeout_us":timeout,"startup_delay_us":command["startupDelayUs"]})
}

pub fn flash(project: &Value, platform: &Platform) -> Result<Value, String> {
    let memory = &project["memory"];
    if memory["placementMode"] == "layers" {
        return Err("此平台使用连续固件分区, 请选择固件分配模式".into());
    }
    let mcu = crate::configuration::mcu_definition(text(&project["target"]["mcu"]));
    if memory["layout"]["banks"] != mcu["memory"]["layout"]["banks"] {
        return Err("Flash 布局与平台包的芯片定义不一致, 请重新选择驱动板".into());
    }
    let mut used = Vec::<(u64, u64)>::new();
    let mut range = |placement: &Value| -> Result<Value, String> {
        let ids = array(&placement["sectorIds"]);
        if ids.is_empty() {
            return Ok(json!({"address":0,"maxBytes":0}));
        }
        let bank = array(&memory["layout"]["banks"])
            .iter()
            .find(|b| b["id"] == placement["bankId"])
            .ok_or("请选择 Flash 分区")?;
        let base = bank["baseAddress"].as_u64().ok_or("Flash 地址无效")?;
        let mut ranges = vec![];
        for id in ids {
            let sector = array(&bank["sectors"])
                .iter()
                .find(|s| s["id"] == *id && s["reserved"] == false)
                .ok_or("扇区无效或已保留")?;
            let offset = sector["offsetKiB"]
                .as_u64()
                .and_then(|v| v.checked_mul(1024))
                .ok_or("扇区偏移无效")?;
            let size = sector["sizeKiB"]
                .as_u64()
                .filter(|n| *n > 0)
                .and_then(|v| v.checked_mul(1024))
                .ok_or("扇区容量无效")?;
            let start = base.checked_add(offset).ok_or("Flash 地址溢出")?;
            let end = start
                .checked_add(size)
                .filter(|v| *v <= 0x1_0000_0000)
                .ok_or("Flash 超出 32 位地址范围")?;
            if used.iter().any(|&(a, b)| start < b && end > a) {
                return Err("Flash 分区重叠或重复".into());
            }
            used.push((start, end));
            ranges.push((start, end));
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|p| p[0].1 != p[1].0) {
            return Err("Flash 分区必须连续".into());
        }
        Ok(json!({"address":ranges[0].0,"maxBytes":ranges.last().unwrap().1-ranges[0].0}))
    };
    let firmware = range(&memory["firmware"][&platform.control_core])?;
    if firmware["address"].as_u64() != Some(u64::from(platform.debug.image_address))
        || firmware["maxBytes"] == 0
    {
        return Err("固件分区须从平台启动地址开始".into());
    }
    let mut backup = json!({});
    for (id, placement) in memory["placements"].as_object().into_iter().flatten() {
        if array(&placement["sectorIds"]).is_empty() {
            continue;
        }
        if !platform.supports("sdoStorage") {
            return Err(
                "此平台未提供 Flash 存储能力, 请清空持久化分区或安装支持该能力的适配包".into(),
            );
        }
        if !matches!(
            id.as_str(),
            "parameters" | "motion-calibration" | "fault-records"
        ) {
            return Err("不支持的存储分区".into());
        }
        backup[id] = range(placement)?;
        let key = match id.as_str() {
            "parameters" => "parametersKiB",
            "motion-calibration" => "motionCalibrationKiB",
            _ => "faultRecordsKiB",
        };
        if at(project, "app-sdo", key)
            .as_u64()
            .unwrap_or(0)
            .saturating_mul(1024)
            > backup[id]["maxBytes"].as_u64().unwrap_or(0)
        {
            return Err(format!("{id} 存储分区容量不足"));
        }
    }
    Ok(
        json!({(platform.control_core.clone()):firmware,"parameters":backup["parameters"],"backup":backup}),
    )
}

pub fn pin(project: &Value, name: &str) -> Option<(u8, u8)> {
    let mcu = crate::configuration::mcu_definition(text(&project["target"]["mcu"]));
    let codes = &mcu["pinCodes"][name];
    Some((
        u8::try_from(codes[0].as_u64()?).ok()?,
        u8::try_from(codes[1].as_u64()?).ok()?,
    ))
}
pub fn instance(project: &Value, name: &str) -> Option<u8> {
    u8::try_from(
        crate::configuration::mcu_definition(text(&project["target"]["mcu"]))["instanceCodes"]
            [name]
            .as_u64()?,
    )
    .ok()
}

pub fn fingerprint(platform: &Platform) -> Result<String, String> {
    let Some(root) = platform.root.as_deref() else {
        return Ok(crate::compiler::sha256(
            &serde_json::to_vec(platform).map_err(|e| e.to_string())?,
        ));
    };
    let mut hashes = std::collections::BTreeMap::new();
    for (path, relative) in crate::platforms::package_files(root)? {
        hashes.insert(
            relative.to_string_lossy().replace('\\', "/"),
            crate::compiler::sha256(&std::fs::read(path).map_err(|e| e.to_string())?),
        );
    }
    let current: Value = serde_json::from_slice(
        &std::fs::read(root.join("platform.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    if current != serde_json::to_value(platform).map_err(|e| e.to_string())? {
        let decoded: Platform = serde_json::from_value(current).map_err(|e| e.to_string())?;
        if serde_json::to_value(decoded).unwrap() != serde_json::to_value(platform).unwrap() {
            return Err("平台描述已改变, 请重启后重新生成".into());
        }
    }
    Ok(crate::compiler::sha256(
        &serde_json::to_vec(&hashes).unwrap(),
    ))
}

pub fn append_sources(
    root: &std::path::Path,
    project: &Value,
    platform: &Platform,
    files: &mut Vec<Value>,
    units: &mut Vec<Value>,
    includes: &mut std::collections::BTreeSet<String>,
) -> Result<(), String> {
    let build = platform.build.as_ref().ok_or("平台缺少构建配置")?;
    let prefix = if platform.root.is_some() {
        format!(
            "firmware/s2_hardware/board/platform/packages/{}",
            platform.id
        )
    } else {
        "firmware".into()
    };
    let package_files = if let Some(directory) = platform.root.as_deref() {
        crate::platforms::package_files(directory)?
    } else {
        std::iter::once(&build.linker)
            .chain(build.armclang.iter().map(|a| &a.linker))
            .map(|linker| {
                (
                    root.join("firmware").join(linker),
                    std::path::PathBuf::from(linker),
                )
            })
            .collect()
    };
    for (path, rel) in package_files {
        let rel = rel.to_string_lossy().replace('\\', "/");
        let source = build.sources.iter().find(|s| s.path == rel);
        let kind = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_linker =
            rel == build.linker || build.armclang.as_ref().is_some_and(|a| a.linker == rel);
        if source.is_none() && !matches!(kind.as_str(), "h" | "inc") && !is_linker {
            continue;
        }
        let relative = format!("{prefix}/{rel}");
        let output = root.join(&relative);
        let mut content = std::fs::read(&path).map_err(|e| e.to_string())?;
        if is_linker {
            let layout = flash(project, platform)?;
            let mut linker = String::from_utf8(content).map_err(|e| e.to_string())?;
            for (key, value) in [
                ("FLASH_ORIGIN", u64::from(platform.debug.image_address)),
                (
                    "FLASH_LENGTH",
                    layout[&platform.control_core]["maxBytes"].as_u64().unwrap(),
                ),
                ("HOST_MAILBOX", u64::from(platform.debug.mailbox)),
                ("SDO_MAILBOX", u64::from(platform.debug.sdo_mailbox)),
                ("IDENTITY", u64::from(platform.debug.identity_address)),
            ] {
                linker = linker.replace(&format!("@{key}@"), &format!("0x{value:X}"));
            }
            content = linker.into_bytes();
        }
        crate::generator::write(&output, content)?;
        let module = source.map_or("hw-platform", |s| s.module.as_str());
        files.push(json!({"moduleId":module,"title":platform.name,"layer":"hardware","core":platform.control_core,"kind":kind,"path":output,"primary":source.is_some()}));
        if source.is_some() {
            units.push(json!({"moduleId":module,"source":relative,"core":platform.control_core,"optimization":project["build"]["moduleOptimizations"].get(module).unwrap_or(&project["build"]["optimization"])}));
        }
    }
    for rel in &build.include_dirs {
        includes.insert(format!("{prefix}/{rel}"));
    }
    let params = &project["instances"]["hw-platform"]["parameters"];
    let cores = crate::generator::foc_board::effective_core_configs(project);
    let core = &cores[&platform.control_core];
    let mut header =
        "#ifndef PLATFORM_PROJECT_CONFIG_H\n#define PLATFORM_PROJECT_CONFIG_H\n".to_owned();
    for (name, value) in [
        ("CONTROL_CLOCK_HZ", &core["clockHz"]),
        ("SYSTEM_TICK_HZ", &core["systemTickHz"]),
        ("IRQ_PRIORITY_BITS", &core["irqPriorityBits"]),
        ("OSCILLATOR_HZ", &params["oscillatorHz"]),
        ("BUS_CLOCK_HZ", &params["busClockHz"]),
        ("TIMER_CLOCK_HZ", &params["timerClockHz"]),
    ] {
        let value =
            unsigned(value).ok_or_else(|| format!("平台参数 {name} 必须是 32 位非负整数"))?;
        header.push_str(&format!("#define PLATFORM_{name} {value}u\n"));
    }
    for (name, key) in [
        ("CONTROL_PRIORITY", "controlIrqPriority"),
        ("COMMUNICATION_PRIORITY", "communicationIrqPriority"),
    ] {
        let level = ["emergency", "realtime", "high", "normal", "background"]
            .iter()
            .position(|p| core[key] == *p)
            .ok_or("中断优先级无效")?;
        header.push_str(&format!("#define PLATFORM_{name} {level}u\n"));
    }
    header.push_str(&format!(
        "#define PLATFORM_CLOCK_SOURCE {}\n#endif\n",
        c_string_literal(text(&params["clockSource"]))
    ));
    let config_path = root.join("firmware/s2_hardware/board/config/platform_project_config.h");
    crate::generator::write(&config_path, header)?;
    files.push(json!({"moduleId":"hw-platform","title":"平台参数","layer":"hardware","core":platform.control_core,"kind":"h","path":config_path,"primary":true}));
    let contract_relative = "firmware/s2_hardware/board/config/platform_contract.c";
    crate::generator::write(
        &root.join(contract_relative),
        format!(
            "#include \"platform.h\"\n_Static_assert(PLATFORM_IMAGE_ADDRESS == 0x{:08X}u, \"platform image address mismatch\");\n",
            platform.debug.image_address
        ),
    )?;
    files.push(json!({"moduleId":"hw-platform","title":"平台接口检查","layer":"hardware","core":platform.control_core,"kind":"c","path":root.join(contract_relative),"primary":false}));
    units.push(json!({"moduleId":"hw-platform","source":contract_relative,"core":platform.control_core,"optimization":project["build"]["optimization"]}));
    let relative = "firmware/s2_hardware/board/peripherals/board_resources.c";
    crate::generator::write(&root.join(relative), resources(project)?)?;
    files.push(json!({"moduleId":"hw-peripherals","title":"外设绑定","layer":"hardware","core":platform.control_core,"kind":"c","path":root.join(relative),"primary":true}));
    units.push(json!({"moduleId":"hw-peripherals","source":relative,"core":platform.control_core,"optimization":project["build"]["optimization"]}));
    crate::generator::write_json(
        &root.join("build/reports/platform.json"),
        &json!({"id":platform.id,"fingerprint":fingerprint(platform)?}),
    )?;
    Ok(())
}
fn c_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(b as char),
            _ => {
                use std::fmt::Write;
                let _ = write!(out, "\\{:03o}", b);
            }
        }
    }
    out.push('"');
    out
}

fn resources(project: &Value) -> Result<String, String> {
    let quote = c_string_literal;
    let rows = array(&project["instances"]["hw-peripherals"]["parameters"]["resources"]);
    let mut result = "#include \"board_resources.h\"\n".to_owned();
    let mut entries = vec![];
    for (i, row) in rows.iter().enumerate() {
        let pins: Vec<_> = row["pins"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| format!("{{{}, {}}}", quote(k), quote(text(v))))
            .collect();
        let settings: Vec<_> = row["settings"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| {
                format!(
                    "{{{}, {}, {:.17}}}",
                    quote(k),
                    quote(v.as_str().unwrap_or("")),
                    v.as_f64().unwrap_or(if v == true { 1.0 } else { 0.0 })
                )
            })
            .collect();
        if !pins.is_empty() {
            result.push_str(&format!(
                "static const BoardPin pins_{i}[] = {{{}}};\n",
                pins.join(",")
            ));
        }
        if !settings.is_empty() {
            result.push_str(&format!(
                "static const BoardSetting settings_{i}[] = {{{}}};\n",
                settings.join(",")
            ));
        }
        entries.push(format!(
            "{{{}, {}, {}, {}, {}, {}, {}, {}, {}}}",
            quote(text(&row["id"])),
            quote(text(&row["kind"])),
            quote(text(&row["instance"])),
            quote(text(&row["preset"])),
            quote(text(&row["role"])),
            if pins.is_empty() {
                "NULL".into()
            } else {
                format!("pins_{i}")
            },
            pins.len(),
            if settings.is_empty() {
                "NULL".into()
            } else {
                format!("settings_{i}")
            },
            settings.len()
        ));
    }
    result.push_str(&format!("const BoardResource board_resources[] = {{{}}};\nconst size_t board_resource_count = {};\n", if entries.is_empty(){"{0}".into()}else{entries.join(",\n")},entries.len()));
    Ok(result)
}
