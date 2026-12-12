pub mod firmware_policy {
    use serde_json::{Value, json};

    pub const FAULTS: &[(u32, &str, &str)] = &[
        (1073741824, "sensorless", "无感启动失败或观测器失锁"),
        (1, "adc", "电流采样异常"),
        (2, "phase_current", "相电流过流"),
        (536870912, "foc_interrupt_timeout", "FOC 中断超时"),
        (4, "bus_voltage", "母线欠压/过压"),
        (8, "bus_undervoltage", "母线欠压"),
        (268435456, "bus_overvoltage", "母线过压"),
        (4096, "encoder_timeout", "编码器通信超时"),
        (8192, "encoder_checksum", "编码器数据校验失败"),
        (2097152, "gw_overspeed", "弓望: 电机超速"),
        (4194304, "gw_airgap", "弓望: 电机端气隙异常"),
        (8388608, "gw_overtemperature", "弓望: 编码器过温"),
        (16777216, "overspeed", "超速保护"),
        (2147483648, "control_oscillation", "振荡保护"),
        (33554432, "torque_zero", "力矩标零失败"),
        (67108864, "torque_timeout", "力矩传感器通信超时"),
        (134217728, "torque_checksum", "力矩传感器数据校验失败"),
        (16, "command", "控制指令超时或无效"),
        (32, "numeric", "控制数值异常"),
        (64, "timing", "控制周期异常"),
        (128, "calibration", "校准检查未通过(设备未提供具体原因)"),
        (256, "gate_driver", "栅极驱动故障"),
        (512, "phase_current_offset", "电流采样零偏超限"),
        (1024, "phase_loss", "电机缺相"),
        (2048, "encoder_electrical_offset", "电角度零位未校准"),
        (16384, "calibration_travel", "校准转动行程异常"),
        (32768, "calibration_direction", "校准编码器方向不一致"),
        (65536, "calibration_angle", "校准电角度偏差超限"),
        (131072, "calibration_output", "校准输出轴运动不匹配"),
        (262144, "calibration_coherence", "校准测量结果过于分散"),
        (
            crate::temperature::MOTOR_FAULT,
            "motor_overtemperature",
            "电机过温",
        ),
        (
            crate::temperature::INVERTER_FAULT,
            "inverter_overtemperature",
            "驱动板过温",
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
            "motor_overtemperature" | "overspeed" => "机械",
            "inverter_overtemperature" => "硬件",
            "calibration"
            | "torque_zero"
            | "encoder_electrical_offset"
            | "calibration_travel"
            | "calibration_direction"
            | "calibration_angle"
            | "calibration_output"
            | "calibration_coherence" => "校准",
            "adc"
            | "phase_current"
            | "bus_voltage"
            | "bus_undervoltage"
            | "bus_overvoltage"
            | "phase_loss"
            | "phase_current_offset"
            | "encoder_timeout"
            | "encoder_checksum"
            | "gw_overspeed"
            | "gw_airgap"
            | "gw_overtemperature"
            | "legacy_torque_feedback"
            | "torque_timeout"
            | "torque_checksum"
            | "gate_driver"
            | "hardware"
            | "predriver" => "硬件",
            _ => "软件",
        }
    }

    pub fn fault_description(kind: &str) -> &'static str {
        match kind {
            "gate_driver" => "栅极驱动器上报故障, 或寄存器通信, 配置校验失败. 功率输出已关闭",
            "torque_timeout" => {
                "启动等待结束后, 力矩传感器未在驱动规定的时限内提供有效数据. 检查供电, 接线和通信; 恢复后手动清除"
            }
            "torque_checksum" => {
                "力矩传感器数据帧的 CRC, 异或校验或帧尾检查失败. 检查通信干扰与接线; 收到正常数据后手动清除"
            }
            "legacy_torque_feedback" => {
                "旧固件未细分的力矩反馈故障; 新固件分别上报通信超时和数据校验失败"
            }
            "torque_zero" => {
                "力矩标零期间执行器发生运动, 采样超时或数据不稳定. 原零点保持不变, 卸载并保持静止后重试"
            }
            "gw_overspeed" => {
                "弓望 0x3B 回复的状态字节 bit0: 电机超速. 检查转速限制与反馈; 异常消失后手动清除"
            }
            "gw_airgap" => {
                "弓望 0x3B 回复的状态字节 bit2: 电机端气隙过近或过远. 检查编码器安装间隙; 异常消失后手动清除"
            }
            "gw_overtemperature" => {
                "弓望 0x3B 回复的状态字节 bit4: 编码器温度超过 125 °C. 检查散热; 异常消失后手动清除"
            }
            "motor_overtemperature" => {
                "电机有效温度达到警告阈值时提示, 达到过温阈值时执行配置的故障动作. 降至恢复温度后才允许解除; 无效温度也会触发故障"
            }
            "inverter_overtemperature" => {
                "驱动板有效温度达到警告阈值时提示, 达到过温阈值时执行配置的故障动作. 降至恢复温度后才允许解除; 无效温度也会触发故障"
            }
            "adc" => {
                "电流 ADC 转换未完成, 发生溢出, 或采样值无效, 达到配置的量程边界. 检查采样通道, 采样时序和电流检测电路"
            }
            "phase_current" => {
                "任一相采样电流的绝对值超过有效电流上限. 上限取电机, 驱动器和电流采样可测范围中的最小值"
            }
            "bus_voltage" => {
                "母线采样电压低于驱动器电压下限或高于上限; 采样值无效或不大于 0 也会触发. 当前欠压, 过压共用此故障位"
            }
            "bus_undervoltage" => "母线电压低于欠压阈值",
            "bus_overvoltage" => "母线电压高于过压阈值",
            "phase_current_offset" => {
                "上电自动测量电流零点时, 任一相 ADC 平均值偏离半量程的幅度超过零偏容差. 检查零电流状态, 传感器偏置和采样电路"
            }
            "phase_loss" => {
                "输出使能且电机转动时, 某相电流能量持续明显低于其余两相, 达到配置的检测时间后报错. 检测需要完整电角周期和足够电流, 不能用于判断静止堵转"
            }
            "encoder_timeout" => {
                "控制或校准所需的编码器未在规定时间内返回有效反馈, 或反馈数据超过有效期. 检查编码器供电, 接线及通信"
            }
            "encoder_checksum" => {
                "控制或校准所需的编码器数据帧校验失败, 状态字段不符或角度数值无效. 检查通信干扰, 帧格式与编码器状态"
            }
            "encoder_electrical_offset" => {
                "使用编码器电角度反馈时, 尚未完成有效的电角度零位校准, 或校准偏置, 方向数据无效. 完成校准或恢复同设备的有效校准备份"
            }
            "command" => {
                "使能或校准期间控制指令超过配置的有效期, 或请求了无效的控制模式, 互相冲突的使能与校准操作. 检查指令更新周期及请求状态"
            }
            "numeric" => {
                "指令, 采样换算, 电流环, 速度环或调制运算出现无效数值(NaN, 无穷大), 或 PWM 占空比超出允许范围. 检查参数, 输入数据和计算结果"
            }
            "timing" => {
                "执行预算限制一次控制中断的处理耗时; 最大间隔限制相邻两次控制中断的间隔. 100% 为一个 PWM 触发的采样中断周期, 不乘电流环分频"
            }
            "foc_interrupt_timeout" => {
                "整次 FOC 中断耗时超过配置上限. 上限为采样中断周期乘以(100% − 裕量百分比), 含采样处理, 算法计算和 PWM 更新"
            }
            "overspeed" => {
                "输出轴或电机换算转速持续超过配置的超速阈值达到触发时间, 立即执行配置的保护动作(默认 ASC 主动短路制动), 检查控制极性, 反馈或指令后手动复位"
            }
            "control_oscillation" => {
                "使能运行期间, q 轴电流指令或采样电流在检测窗口内发生超过配置幅值与周数的高频往复振荡, 立即执行配置的保护动作(默认 ASC 主动短路制动), 适当降低控制环增益后手动复位"
            }
            "calibration_travel" => {
                "校准扫角时, 电机实际转动行程不足, 过大或无法计算. 检查轴是否受阻, 校准电流, 极对数及编码器反馈"
            }
            "calibration_direction" => {
                "不同扫角周期测得的电机编码器方向不一致. 检查编码器反馈和电机跟随情况"
            }
            "calibration_angle" => {
                "同向重复测量或正反向测量的电角度偏差超过允许范围. 检查编码器反馈, 机械回差和扫角跟随情况"
            }
            "calibration_output" => {
                "使用输出轴速度反馈时, 输出轴反馈无效, 转动行程与减速比不符或方向不一致. 检查传动连接, 减速比和输出轴编码器"
            }
            "calibration_coherence" => {
                "多轮电角度测量的集中程度不足, 不能得到可靠零位. 检查反馈噪声和运动重复性"
            }
            _ => "",
        }
    }

    pub fn fault_unavailable_reason(kind: &str) -> Option<&'static str> {
        match kind {
            "torque_sensor" | "legacy_torque_feedback" => Some("此故障已移除"),
            "hardware" | "predriver" => {
                Some("当前固件未接入对应的硬件保护输入, 此条目无法检测实际运行故障, 请移除")
            }
            _ => None,
        }
    }

    pub fn fault_mask(kind: &str) -> Option<u32> {
        if matches!(kind, "torque_sensor" | "legacy_torque_feedback") {
            return None;
        }
        FAULTS.iter().find(|(_, id, _)| *id == kind).map(|f| f.0)
    }

    pub fn fault_availability(project: &Value, kind: &str) -> Option<&'static str> {
        use crate::configuration::{catalog, items, string};
        if let Some(reason) = fault_unavailable_reason(kind) {
            return Some(reason);
        }
        let preset = items(&catalog()["faults"])
            .iter()
            .find(|f| f["id"] == kind)?;
        let dependency = preset.get("requiresDriver")?;
        let driver = &project["instances"]["hw-drivers"];
        let parameters = &driver["parameters"];
        if driver["enabled"] != true
            || driver["runtimeEnabled"] != true
            || parameters[string(&dependency["capability"])] != "present"
            || (dependency.get("vendorKey").is_some()
                && parameters[string(&dependency["vendorKey"])] != dependency["vendor"])
            || (dependency.get("models").is_some()
                && !items(&dependency["models"]).contains(&parameters[string(&dependency["modelKey"])]))
        {
            return Some("此故障需要已启用的对应器件驱动");
        }
        dependency.get("protocol")?;
        let matches_protocol = items(&parameters[string(&dependency["commandsKey"])])
            .iter()
            .filter(|command| command["purpose"] == "data")
            .any(|command| {
                dependency["protocol"].as_object().is_some_and(|fields| {
                    fields.iter().all(|(key, expected)| {
                        if key.ends_with("Hex") {
                            string(&command[key])
                                .split_whitespace()
                                .collect::<String>()
                                .eq_ignore_ascii_case(string(expected))
                        } else {
                            command[key] == *expected
                        }
                    })
                }) && command["statusMask"]
                    .as_u64()
                    .is_some_and(|mask| mask & dependency["statusBits"].as_u64().unwrap_or(0) == 0)
            });
        if !matches_protocol {
            return Some("当前驱动协议不提供此故障状态, 或状态校验掩码屏蔽了故障位. 请检查驱动配置");
        }
        None
    }

    pub fn manual_recovery_required(kind: &str) -> bool {
        matches!(
            kind,
            "adc"
                | "encoder_timeout"
                | "encoder_checksum"
                | "gw_overspeed"
                | "gw_airgap"
                | "gw_overtemperature"
                | "torque_timeout"
                | "torque_checksum"
                | "torque_zero"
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
                | "gate_driver"
                | "phase_loss"
                | "overspeed"
                | "control_oscillation"
        )
    }

    pub fn migrate_configuration(project: &mut Value) {
        use crate::configuration::{items, string};
        let catalog = &project["catalog"];
        let assembly = items(&catalog["assemblies"]).iter()
            .find(|a| a["id"] == catalog["activeAssemblyId"]);
        let driver_id = catalog["activeDriverId"].as_str().filter(|id| !id.is_empty())
            .or_else(|| assembly.and_then(|a| a["driverId"].as_str()));
        let driver = items(&catalog["drivers"]).iter().find(|d| d["id"].as_str() == driver_id);
        let actuator_id = catalog["activeActuatorId"].as_str().filter(|id| !id.is_empty())
            .or_else(|| assembly.and_then(|a| a["actuatorId"].as_str()));
        let actuator = items(&catalog["actuators"]).iter().find(|a| a["id"].as_str() == actuator_id);
        let default_overspeed_rad_s = actuator
            .and_then(|a| {
                let rpm = a["motor"]["maxSpeedRpm"].as_f64()?;
                let ratio = a["reducer"]["ratio"].as_f64().filter(|r| *r > 0.0)?;
                let out_rad_s = (rpm * std::f64::consts::TAU / 60.0) / ratio;
                (out_rad_s.is_finite() && out_rad_s > 0.0)
                    .then(|| ((out_rad_s * 1.15 * 2.0).round() / 2.0).max(1.0))
            })
            .unwrap_or(25.0);
        let default_osc_amplitude_a = actuator
            .and_then(|a| a["motor"]["maxCurrentA"].as_f64())
            .or_else(|| driver.and_then(|d| d["maxCurrentA"].as_f64()))
            .filter(|i| i.is_finite() && *i > 0.0)
            .map(|i| ((i * 0.15 * 10.0).round() / 10.0).max(1.5))
            .unwrap_or(3.0);
        let range = driver.and_then(|d| d["busVoltageRangeV"].as_str())
            .and_then(|range| range.split_once('-'))
            .and_then(|(min, max)| Some((min.trim().parse::<f64>().ok()?, max.trim().parse::<f64>().ok()?)));
        let minimum = driver.and_then(|d| d["busVoltageMinV"].as_f64()).or(range.map(|r| r.0));
        let maximum = driver.and_then(|d| d["busVoltageMaxV"].as_f64()).or(range.map(|r| r.1));
        let Some(faults) = project.pointer_mut("/design/faults").and_then(Value::as_array_mut) else { return; };
        faults.retain(|fault| !matches!(fault["detection"]["kind"].as_str(),
            Some("torque_sensor" | "legacy_torque_feedback")));
        let old = faults.iter().find(|f| f["detection"]["kind"] == "bus_voltage").cloned();
        if let Some(old) = old {
            for (kind, title, threshold, legacy_key) in [
                ("bus_undervoltage", "母线欠压", minimum, "minVoltageV"),
                ("bus_overvoltage", "母线过压", maximum, "maxVoltageV"),
            ] {
                if faults.iter().any(|f| f["detection"]["kind"] == kind) { continue; }
                let mut fault = old.clone();
                let prefix = format!("{}-{kind}", string(&old["id"]));
                let mut id = prefix.clone();
                let mut suffix = 2;
                while faults.iter().any(|f| f["id"] == id) {
                    id = format!("{prefix}-{suffix}");
                    suffix += 1;
                }
                fault["id"] = json!(id);
                fault["code"] = json!((0x4001u32..).find(|code| !faults.iter().any(|f| f["code"] == *code)).unwrap());
                fault["name"] = json!(title);
                fault["description"] = json!(fault_description(kind));
                fault["detection"] = json!({"kind":kind,"thresholdV":old["detection"][legacy_key].as_f64().or(threshold)});
                faults.push(fault);
            }
            faults.retain(|f| f["detection"]["kind"] != "bus_voltage");
        }
        for fault in faults {
            match string(&fault["detection"]["kind"]) {
                "bus_undervoltage" => {
                    if fault["detection"]["thresholdV"].is_null() {
                        fault["detection"]["thresholdV"] = json!(minimum);
                    }
                }
                "bus_overvoltage" => {
                    if fault["detection"]["thresholdV"].is_null() {
                        fault["detection"]["thresholdV"] = json!(maximum);
                    }
                }
                "overspeed" => {
                    if fault["detection"]["maxSpeedRadS"].is_null() {
                        fault["detection"]["maxSpeedRadS"] = json!(default_overspeed_rad_s);
                    }
                    if fault["detection"]["durationMs"].is_null() {
                        fault["detection"]["durationMs"] = json!(15.0);
                    }
                }
                "control_oscillation" => {
                    if fault["detection"]["amplitudeA"].is_null() {
                        fault["detection"]["amplitudeA"] = json!(default_osc_amplitude_a);
                    }
                    if fault["detection"]["minCycles"].is_null() {
                        fault["detection"]["minCycles"] = json!(4);
                    }
                    if fault["detection"]["windowMs"].is_null() {
                        fault["detection"]["windowMs"] = json!(250.0);
                    }
                }
                _ => {}
            }
        }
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
            {"key":"calibrationOutputMinRatio","label":"输出轴行程下限比","group":"calibration","type":"number","unit":"","default":0.25,"min":0.001,"max":1},
            {"key":"calibrationOutputMaxRatio","label":"输出轴行程上限比","group":"calibration","type":"number","unit":"","default":4,"min":1,"max":10},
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
        crate::fault_timing::initialize(project);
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
        let mut resource_paths: Vec<_> = ["hw-peripherals", "bsp-peripherals", "hw-board"]
            .iter()
            .map(|id| format!("/instances/{id}/parameters/resources"))
            .collect();
        for index in 0..project["catalog"]["drivers"].as_array().map_or(0, Vec::len) {
            for id in ["hw-peripherals", "bsp-peripherals", "hw-board"] {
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
                if resource["name"].as_str() == Some("逆变器温度") {
                    resource["name"] = json!("驱动板温度");
                }
                let motor = !matches!(resource["name"].as_str(), Some("驱动板温度" | "逆变器温度"));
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
            return Err("指令故障不能重复添加".into());
        }
        crate::fault_timing::milliseconds_to_us(&fault["detection"]["timeoutMs"], false)
    }

    pub fn resolve(project: &Value) -> Result<Value, String> {
        let definitions = fields();
        let defaults = defaults();
        let value = project.get("firmwarePolicy").unwrap_or(&defaults);
        let map = value.as_object().ok_or("固件策略格式无效")?;
        for key in map.keys() {
            if !definitions
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["key"] == *key)
            {
                return Err(format!("不支持的固件策略: {key}"));
            }
        }
        for field in definitions.as_array().unwrap() {
            let key = field["key"].as_str().unwrap();
            let number = value[key]
                .as_f64()
                .ok_or_else(|| format!("请填写{}", field["label"].as_str().unwrap()))?;
            if !number.is_finite()
                || number < field["min"].as_f64().unwrap()
                || number > field["max"].as_f64().unwrap()
                || (field["integer"] == true && number.fract() != 0.0)
            {
                return Err(format!(
                    "{}应为 {}~{}{}",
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
            return Err("校准启动时间不能短于电流斜坡".into());
        }
        if value["calibrationTravelMaxPi"].as_f64() <= value["calibrationTravelMinPi"].as_f64() {
            return Err("校准最大行程必须大于最小行程".into());
        }
        Ok(value.clone())
    }


}

pub mod execution {
    use crate::configuration::{catalog, items, string};
    use serde_json::{Value, json};

    pub const LAYERS: [(&str, &str); 3] =
        [("hw", "硬件层"), ("algo", "算法层"), ("app", "应用层")];

    pub fn layer_core(project: &Value, layer: &str) -> String {
        let mut cores = items(&catalog()["modules"])
            .iter()
            .filter(|module| module["layer"] == layer)
            .map(|module| string(&project["execution"]["assignments"][string(&module["id"])]));
        let first = cores.next().unwrap_or_default();
        if cores.all(|core| core == first) {
            first.to_owned()
        } else {
            "mixed".into()
        }
    }

    pub fn assign_layer(project: &mut Value, layer: &str, core: &str) -> bool {
        if !LAYERS.iter().any(|(id, _)| *id == layer)
            || !items(&crate::configuration::mcu_definition(string(&project["target"]["mcu"]))["cores"])
                .iter()
                .any(|entry| entry["id"] == core)
        {
            return false;
        }
        for module in items(&catalog()["modules"])
            .iter()
            .filter(|module| module["layer"] == layer)
        {
            project["execution"]["assignments"][string(&module["id"])] = json!(core);
        }
        true
    }


}

pub mod fault_timing {
    use serde_json::{Value, json};

    pub const MAX_US: u32 = 0x7fff_ffff;

    pub fn milliseconds_to_us(value: &Value, allow_zero: bool) -> Result<u32, String> {
        let us = value.as_f64().unwrap_or(f64::NAN) * 1000.0;
        if !us.is_finite()
            || us < if allow_zero { 0.0 } else { 1.0 }
            || us > MAX_US as f64
            || (us - us.round()).abs() > 0.000001
        {
            return Err("时间精度为 1 μs, 最大 2147.483647 s; 超时时间必须大于零".into());
        }
        Ok(us.round() as u32)
    }

    pub fn resolve(project: &Value, kind: &str, key: &str, default_us: u32) -> Result<u32, String> {
        let mut faults = project["design"]["faults"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f["detection"]["kind"] == kind);
        let Some(fault) = faults.next() else {
            return Ok(default_us);
        };
        if faults.next().is_some() {
            return Err("同一故障不能重复添加".into());
        }
        match fault["detection"].get(key) {
            Some(value) => milliseconds_to_us(value, key == "failureDurationMs"),
            None => Ok(default_us),
        }
    }

    pub fn initialize(project: &mut Value) {
        let driver = &project["instances"]["hw-drivers"]["parameters"];
        let motor = driver["motorEncoderTimeoutUs"].as_f64().unwrap_or(1000.0) / 1000.0;
        let output = driver["outputEncoderTimeoutUs"].as_f64().unwrap_or(1000.0) / 1000.0;
        for fault in project
            .pointer_mut("/design/faults")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            let defaults: &[(&str, f64)] = match fault["detection"]["kind"].as_str().unwrap_or("") {
                "encoder_timeout" => &[("motorTimeoutMs", motor), ("outputTimeoutMs", output)],
                "torque_timeout" => &[(
                    "timeoutMs",
                    crate::torque_sensor::FRESHNESS_US as f64 / 1000.0,
                )],
                "encoder_checksum" | "torque_checksum" => &[("failureDurationMs", 0.0)],
                _ => &[],
            };
            if let Some(detection) = fault["detection"].as_object_mut() {
                for &(key, value) in defaults {
                    detection.entry(key).or_insert(json!(value));
                }
            }
        }
    }


}

pub mod communication {
    use crate::configuration::{items, mcu_definition, string};
    use serde_json::Value;

    pub fn supports_shared_memory(project: &Value) -> bool {
        items(&mcu_definition(string(&project["target"]["mcu"]))["cores"]).len() >= 2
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
            return Err("共享内存通信仅适用于多核 MCU".into());
        }
        if enabled(project, "ethercat") {
            return Err("共享内存复用外部通信核固件, 不能同时启用内部 EtherCAT 协议栈".into());
        }
        let spec = crate::deployment::inspect(project);
        if !spec.has_external_core() {
            return Err("共享内存通信需将对应通信副核设为\"外部保留\"".into());
        }
        if project["build"]["bootloader"]["enabled"] == true {
            return Err("存在外部保留核时不能同时启用 ABD 生成的整片双核 Bootloader".into());
        }
        let primary = spec
            .primary_core()
            .map(|c| c.id.as_str())
            .unwrap_or("cm7");
        if string(&project["execution"]["assignments"]["app-communication"]) != primary {
            return Err(format!("共享内存通信接口须在主托管核 ({primary}) 运行"));
        }
        if spec.is_core_external(string(&project["execution"]["bootCore"]))
            || project["execution"]["assignments"]
                .as_object()
                .into_iter()
                .flatten()
                .any(|(_, core)| spec.is_core_external(string(core)))
        {
            return Err("启用外部保留核时, ABD 生成的硬件, 算法与应用模块须全部在托管核运行".into());
        }
        if items(&project["instances"]["app-communication"]["parameters"]["buses"]).len() != 1 {
            return Err("共享内存通信须独占主通信通道".into());
        }
        Ok(())
    }
}
