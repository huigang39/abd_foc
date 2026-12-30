use super::*;

#[test]
fn custom_board_maps_resources_without_a_platform_or_model_switch() {
    let board = json!({
        "id":"kit",
        "driver":{"mcu":"sim", "board":"Demo", "shuntResistanceOhm":0.01,"currentAmplifierGain":2.},
        "actuatorBindings":{
            "defaultGateDriver":"low",
            "gateDrivers":{
                "low":{"parameters":{"gateDriverModel":"external"},"resources":[]},
                "old":{"parameters":{},"resources":[{"id":"retired"}]}
            },
            "torqueSensors":{
                "custom":{"parameters":{"torqueCapability":"present","torqueSensorModel":"new_chip",
                    "torqueSensorGain":-1.0,"torqueSensorResource":"i2c4"},
                    "resources":[{"id":"i2c4","kind":"i2c","instance":"I2C4"}]}
            }
        }
    });
    let mut config = json!({
        "target":{"mcu":"sim"},
        "catalog":{"drivers":[{"id":"kit"}],"assemblies":[{}]},
        "instances":{"hw-peripherals":{"parameters":{"resources":[{"id":"retired"},{"id":"adc","preset":"phase-current"}]}}}
    });
    let asset = json!({"id":"demo","sensors":{"torque":"CUSTOM"},"reducer":{"maxOutputTorqueNm":2.},
        "boardConfig":{"torqueSensorGain":1.125}});
    for _ in 0..2 {
        apply(
            &mut config,
            0,
            0,
            asset.clone(),
            std::slice::from_ref(&board),
        )
        .unwrap();
    }
    let instances = &config["instances"];
    assert_eq!(
        instances["hw-drivers"]["parameters"]["torqueSensorGain"],
        1.125
    );
    assert_eq!(
        instances["hw-drivers"]["parameters"]["torqueSensorModel"],
        "new_chip"
    );
    let resources = &instances["hw-peripherals"]["parameters"]["resources"];
    assert_eq!(resources.as_array().unwrap().len(), 2);
    assert_eq!(resources[0]["settings"]["currentGain"], 0.02);
    assert_eq!(resources[1]["instance"], "I2C4");
    assert_eq!(instances["algo-control"]["parameters"]["torqueLimitNm"], 2.);
    assert!(
        config["catalog"]["actuators"][0]
            .get("boardConfig")
            .is_none()
    );
    let before = config.clone();
    let bad = json!({"id":"bad","sensors":{"torque":"unknown"},"boardConfig":{}});
    assert!(apply(&mut config, 0, 0, bad, &[board]).is_err());
    assert_eq!(before, config);
}

#[test]
fn existing_presets_keep_their_gate_sensor_and_conversion_settings() {
    let board: Value =
        serde_json::from_str(include_str!("../../../../catalog/boards/neo.json")).unwrap();
    let mut config = json!({
        "target":{"mcu":"STM32H745IIK6","board":"NEO"},
        "catalog":{"drivers":[{"id":"other"}]},
        "instances":{"hw-peripherals":{"parameters":board["driver"]["hardware"]["hw-peripherals"]}}
    });
    for (raw, gain, model, baud, gate) in [
        (
            include_str!("../../../../catalog/actuators/neo_55h_ld.json"),
            0.9559,
            "MC_TOR_SENSOR_LD",
            256000,
            "DRV8353S",
        ),
        (
            include_str!("../../../../catalog/actuators/neo_65h_ld.json"),
            1.22,
            "MC_TOR_SENSOR_LD",
            256000,
            "DRV8353S",
        ),
        (
            include_str!("../../../../catalog/actuators/neo_75h_ld.json"),
            -1.1939,
            "MC_TOR_SENSOR_LD",
            256000,
            "discrete",
        ),
        (
            include_str!("../../../../catalog/actuators/neo_75h_smh.json"),
            -1.,
            "MC_TOR_SENSOR_SMH",
            2500000,
            "discrete",
        ),
        (
            include_str!("../../../../catalog/actuators/neo_55h_kw.json"),
            -1.,
            "MC_TOR_SENSOR_KW",
            256000,
            "DRV8353S",
        ),
        (
            include_str!("../../../../catalog/actuators/neo_125e.json"),
            0.,
            "none",
            0,
            "discrete",
        ),
    ] {
        let mut preset: Value = serde_json::from_str(raw).unwrap();
        let asset = &mut preset["asset"];
        apply(
            &mut config,
            0,
            0,
            asset.take(),
            std::slice::from_ref(&board),
        )
        .unwrap();
        let hw = &config["instances"]["hw-drivers"]["parameters"];
        let resources = config["instances"]["hw-peripherals"]["parameters"]["resources"]
            .as_array()
            .unwrap();
        assert_eq!(hw["gateDriverModel"], gate);
        assert_eq!(hw["torqueSensorModel"], model);
        assert_eq!(
            resources
                .iter()
                .filter(|r| r["instance"] == "USART3")
                .count(),
            usize::from(baud > 0)
        );
        assert_eq!(
            resources.iter().any(|r| r["id"] == "drv8353-spi"),
            gate == "DRV8353S"
        );
        if baud > 0 {
            assert_eq!(hw["torqueSensorGain"], gain);
            assert_eq!(hw["torqueSensorBitrate"], baud);
            let port = resources
                .iter()
                .find(|r| r["id"] == hw["torqueSensorResource"])
                .unwrap();
            assert_eq!(port["settings"]["bitrate"], baud);
        } else {
            assert!(hw["torqueSensorBitrate"].is_null());
        }
        assert_eq!(
            config["instances"]["algo-calibration"]["parameters"]["frictionVelocityRadS"],
            5.0
        );
    }

    let mut neo_45e: Value =
        serde_json::from_str(include_str!("../../../../catalog/actuators/neo_45e.json")).unwrap();
    apply(
        &mut config,
        0,
        0,
        neo_45e["asset"].take(),
        std::slice::from_ref(&board),
    )
    .unwrap();
    let hw = &config["instances"]["hw-drivers"]["parameters"];
    assert_eq!(hw["gateDriverSourceHighMa"], "100");
    assert_eq!(hw["gateDriverSinkHighMa"], "300");
    assert_eq!(hw["gateDriverSourceLowMa"], "100");
    assert_eq!(hw["gateDriverSinkLowMa"], "300");
    let motor_ntc = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "common-temperature")
        .unwrap();
    assert_eq!(motor_ntc["settings"]["dividerOhm"], 30000.0);

    let mut neo_80e: Value =
        serde_json::from_str(include_str!("../../../../catalog/actuators/neo_80e.json")).unwrap();
    apply(
        &mut config,
        0,
        0,
        neo_80e["asset"].take(),
        std::slice::from_ref(&board),
    )
    .unwrap();
    let drv = &config["catalog"]["drivers"][0];
    assert!((drv["busVoltageScale"].as_f64().unwrap() - 19.11466666666667).abs() < 1e-6);
    assert!((drv["terminalVoltageScale"].as_f64().unwrap() - 23.285139393939392).abs() < 1e-6);

    let mut neo_75h: Value = serde_json::from_str(include_str!(
        "../../../../catalog/actuators/neo_75h_ld.json"
    ))
    .unwrap();
    apply(
        &mut config,
        0,
        0,
        neo_75h["asset"].take(),
        std::slice::from_ref(&board),
    )
    .unwrap();
    let drv = &config["catalog"]["drivers"][0];
    assert!((drv["busVoltageScale"].as_f64().unwrap() - 19.0).abs() < 1e-5);
    assert!((drv["terminalVoltageScale"].as_f64().unwrap() - 21.0).abs() < 1e-5);
    let motor_ntc = config["instances"]["hw-peripherals"]["parameters"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == "common-temperature")
        .unwrap();
    assert_eq!(motor_ntc["settings"]["dividerOhm"], 10000.0);
}

#[test]
fn actuator_defaults_clamp_friction_velocity_to_output_limit() {
    let board = json!({
        "id":"kit",
        "driver":{"mcu":"sim", "board":"Demo", "shuntResistanceOhm":0.01,"currentAmplifierGain":2.},
        "actuatorBindings":{
            "defaultGateDriver":"low",
            "gateDrivers":{"low":{"parameters":{"gateDriverModel":"external"},"resources":[]}},
            "torqueSensors":{"none":{"parameters":{"torqueCapability":"absent"},"resources":[]}}
        }
    });
    let mut config = json!({
        "target":{"mcu":"sim"},
        "catalog":{"drivers":[{"id":"kit"}],"assemblies":[{}]},
        "instances":{"hw-peripherals":{"parameters":{"resources":[]}}}
    });
    let slow = json!({
        "id":"slow",
        "sensors":{"torque":"none"},
        "motor":{"ratedCurrentA":4.0,"maxVelocityRpm":3000.0},
        "reducer":{"ratio":100.0},
        "boardConfig":{}
    });
    apply(&mut config, 0, 0, slow, std::slice::from_ref(&board)).unwrap();
    assert_eq!(
        config["instances"]["algo-calibration"]["parameters"]["frictionVelocityRadS"],
        3.14
    );
}

#[test]
fn yita_presets_configure_shunt_gain_and_calibration_bounds() {
    let board: Value =
        serde_json::from_str(include_str!("../../../../catalog/boards/yita.json")).unwrap();
    for (raw, expected_shunt, expected_gain, expected_fric_v) in [
        (
            include_str!("../../../../catalog/actuators/yita_88p.json"),
            0.002,
            0.02,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_100p_c.json"),
            0.002,
            0.02,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_84p_c.json"),
            0.003,
            0.03,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_65p_c.json"),
            0.003,
            0.03,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_58p.json"),
            0.003,
            0.03,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_68p.json"),
            0.003,
            0.03,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_93k_e.json"),
            0.002,
            0.02,
            3.96,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_93k_hdb.json"),
            0.002,
            0.02,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_65p_c_2.json"),
            0.003,
            0.03,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_122p_c.json"),
            0.0015,
            0.015,
            5.0,
        ),
        (
            include_str!("../../../../catalog/actuators/yita_50p_c.json"),
            0.005,
            0.05,
            5.0,
        ),
    ] {
        let mut config = json!({
            "target":{"mcu":"HPM5E3Y","board":"YTD-DRV-HPMMAIN62H-V101"},
            "catalog":{"drivers":[{"id":"ytd-hpm5e3y"}]},
            "instances":{"hw-peripherals":{"parameters":board["driver"]["hardware"]["hw-peripherals"]}}
        });
        let mut preset: Value = serde_json::from_str(raw).unwrap();
        let id = preset["asset"]["id"].as_str().unwrap().to_owned();
        apply(
            &mut config,
            0,
            0,
            preset["asset"].take(),
            std::slice::from_ref(&board),
        )
        .unwrap();
        let drv = &config["catalog"]["drivers"][0];
        assert_eq!(
            drv["shuntResistanceOhm"].as_f64(),
            Some(expected_shunt),
            "{id}"
        );
        assert_eq!(drv["currentAmplifierGain"].as_f64(), Some(10.0), "{id}");
        let hw_drv = &config["instances"]["hw-drivers"]["parameters"];
        assert_eq!(hw_drv["gateDriverModel"], "discrete", "{id}");
        assert_eq!(hw_drv["gateDriverEnablePin"], "PF06", "{id}");
        assert_eq!(hw_drv["gateDriverEnableLevel"], "low", "{id}");
        assert_eq!(hw_drv["torqueCapability"], "absent", "{id}");
        for phase in config["instances"]["hw-peripherals"]["parameters"]["resources"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["preset"] == "phase-current")
        {
            let gain = phase["settings"]["currentGain"].as_f64().unwrap();
            assert!((gain - expected_gain).abs() < 1e-9, "{id}: {gain}");
        }
        assert_eq!(
            config["instances"]["algo-calibration"]["parameters"]["frictionVelocityRadS"].as_f64(),
            Some(expected_fric_v),
            "{id}"
        );
    }
}
