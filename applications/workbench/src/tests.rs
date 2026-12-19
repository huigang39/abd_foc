mod workflows;

use crate::project_profiles;
use nsh_base::dock::{DockAreaLayout, PanelKeys};
use rtstudio_ui::workbench::panels::{Activity, Playback, playback, resolve};
use rtstudio_ui::{state, workbench};
use serde_json::json;

#[test]
fn project_rtstudio_json_inherits_template_and_resolves_four_companion_files() {
    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&wb_file), None, None);

    assert_eq!(loaded.doc["schema"], workbench::SCHEMA_RTSTUDIO_V1);
    assert!(
        loaded
            .project_path
            .as_ref()
            .is_some_and(|p| p.ends_with("YITA_100P.rtcode.json"))
    );
    assert!(
        loaded
            .rtlink_profile_path
            .as_ref()
            .is_some_and(|p| p.ends_with("YITA_100P.rtlink.json"))
    );
    assert!(
        loaded
            .rtscope_profile_path
            .as_ref()
            .is_some_and(|p| p.ends_with("YITA_100P.rtscope.json"))
    );

    let workspaces = loaded.doc["workspaces"].as_array().unwrap();
    assert_eq!(workspaces.len(), 3);
    assert_eq!(workspaces[0]["kind"], "sidebar_pages");
    assert_eq!(workspaces[1]["kind"], "dock_area");
    assert_eq!(workspaces[2]["id"], "assistant");
    assert_eq!(workspaces[2]["kind"], "single_page");
    assert_eq!(workspaces[2]["block"]["kind"], "assistant_panel");

    let (active_ws, pages, docks) =
        state::initial_workspace_states(&loaded.doc, Some("operate"), None, None);
    assert_eq!(active_ws, "operate");
    assert_eq!(pages.get("configure").map(String::as_str), Some("overview"));
    let op_dock = docks.get("operate").expect("operate dock layout");
    let serialized = serde_json::to_value(op_dock.to_state(&PanelKeys)).unwrap();
    let restored =
        DockAreaLayout::from_state(&serde_json::from_value(serialized).unwrap(), &mut PanelKeys);
    assert!(state::layout_has_panel(&restored, "op::scope"));
    assert!(state::layout_has_panel(&restored, "op::control"));
}

#[test]
fn every_declarative_rpc_in_workbench_template_uses_supported_backend_methods() {
    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&wb_file), None, None);

    const RTCODE_METHODS: &[&str] = &[
        "ping",
        "server.info",
        "project.state",
        "project.mutate",
        "project.open",
        "project.new",
        "project.save",
        "project.generate",
        "project.build",
        "project.profile",
        "project.scope_profile",
    ];
    const RTLINK_METHODS: &[&str] = &[
        "ping",
        "daemon.info",
        "state.get",
        "state.fast",
        "conn.set",
        "conn.toggle",
        "conn.toggle_enable",
        "conn.disable",
        "conn.refresh_probes",
        "conn.refresh_adapters",
        "conn.refresh_canfd",
        "conn.scan_slaves",
        "conn.scan_canfd_nodes",
        "conn.clear_fault",
        "conn.reboot",
        "conn.reset",
        "conn.flash",
        "control.write",
        "sdo.write",
        "sdo.refresh",
        "sdo.save_flash",
        "sdo.restore_defaults",
        "workflow.start",
        "workflow.confirm",
        "workflow.discard",
        "logs.clear",
        "profile.load",
        "profile.apply",
        "pdo.inject",
    ];
    const RTSCOPE_METHODS: &[&str] = &[
        "ping",
        "daemon.info",
        "scope.frame",
        "scope.action",
        "scope.load_profile",
        "scope.apply_profile",
        "scope.ingest",
        "scope.ingest_batch",
        "scope.poll_samples",
        "scope.open_tab",
        "scope.open_model",
    ];

    fn walk_rpc_specs(v: &serde_json::Value, count: &mut usize) {
        match v {
            serde_json::Value::Object(map) => {
                if map.get("action").and_then(|x| x.as_str()) == Some("rpc") {
                    let service = map
                        .get("service")
                        .and_then(|x| x.as_str())
                        .unwrap_or("rtcode");
                    let method = map.get("method").and_then(|x| x.as_str()).unwrap_or("");
                    match service {
                        "rtcode" => assert!(
                            RTCODE_METHODS.contains(&method),
                            "Unsupported rtcode RPC method in template: {method}"
                        ),
                        "rtlink" => assert!(
                            RTLINK_METHODS.contains(&method),
                            "Unsupported rtlink RPC method in template: {method}"
                        ),
                        "rtscope" => assert!(
                            method.is_empty() || RTSCOPE_METHODS.contains(&method),
                            "Unsupported rtscope RPC method in template: {method}"
                        ),
                        other => panic!("Unknown RPC service in template: {other}"),
                    }
                    *count += 1;
                }
                for child in map.values() {
                    walk_rpc_specs(child, count);
                }
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    walk_rpc_specs(item, count);
                }
            }
            _ => {}
        }
    }

    let mut rpc_count = 0usize;
    walk_rpc_specs(&loaded.doc, &mut rpc_count);
    assert!(
        rpc_count >= 35,
        "expected at least 35 declarative RPC bindings, got {rpc_count}"
    );
}

#[test]
fn all_yita_selections_resolve_the_same_project() {
    crate::install();
    let dir = crate::project_profiles::yita_dir();
    for item in [
        "",
        "YITA_100P.rtcode.json",
        "YITA_100P.rtstudio.json",
        "YITA_100P.rtlink.json",
        "YITA_100P.rtscope.json",
    ] {
        let wb = workbench::resolve_selection(&dir.join(item)).unwrap();
        assert_eq!(wb.doc["name"], "YITA_100P");
        assert_eq!(wb.project_path, Some(dir.join("YITA_100P.rtcode.json")));
    }
}

#[test]
fn only_block_kind_controls_playback_and_activity() {
    crate::install();
    let player = json!({"id":"custom-player","blocks":[{"kind":"midi_panel"}]});
    let pendulum = json!({"id":"custom-pendulum","blocks":[{"kind":"gravity_panel"}]});
    let motion = json!({"id":"custom-motion","blocks":[{"kind":"motion_command_panel"}]});
    let scope = json!({"id":"custom-graph","blocks":[{"kind":"oscilloscope"}]});
    let other = json!({"id":"op::midi","blocks":[{"kind":"table"}]});
    assert_eq!(playback(&scope), Some(Playback::Scope));
    assert!(matches!(playback(&player), Some(Playback::Application(_))));
    assert_eq!(playback(&other), None);
    let mut state = json!({"connected":true,"enabled":false,"midi":{"playing":true,"paused":false},
            "gravity":{"phase":"identifying"},"workflows":[{"phase":"running"}]});
    let live = Activity::from_link(&state);
    assert!(
        live.is_live(&scope)
            && live.is_live(&player)
            && live.is_live(&pendulum)
            && live.is_live(&motion)
    );
    assert!(!live.is_live(&other));
    state["midi"]["paused"] = json!(true);
    state["gravity"]["phase"] = json!("idle");
    state["workflows"][0]["phase"] = json!("committed");
    let stopped = Activity::from_link(&state);
    assert!(stopped.is_live(&scope));
    assert!(!stopped.is_live(&player) && !stopped.is_live(&pendulum) && !stopped.is_live(&motion));
    state["connected"] = json!(false);
    state["enabled"] = json!(true);
    let offline = Activity::from_link(&state);
    assert!(!offline.is_live(&motion) && !offline.is_live(&scope));
}

#[test]
fn declared_panel_wins_over_generated_result() {
    crate::install();
    let spec = json!({"id":"op::friction_result","title":"custom","blocks":[]});
    let list = vec![spec.clone()];
    assert_eq!(
        resolve(&list, "op::friction_result").unwrap().as_ref(),
        &spec
    );
    let result = resolve(&[], "op::friction_result").unwrap();
    assert_eq!(result["blocks"][0]["kind"], "friction_result");
    assert!(resolve(&[], "removed-panel").is_none());
}

#[test]
fn rejects_device_profile_as_project() {
    crate::install();
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("invalid.rtcode.json");
    std::fs::write(&file, r#"{"name":"invalid","schema":"rtlink-profile/v3"}"#).unwrap();
    assert!(workbench::resolve_selection(&file).is_err());
}

#[test]
fn pdo_group_icons_are_registered_in_the_workbench() {
    crate::install();
    for label in ["全部", "输出轴", "电机轴", "电流电压", "温度", "状态"] {
        assert!(rtstudio_ui::theme::tab_icon(label).is_some(), "{label}");
    }
}

#[test]
fn main_scope_and_control_docks_can_close() {
    crate::install();
    let loaded = workbench::load_workbench(None, None, None);
    let ws = loaded.doc["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "operate")
        .unwrap();
    let panels = ws["panels"].as_array().unwrap();
    let power = &resolve(panels, "op::control").unwrap()["blocks"][0]["buttons"][0];
    assert_eq!(power["activeWhenPath"], "$link/disableAvailable");
    assert_eq!(power["activeLabel"], "失能");
    assert_eq!(power["onActiveClick"]["method"], "conn.disable");
    assert_eq!(resolve(panels, "op::backup").unwrap()["blocks"][0]["kind"], "backup_panel");
    assert!(resolve(panels, "op::assistant").is_none());
    for preset in ws["presets"].as_array().unwrap() {
        let tabs = preset["layout"]["bottom"]["root"]["panels"].as_array().unwrap();
        assert!(tabs.iter().any(|id| id == "op::backup"));
        assert!(!tabs.iter().any(|id| id == "op::assistant"));
    }
    for id in ["op::scope", "op::control", "op::backup"] {
        assert_eq!(resolve(panels, id).unwrap()["closable"], true);
    }
}

#[test]
fn transient_observation_and_characteristic_docks_are_stripped_from_persistence() {
    crate::install();
    let loaded = workbench::load_workbench(None, None, None);
    let ws = loaded.doc["workspaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["id"] == "operate")
        .unwrap();
    let panels = ws["panels"].as_array().unwrap();
    let layout = workbench::build_dock_layout_from_json(&json!({
        "left": { "size": 320, "root": { "kind": "tabs", "panels": ["op::control"] } },
        "center": {
            "kind": "tabs",
            "panels": [
                "op::scope",
                "op::scope:2",
                "op::scope:electrical_zero",
                "op::scope:encoder_joint",
                "op::friction_result",
                "op::ripple_result",
                "op::zero_result"
            ]
        },
        "bottom": { "size": 180, "root": { "kind": "tabs", "panels": ["op::logs"] } }
    }));
    for cleaned in [
        state::strip_transient_panels(&layout, Some(panels.as_slice())),
        state::strip_transient_panels(&layout, None),
    ] {
        assert!(state::layout_has_panel(&cleaned, "op::scope"));
        assert!(state::layout_has_panel(&cleaned, "op::scope:2"));
        assert!(state::layout_has_panel(&cleaned, "op::control"));
        assert!(state::layout_has_panel(&cleaned, "op::logs"));
        for transient in [
            "op::scope:electrical_zero",
            "op::scope:encoder_joint",
            "op::friction_result",
            "op::ripple_result",
            "op::zero_result",
        ] {
            assert!(!state::layout_has_panel(&cleaned, transient), "{transient}");
        }
    }
}
