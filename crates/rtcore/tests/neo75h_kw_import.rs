use rtcore::configuration::Configuration;

#[test]
fn neo75h_kw_project_imports() {
    let raw = include_str!("fixtures/neo75h-kw.json");
    let value: serde_json::Value = serde_json::from_str(raw).expect("fixture is valid JSON");
    let config = Configuration::parse(value).expect("NEO_75H_KW parses");
    assert_eq!(config.0["target"]["mcu"], "STM32H745IIK6");
    for id in [
        "alg-current",
        "alg-observer",
        "alg-compensator",
        "alg-lifecycle",
        "app-control",
        "app-communication",
        "app-fault",
        "app-scheduler",
        "bsp-peripherals",
        "bsp-platform",
        "bsp-drivers",
        "bsp-safety",
    ] {
        assert!(
            !config.parameters(id).is_null(),
            "migrated module {id} has parameters"
        );
    }
    let driver = config.selected("driver");
    assert_eq!(driver["name"], "NEO_75H_KW");
    let resources = config.parameters("bsp-peripherals")["resources"].clone();
    assert!(!resources.as_array().expect("resources").is_empty());
}
