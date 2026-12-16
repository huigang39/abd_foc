use serde_json::Value;
use std::process::{Command, Output};

fn run(args: &[&str], lang: Option<&str>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_rtcode"));
    cmd.current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."))
        .args(args)
        .env_remove("RTCODE_LANG")
        .env("NO_COLOR", "1");
    if let Some(lang) = lang {
        cmd.env("RTCODE_LANG", lang);
    }
    cmd.output().unwrap()
}

fn text(args: &[&str], lang: Option<&str>) -> String {
    let result = run(args, lang);
    assert!(result.status.success(), "{result:?}");
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn catalog_uses_the_configuration_sidebar_order_names_and_groups() {
    let template: Value = serde_json::from_str(include_str!(
        "../../../../catalog/templates/joint-module.rtstudio.json"
    ))
    .unwrap();
    let workspace = template["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "configure")
        .unwrap();
    let mut expected = Vec::new();
    for group in workspace["groups"].as_array().unwrap() {
        let layer = match group["title"].as_str().unwrap() {
            "" => continue,
            "硬件" => "hw",
            "算法" => "algo",
            "应用" => "app",
            other => panic!("Unknown configuration group {other}"),
        };
        for item in group["items"].as_array().unwrap() {
            expected.push((&item["id"], layer, &item["title"]));
        }
    }
    assert_eq!(expected.len(), 13);
    for kind in ["summary", "modules"] {
        let doc: Value =
            serde_json::from_str(&text(&["catalog", kind, "--lang=zh", "--compact"], None))
                .unwrap();
        let rows = if kind == "summary" {
            &doc["modules"]
        } else {
            &doc
        };
        let actual = rows
            .as_array()
            .unwrap()
            .iter()
            .map(|v| (&v["id"], v["layer"].as_str().unwrap(), &v["title"]))
            .collect::<Vec<_>>();
        assert_eq!(actual, expected);
    }
}

#[test]
fn cli_defaults_to_english_and_explicit_language_overrides_environment() {
    for args in [
        &["--help"][..],
        &["catalog", "summary"],
        &["catalog", "modules"],
        &["help", "catalog"],
    ] {
        let plain = text(args, None);
        assert!(
            !plain
                .chars()
                .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)),
            "{plain}"
        );
    }
    let english = text(&["catalog", "modules"], None);
    assert!(
        english.contains("Actuator")
            && english.contains("Calibration")
            && english.contains("Driver board")
    );
    assert_eq!(
        text(&["--lang", "en", "catalog", "modules"], Some("zh-CN")),
        english
    );
    let chinese = text(&["catalog", "modules"], Some("zh_CN"));
    assert!(chinese.contains("电流环") && chinese.contains("驱动板"));
    assert_eq!(
        text(&["catalog", "modules", "--lang=zh"], Some("en")),
        chinese
    );
    let output = run(&["catalog", "modules", "--id", "missing"], None);
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("Unknown module")
    );
}

#[test]
fn configuration_group_does_not_change_the_compiled_layer() {
    for (id, directory) in [
        ("app-control", "algorithms/control_loop"),
        ("app-calibration", "algorithms/calibration"),
    ] {
        let row: Value =
            serde_json::from_str(&text(&["catalog", "modules", "--id", id, "--json"], None))
                .unwrap();
        assert_eq!(row["layer"], "algo");
        assert_eq!(row["directory"], directory);
        assert_eq!(actuator_firmware::configuration::module(id)["layer"], "app");
        assert!(!row["params"].as_array().unwrap().is_empty());
    }
    let board: Value = serde_json::from_str(&text(
        &["catalog", "modules", "--id", "board", "--compact"],
        None,
    ))
    .unwrap();
    assert_eq!(
        board["components"],
        serde_json::json!(["hw-platform", "hw-peripherals", "hw-drivers"])
    );
}

#[test]
fn catalog_from_selected_root_matches_the_editable_hardware_folders() {
    let root = tempfile::tempdir().unwrap();
    let catalog = root.path().join("catalog");
    for (kind, data) in [
        ("boards", r#"{"id":"example-board","name":"Board"}"#),
        (
            "actuators",
            r#"{"asset":{"id":"example-actuator","name":"Actuator"}}"#,
        ),
        ("mcus", r#"{"mcu":"ExampleChip","prefix":"ExampleChip"}"#),
    ] {
        let folder = catalog.join(kind);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("example.json"), data).unwrap();
    }
    let result = Command::new(env!("CARGO_BIN_EXE_rtcode"))
        .args(["catalog", "summary", "--compact", "--root"])
        .arg(root.path())
        .env_remove("ABD_FOC_CATALOG_DIR")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let doc: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(doc["boards"][0]["id"], "example-board");
    assert_eq!(doc["actuators"][0]["id"], "example-actuator");
    assert_eq!(doc["mcus"][0]["mcu"], "ExampleChip");
    for key in ["boards", "actuators", "mcus"] {
        assert_eq!(doc[key].as_array().unwrap().len(), 1);
    }
}
