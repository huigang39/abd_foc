//! YTD-DRV-HPMMAIN62H-V101, HPM5E3YIGN1. Electrical facts live in the shared preset.
use super::{array, issue, text};
use serde_json::{Value, json};
pub const ADAPTER: &str = "hpm5e3y-ytd";
pub fn is_target(p: &Value) -> bool {
    text(&p["target"]["mcu"]).starts_with("HPM5E3Y")
}
pub fn memory_policy(_p: &Value) -> Value {
    json!({"version":"hpm5e3y-default-cache-v2","mode":"platform-default","rv32":{"instructionCache":true,"dataCache":true},"regions":[{"address":0xF0200000u32,"size":32768,"cacheable":false,"bufferable":false,"shareable":true},{"address":0x01200000u32,"size":262144,"cacheable":true,"writePolicy":"write-through","shareable":false}],"adcTransport":"dual-adc-preemption-dma-ahb-sram","privateState":"axi-sram","debugMailbox":"ahb-sram","hardwareVerified":false})
}
pub fn inspect(p: &Value) -> Value {
    let preset = &rtcore::configuration::catalog()["boardPresets"][0]["driver"];
    let param = |id: &str| &p["instances"][id]["parameters"];
    let hw = &preset["hardware"];
    let board = param("bsp-peripherals");
    let sensors = param("bsp-drivers");
    let driver = crate::model::active_equipment(p, "drivers");
    let mut issues = Vec::new();
    for (path, reason) in super::foc_policy::unsupported(p) {
        issues.push(issue("board-binding", &reason, &path));
    }
    let mut require = |ok: bool, path: &str, message: &str| {
        if !ok {
            issues.push(issue("board-binding", message, path));
        }
    };
    require(
        p["target"]["board"] == preset["board"],
        "target.board",
        "请选择 YTD-DRV-HPMMAIN62H-V101 板型。",
    );
    require(
        p["operation"]["transport"] == "jlink" && !super::foc_policy::ethercat_enabled(p),
        "operation.transport",
        "HPM 板当前运行通道为 J-Link/JTAG；内置 EtherCAT ESC、CAN-FD 和 USB 协议尚未接入。",
    );
    for key in ["clockSource", "oscillatorHz", "busClockHz", "timerClockHz"] {
        require(
            param("bsp-platform")[key] == hw["bsp-platform"][key],
            &format!("bsp-platform.{key}"),
            "本板使用 24 MHz 晶振、180 MHz 总线和 PWM 时钟。",
        );
    }
    let core = &param("bsp-platform")["coreConfigs"]["rv32"];
    for key in [
        "clockHz",
        "systemTickHz",
        "floatAbi",
        "irqPriorityBits",
        "controlIrqPriority",
        "communicationIrqPriority",
    ] {
        require(
            core[key] == hw["bsp-platform"]["coreConfigs"]["rv32"][key],
            &format!("bsp-platform.coreConfigs.rv32.{key}"),
            "HPM 板使用 360 MHz、硬浮点及预设 PLIC 优先级；1.2 V 外供电不允许按 480 MHz 运行。",
        );
    }
    require(
        p["execution"]["bootCore"] == "rv32"
            && p["execution"]["assignments"]
                .as_object()
                .is_some_and(|a| a.values().all(|v| v == "rv32")),
        "execution",
        "本板所有模块必须分配至 RV32 单核。",
    );
    for key in [
        "gateDriverCapability",
        "gateDriverModel",
        "gateDriverEnablePin",
        "gateDriverEnableLevel",
    ] {
        require(
            sensors[key] == hw["bsp-drivers"][key],
            &format!("bsp-drivers.{key}"),
            "门极使能必须为 PF06 高有效，FD6288Q 不使用 SPI 寄存器配置。",
        );
    }
    // Sensor protocol cannot be inferred from an RS-485 transceiver schematic.
    require(
        sensors["encoderCapability"] != "present"
            && sensors["motorEncoderCapability"] != "present"
            && sensors["outputEncoderCapability"] != "present"
            && sensors["torqueCapability"] != "present",
        "bsp-drivers",
        "J5/J9 的传感器型号与协议尚未确认；当前 HPM 适配仅支持强制角度调试，不能生成编码器闭环固件。",
    );
    require(
        p["instances"]["app-calibration"]["enabled"] == false
            && p["instances"]["app-calibration"]["runtimeEnabled"] == false,
        "app-calibration",
        "HPM 传感器协议未确认，暂不提供电角度校准与校准备份。",
    );
    require(
        param("alg-feedback")["angleSource"] == "forced",
        "alg-feedback.angleSource",
        "未确认编码器协议前，请选择强制角度调试。",
    );
    for key in ["adcClockHz", "adcBits", "adcReferenceV"] {
        require(
            board[key] == hw["bsp-peripherals"][key],
            &format!("bsp-peripherals.{key}"),
            "本板 ADC 使用 45 MHz、16 位及 3.3 V 外部参考。",
        );
    }
    for key in [
        "busVoltageScale",
        "shuntResistanceOhm",
        "currentAmplifierGain",
        "phaseCurrentScale",
    ] {
        require(
            driver[key] == preset[key],
            &format!("driver.{key}"),
            "采样比例必须匹配原理图：240k/10k 分压、2mΩ 分流器及 INA241A1 的 10 倍增益。",
        );
    }
    let hz = board["pwmHz"].as_u64().unwrap_or(0);
    let dead = board["deadtimeNs"].as_u64().unwrap_or(0);
    require(
        (10000..=40000).contains(&hz) && 180_000_000u64.is_multiple_of(hz.max(1)),
        "bsp-peripherals.pwmHz",
        "PWM 频率须在 10–40 kHz 且整除 180 MHz。",
    );
    require(
        (100..=2000).contains(&dead) && (dead * 360).is_multiple_of(1000),
        "bsp-peripherals.deadtimeNs",
        "死区须为 100–2000 ns，且能精确换算成 PWM 半时钟周期。",
    );
    let resources = array(&board["resources"]);
    let fixed = array(&hw["bsp-peripherals"]["resources"]);
    let mut cycles = [20.0; 6];
    let mut models = [0u32; 2];
    for (i, expected) in fixed.iter().take(7).enumerate() {
        let rows: Vec<_> = resources
            .iter()
            .filter(|r| r["id"] == expected["id"])
            .collect();
        require(
            rows.len() == 1,
            "bsp-peripherals.resources",
            "请保留板型预设的三相电流、母线、温度及 PWM 通道。",
        );
        let Some(r) = rows.first() else { continue };
        require(
            ["kind", "preset", "instance", "pins"]
                .iter()
                .all(|k| r[*k] == expected[*k]),
            "bsp-peripherals.resources",
            "外设接线与 YTD 板原理图不一致。",
        );
        if i < 6 {
            cycles[i] = r["settings"]["sampleCycles"].as_f64().unwrap_or(0.0);
            require(
                [20.0, 40.0, 80.0].contains(&cycles[i])
                    && r["settings"]["adcBits"] == 16
                    && r["settings"]["trigger"] == "PWM0",
                "bsp-peripherals.resources",
                "ADC 需配置 16 位、PWM0 触发和 20/40/80 周期采样。",
            );
            if i < 3 {
                require(
                    r["settings"]["currentGain"] == json!(0.02),
                    "bsp-peripherals.resources",
                    "相电流模拟链路为 0.02 V/A。",
                );
            }
            if i >= 4 {
                require(
                    r["settings"]["dividerOhm"] == expected["settings"]["dividerOhm"],
                    "bsp-peripherals.resources",
                    "板载 NTC 下拉为 3.3kΩ，电机 NTC 下拉为 10kΩ。",
                );
                let model = if i == 4 {
                    text(&r["settings"]["ntcModel"])
                } else {
                    text(&crate::model::active_equipment(p, "actuators")["motor"]["ntcModel"])
                };
                models[i - 4] = match model {
                    "PT5_25E2" => 1,
                    "NCP15XV103J03RC" => 2,
                    "CA_NTC24C018" => 3,
                    _ => 0,
                };
                if i == 4 {
                    require(
                        models[0] == 2,
                        "bsp-peripherals.resources",
                        "板载 NTC 型号必须为 NCP15XV103J03RC。",
                    );
                }
            }
        } else {
            require(
                r["settings"]["alignment"] == "center" && r["settings"]["polarity"] == "high",
                "bsp-peripherals.resources",
                "本板 PWM 需中心对齐、高有效互补输出。",
            );
        }
    }
    for r in resources {
        require(
            fixed.iter().any(|f| f["id"] == r["id"]),
            "bsp-peripherals.resources",
            "当前 HPM 固件尚未实现该新增外设，不能忽略后编译。",
        );
    }
    let lo = param("alg-modulation")["dutyMin"].as_f64().unwrap_or(0.0);
    let hi = param("alg-modulation")["dutyMax"].as_f64().unwrap_or(1.0);
    let period = 1e9 / (hz.max(1) as f64);
    require(
        lo > 0.0
            && hi < 1.0
            && period * lo > 2.0 * dead as f64
            && period * (1.0 - hi) * 0.5
                > dead as f64
                    + 200.0
                    + (cycles[0] + 21.0 + cycles[2]).max(cycles[1]) * 1e9 / 45e6
                    + 1e9 / 180e6,
        "alg-modulation",
        "占空比必须留出死区、200 ns 稳定时间和三相 ADC 采样窗口（含 W 相顺序采样）。",
    );
    for (kind, index) in [
        ("inverter_overtemperature", 0),
        ("motor_overtemperature", 1),
    ] {
        if !array(&p["design"]["faults"])
            .iter()
            .any(|f| f["detection"]["kind"] == kind)
        {
            continue;
        }
        let range = match models[index] {
            1 => Some((-50.0, 300.0)),
            2 => Some((-40.0, 125.0)),
            3 => Some((-30.0, 230.0)),
            _ => None,
        };
        if let Some((min, max)) = range {
            match rtcore::temperature::limits(p, kind) {
                Ok(limits) => require(
                    ["recovery_c", "warning_c", "trip_c"]
                        .iter()
                        .all(|key| limits[*key].as_f64().is_some_and(|v| v >= min && v <= max)),
                    "design.faults",
                    &format!("过温阈值须在所选 NTC 的 {min}～{max} °C 量程内。"),
                ),
                Err(reason) => require(false, "design.faults", &reason),
            }
        } else {
            require(
                false,
                "bsp-peripherals.resources",
                "启用过温保护前必须选择对应的 NTC 型号。",
            );
        }
    }
    let flash = match flash(p) {
        Ok(f) => f,
        Err(e) => {
            issues.push(issue("board-binding", &e, "memory"));
            Value::Null
        }
    };
    json!({"id":ADAPTER,"ready":issues.is_empty(),"issues":issues,"hardwareVerified":false,"parameters":{"pwm_hz":hz,"deadtime_ns":dead,"adc_clock_hz":45000000,"adc_bits":16,"phase_sample_cycles":[cycles[0],cycles[1],cycles[2]],"bus_sample_cycles":cycles[3],"adc_reference_v":3.3,"bus_voltage_scale":25.0,"duty_min":lo,"duty_max":hi,"temperature_models":models,"temperature_sample_cycles":[cycles[4],cycles[5]],"temperature_divider_ohm":[3300.0,10000.0]},"encoder":{},"torque":{"enabled":false},"flash":flash,"memoryPolicy":memory_policy(p)})
}
pub fn flash(p: &Value) -> Result<Value, String> {
    let memory = &p["memory"];
    if memory["placementMode"] == "layers" {
        return Err("HPM 固件使用单核连续 Flash 分区，请选择固件分配模式。".into());
    }
    let definition = rtcore::configuration::mcu_definition("HPM5E3YIGN1");
    let def = &definition["memory"];
    if memory["layout"] != def["layout"] {
        return Err("HPM5E3Y 片内 Flash 为 0x80000000 起的 1 MiB、4 KiB 擦除扇区。".into());
    }
    let fw = &memory["firmware"]["rv32"];
    let ids = array(&fw["sectorIds"]);
    let bank = &def["layout"]["banks"][0];
    let sectors = array(&bank["sectors"]);
    let minimum = definition["flashRules"]["firmware"]["rv32"]["minSectors"]
        .as_u64()
        .ok_or("缺少 RV32 Flash 启动区定义。")? as usize;
    if fw["bankId"] != bank["id"]
        || ids.len() < minimum
        || ids.len() > sectors.len()
        || ids
            .iter()
            .enumerate()
            .any(|(i, id)| *id != sectors[i]["id"])
    {
        return Err("RV32 固件须从 s0 起连续分配至少 16 KiB。".into());
    }
    if memory["placements"]
        .as_object()
        .is_some_and(|m| m.values().any(|v| !array(&v["sectorIds"]).is_empty()))
    {
        return Err("HPM 参数 Flash 写入尚未适配；请保持备份分区未分配。".into());
    }
    let bytes: u64 = sectors[..ids.len()]
        .iter()
        .map(|sector| sector["sizeKiB"].as_u64().unwrap_or(0) * 1024)
        .sum();
    Ok(json!({"rv32":{"address":bank["baseAddress"],"maxBytes":bytes},"backup":{}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_flash_sectors_set_the_image_limit_and_keep_the_boot_header() {
        let mut p = fixture();
        for count in [4, 32, 128, 224, 256] {
            p["memory"]["firmware"]["rv32"]["sectorIds"] =
                json!((0..count).map(|i| format!("s{i}")).collect::<Vec<_>>());
            let layout = flash(&p).unwrap();
            assert_eq!(layout["rv32"]["address"], 0x8000_0000u32);
            assert_eq!(layout["rv32"]["maxBytes"], count * 4096);
        }
        for ids in [
            json!(["s0", "s1", "s2"]),
            json!(["s1", "s2", "s3", "s4"]),
            json!(["s0", "s1", "s3", "s4"]),
            json!(["s0", "s1", "s2", "s2"]),
            json!((0..257).map(|i| format!("s{i}")).collect::<Vec<_>>()),
        ] {
            p["memory"]["firmware"]["rv32"]["sectorIds"] = ids;
            assert!(flash(&p).is_err());
        }
    }

    fn fixture() -> Value {
        let mut c = rtcore::configuration::Configuration::example();
        c.add_board_preset("ytd-hpm5e3y").unwrap();
        c.set_parameter("alg-feedback", "angleSource", json!("forced"));
        for id in ["alg-observer", "app-calibration"] {
            c.0["instances"][id]["enabled"] = json!(false);
            c.0["instances"][id]["runtimeEnabled"] = json!(false);
        }
        c.set_parameter("app-control", "controlLoops", json!([]));
        c.set_parameter("app-control", "activeMode", json!("unselected"));
        c.set_parameter("app-state", "stateMachine", json!("local"));
        c.set_parameter("app-state", "cia402Modes", json!([]));
        c.set_parameter("app-state", "cia402DefaultMode", json!("none"));
        c.set_parameter("alg-observer", "children", json!([]));
        c.set_parameter("alg-modulation", "dutyMin", json!(0.05));
        c.set_parameter("alg-modulation", "dutyMax", json!(0.90));
        c.0["instances"]["app-communication"]["enabled"] = json!(false);
        c.0["instances"]["app-communication"]["runtimeEnabled"] = json!(false);
        let id = c.0["catalog"]["activeDriverId"].clone();
        let d = c.0["catalog"]["drivers"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|d| d["id"] == id)
            .unwrap();
        // Test fixture only; these ratings are not part of the board preset.
        d["busVoltageV"] = json!(24);
        d["maxCurrentA"] = json!(20);
        d["busVoltageRangeV"] = json!("12-48");
        c.0
    }
    #[test]
    fn schematic_preset_and_generator_agree() {
        let p = crate::build_view(&fixture());
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../codebase");
        let r = super::super::foc::inspect(&root, &p);
        assert_eq!(r["supported"], true, "{}", r["issues"]);
        let dir = std::env::temp_dir().join(format!("abd-hpm-test-{}", uuid::Uuid::new_v4()));
        super::super::foc::write_project(&root, &dir, &p).unwrap();
        assert!(dir.join("firmware/hardware/board/hpm5e3y.c").is_file());
        assert!(!dir.join("firmware/hardware/board/board.c").exists());
        assert!(!dir.join("firmware/hardware/platform/stm32h745").exists());
        let policy = std::fs::read_to_string(dir.join("firmware/include/board_policy.h")).unwrap();
        assert!(policy.contains("#define BOARD_ICACHE 1"));
        assert!(policy.contains("#define BOARD_DCACHE 1"));
        assert_eq!(r["adapter"]["memoryPolicy"]["rv32"]["dataCache"], true);
        std::fs::remove_dir_all(dir).unwrap();
        for (path, val) in [
            (
                "/instances/bsp-platform/parameters/coreConfigs/rv32/clockHz",
                json!(480000000),
            ),
            (
                "/instances/bsp-drivers/parameters/gateDriverEnableLevel",
                json!("low"),
            ),
            ("/operation/transport", json!("ethercat")),
        ] {
            let mut bad = p.clone();
            *bad.pointer_mut(path).unwrap() = val;
            assert_eq!(inspect(&bad)["ready"], false, "{path}");
        }
    }
    #[test]
    fn temperature_limits_and_unimplemented_interfaces_are_rejected() {
        let mut timing = crate::build_view(&fixture());
        timing["instances"]["bsp-peripherals"]["parameters"]["pwmHz"] = json!(40000);
        assert_eq!(inspect(&timing)["ready"], false);
        timing["instances"]["alg-modulation"]["parameters"]["dutyMin"] = json!(0.1);
        timing["instances"]["alg-modulation"]["parameters"]["dutyMax"] = json!(0.8);
        assert_eq!(inspect(&timing)["ready"], true);
        let mut p = crate::build_view(&fixture());
        p["design"]["faults"].as_array_mut().unwrap().push(json!({"id":"temperature","detection":{"kind":"inverter_overtemperature","warningC":80,"tripC":100,"recoveryC":70}}));
        assert_eq!(inspect(&p)["ready"], true);
        p["design"]["faults"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()["detection"]["tripC"] = json!(126);
        assert_eq!(inspect(&p)["ready"], false);
        let mut p = crate::build_view(&fixture());
        p["instances"]["bsp-peripherals"]["parameters"]["resources"]
            .as_array_mut()
            .unwrap()
            .push(rtcore::configuration::catalog()["boardPresets"][0]["connectors"][0].clone());
        assert_eq!(inspect(&p)["ready"], false);
        let mut p = crate::build_view(&fixture());
        p["instances"]["bsp-drivers"]["parameters"]["encoderCapability"] = json!("present");
        assert_eq!(inspect(&p)["ready"], false);
    }

    #[test]
    #[ignore = "requires HPM SDK and RISC-V GCC"]
    fn real_hpm_firmware_build() {
        let p = fixture();
        let dir = std::env::var_os("ABD_HPM_BUILD_OUT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("abd-hpm-real-build"));
        let project = rtcore::Project::from_configuration(
            rtcore::configuration::Configuration::parse(p).unwrap(),
        );
        let errors: Vec<_> = rtcore::validate(&project)
            .into_iter()
            .filter(|i| i.severity == rtcore::Severity::Error)
            .collect();
        assert!(errors.is_empty(), "{errors:?}");
        for (lto, sector_count) in [(false, 32), (true, 128)] {
            let mut p = project.clone();
            p.configuration.as_mut().unwrap().0["build"]["lto"] = json!(lto);
            p.configuration.as_mut().unwrap().0["memory"]["firmware"]["rv32"]["sectorIds"] = json!(
                (0..sector_count)
                    .map(|i| format!("s{i}"))
                    .collect::<Vec<_>>()
            );
            let out = dir.join(if lto { "lto" } else { "no-lto" });
            let result = crate::build(&p, &out).unwrap();
            assert_eq!(result["status"], "built");
            assert_eq!(
                result["manifest"]["flashLayout"]["rv32"]["maxBytes"],
                sector_count * 4096
            );
            let map = array(&result["artifacts"])
                .iter()
                .find(|artifact| artifact["kind"] == "map")
                .unwrap();
            let map = std::fs::read_to_string(text(&map["path"])).unwrap();
            let flash = map
                .lines()
                .map(|line| line.split_whitespace().collect::<Vec<_>>())
                .find(|words| words.first() == Some(&"FLASH"))
                .unwrap();
            assert_eq!(
                u64::from_str_radix(flash[1].trim_start_matches("0x"), 16).unwrap(),
                0x8000_0000
            );
            assert_eq!(
                u64::from_str_radix(flash[2].trim_start_matches("0x"), 16).unwrap(),
                sector_count * 4096
            );
            println!("{}", out.display());
        }
    }
}
