use super::*;
use std::{fs, process::Command};

#[test]
fn live_extensions_reach_configuration_and_generated_sources() {
    const VAR: &str = "RTSTUDIO_EXTENSION_TEST_ROOT";
    if let Some(root) = std::env::var_os(VAR) {
        exercise(&PathBuf::from(root));
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "service::tests::extensions::live_extensions_reach_configuration_and_generated_sources",
            "--nocapture",
        ])
        .env(VAR, &root)
        .env("RTCODE_ROOT", &root)
        .env("RTCODE_CATALOG_DIR", root.join("master/m2_rtcode/catalog"))
        .env("RTCODE_CODEBASE", root.join("slave"))
        .env("RTCODE_PLATFORMS_DIR", root.join("platforms"))
        .env("APPDATA", &root)
        .env("LOCALAPPDATA", &root)
        .env("TMP", &root)
        .env("TEMP", &root)
        .env("TMPDIR", &root)
        .env("XDG_CONFIG_HOME", &root)
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap().flatten() {
        let p = entry.path();
        if p.is_dir() {
            copy_tree(&p, &dst.join(entry.file_name()));
        } else if p.is_file() {
            fs::copy(&p, dst.join(entry.file_name())).unwrap();
        }
    }
}
fn exercise(root: &Path) {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let catalog = root.join("master/m2_rtcode/catalog");
    let shared_catalog = root.join("master/shared/catalog");
    let library = root.join("slave");
    copy_tree(&repo.join("master/m2_rtcode/catalog"), &catalog);
    copy_tree(&repo.join("master/shared/catalog"), &shared_catalog);
    copy_tree(&repo.join("slave"), &library);
    let project = root.join("project.json");
    fs::copy(
        repo.join("projects/NEO_75H_KW/NEO_75H_KW.rtcode.json"),
        &project,
    )
    .unwrap();
    let mut state = ProjectService::initialize(root.to_owned(), Some(&project), true).unwrap();
    let t0 = state.build_project_state();
    assert!(
        !t0["extensionCards"]["algo-filter"]
            .as_array()
            .is_some_and(|a| a.iter().any(|v| v["title"] == "测试滤波器"))
    );
    let mut sensor = configuration::catalog()["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "kw")
        .unwrap()
        .clone();
    sensor["id"] = json!("demo");
    sensor["title"] = json!("测试传感器");
    sensor["wireId"] = json!(9);
    sensor["aliases"] = json!(["MC_TOR_SENSOR_DEMO"]);
    sensor["model"] = json!("MC_TOR_SENSOR_DEMO");
    sensor["parameters"]["torqueSensorModel"] = sensor["model"].clone();
    let doc = json!({"schema":1,"id":"fixture","title":"测试滤波器","page":"algo-filter","device":sensor,
        "fields":[{"key":"hz","label":"中心频率","type":"number","default":10,"min":1,"max":250}]});
    fs::create_dir_all(catalog.join("extensions")).unwrap();
    fs::write(catalog.join("extensions/fixture.json"), doc.to_string()).unwrap();
    let mut mcu: Value =
        serde_json::from_slice(&fs::read(catalog.join("mcus/stm32h745.json")).unwrap()).unwrap();
    mcu["prefix"] = json!("STM32H7TEST");
    mcu["mcu"] = json!("STM32H7TEST");
    fs::write(catalog.join("mcus/example.json"), mcu.to_string()).unwrap();
    let mut platform: Value = json!({
        "schema": 1,
        "id": "fixture",
        "name": "Fixture",
        "backend": "generic",
        "mcuPrefixes": ["HPM5E"],
        "controlCore": "rv32",
        "singleCore": true,
        "sourceFeature": "fixture-mcu",
        "capabilities": ["encoder"],
        "debug": {
            "device": "FIXTURE01",
            "interface": "jtag",
            "mailbox": 0xF020_0000u32,
            "sdoMailbox": 0xF020_0200u32,
            "identityAddress": 0xF020_1FC0u32,
            "imageAddress": 0x8000_0000u32
        },
        "compilerTarget": "riscv32-unknown-elf",
        "memoryPolicy": {},
        "build": {
            "sources": [{"path": "s2_hardware/board/platform/hpm5e/runtime.c", "module": "hw-platform"}],
            "includeDirs": ["s2_hardware/board/platform/hpm5e"],
            "linker": "s2_hardware/board/platform/hpm5e/rv32.ld",
            "flags": [],
            "sdkDirectory": "vendor/fixture",
            "sdkSources": ["startup.c"],
            "sdkIncludeDirs": []
        },
        "constraints": [
            {
                "path": "/instances/hw-peripherals/parameters/pwmHz",
                "minimum": 10000.0,
                "maximum": 100000.0,
                "message": "PWM 范围 10–100 kHz"
            }
        ]
    });
    let preflight = |state: &mut ProjectService, doc: &Value| {
        state.execute(
            "extensions.validate_platforms",
            &json!({"platforms": [{"after": doc}]}),
        )
    };
    assert!(preflight(&mut state, &platform).is_err());
    platform["mcuPrefixes"] = json!(["FIXTURE"]);
    fs::create_dir_all(root.join("vendor/fixture")).unwrap();
    fs::write(root.join("vendor/fixture/startup.c"), "/* test */").unwrap();
    let mut target: Value =
        serde_json::from_slice(&fs::read(catalog.join("mcus/hpm5e3y.json")).unwrap()).unwrap();
    target["prefix"] = json!("FIXTURE");
    target["mcu"] = json!("FIXTURE01");
    fs::write(catalog.join("mcus/fixture.json"), target.to_string()).unwrap();
    let valid = preflight(&mut state, &platform).unwrap();
    assert_eq!(valid["valid"], true, "{valid}");
    fs::write(
        shared_catalog.join("platforms/fixture.json"),
        platform.to_string(),
    )
    .unwrap();
    let manifest = library.join("library.json");
    let mut lib: Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    let files = lib["files"].as_array_mut().unwrap();
    let mut demo = files
        .iter()
        .find(|f| f["vendor"] == "kw" && f["path"].as_str().unwrap().ends_with("kw.c"))
        .unwrap()
        .clone();
    let file = demo["path"].as_str().unwrap();
    let code = fs::read_to_string(library.join(file))
        .unwrap()
        .replace("torque_sensor_driver_kw", "torque_sensor_driver_demo")
        .replace("TORQUE_SENSOR_KW", "(TorqueSensorModel)9");
    let new_file = file.replace("kw.c", "demo.c");
    fs::write(library.join(&new_file), code).unwrap();
    demo["path"] = json!(new_file);
    demo["vendor"] = json!("demo");
    files.push(demo);
    fs::write(manifest, lib.to_string()).unwrap();

    let loaded = state
        .apply_mutation(&json!({"op":"reload_schemas"}))
        .unwrap();
    assert_eq!(platforms::for_mcu("FIXTURE01").unwrap().id, "fixture");
    assert!(
        loaded["presets"]["mcus"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["value"] == "FIXTURE01")
    );
    assert!(
        loaded["components"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == "fixture" && x["ready"] == true)
    );
    assert!(
        loaded["driverDevices"]["torqueOptions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["value"] == "demo")
    );
    assert_eq!(
        configuration::mcu_definition("STM32H7TEST")["mcu"],
        "STM32H7TEST"
    );
    let field = &loaded["extensionCards"]["algo-filter"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["title"] == "测试滤波器")
        .unwrap()["fields"][0];
    assert_eq!(field["value"], 10);
    assert!(
        state
            .apply_mutation(&json!({"op":"set_pointer","pointer":field["pointer"],"value":300}))
            .is_err()
    );
    let result = state
        .apply_mutation(&json!({"op":"set_pointer","pointer":field["pointer"],"value":47}))
        .unwrap();
    assert_eq!(
        result["project"]["firmware"]["extensions"]["fixture"]["hz"],
        47
    );
    state
        .apply_mutation(&json!({"op":"apply_driver_device","role":"torque","deviceId":"demo"}))
        .unwrap();
    let view = state.profile_view();
    assert_eq!(
        view["instances"]["hw-drivers"]["parameters"]["torqueSensorModel"],
        "MC_TOR_SENSOR_DEMO"
    );
    assert_eq!(view["extensions"]["fixture"]["hz"], 47);
    let out = root.join("output");
    crate::generator::foc::write_project(&library, &out, &view).unwrap();
    let header =
        fs::read_to_string(out.join("firmware/s2_hardware/board/config/rt_extensions.h")).unwrap();
    assert!(header.contains("RT_EXT_FIXTURE_HZ (47)"));
    let table =
        fs::read_to_string(out.join("firmware/s2_hardware/board/drivers/driver_project_config.c"))
            .unwrap();
    assert!(
        table.contains("[9] = &torque_sensor_driver_demo"),
        "{table}"
    );
    assert!(out.join("firmware").join(new_file).is_file());
}
