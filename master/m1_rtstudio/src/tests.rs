use crate::project_profiles;
use crate::ui::workbench::panels::{Activity, Playback, playback, resolve};
use crate::ui::{state, workbench};
use nsh_base::dock::{DockAreaLayout, PanelKeys};
use serde_json::json;

#[test]
fn project_rtstudio_json_inherits_template_and_resolves_four_companion_files() {
    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P_C.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&wb_file), None, None);

    assert_eq!(loaded.doc["schema"], workbench::SCHEMA_RTSTUDIO_V1);
    assert!(
        loaded
            .project_path
            .as_ref()
            .is_some_and(|p| p.ends_with("YITA_100P_C.rtcode.json"))
    );
    assert!(
        loaded
            .rtlink_profile_path
            .as_ref()
            .is_some_and(|p| p.ends_with("YITA_100P_C.rtlink.json"))
    );
    assert!(
        loaded
            .rtscope_profile_path
            .as_ref()
            .is_some_and(|p| p.ends_with("YITA_100P_C.rtscope.json"))
    );

    let workspaces = loaded.doc["workspaces"].as_array().unwrap();
    assert_eq!(workspaces.len(), 5);
    assert_eq!(workspaces[0]["kind"], "sidebar_pages");
    assert_eq!(workspaces[1]["kind"], "dock_area");
    assert_eq!(workspaces[2]["id"], "test");
    assert_eq!(workspaces[2]["title"], "测试");
    assert_eq!(workspaces[2]["kind"], "single_page");
    assert_eq!(workspaces[2]["block"]["kind"], "hardware_test_panel");
    assert_eq!(workspaces[3]["id"], "database");
    assert_eq!(workspaces[3]["title"], "数据库");
    assert_eq!(workspaces[3]["kind"], "single_page");
    assert_eq!(workspaces[3]["block"]["kind"], "database_panel");
    assert_eq!(workspaces[4]["id"], "assistant");
    assert_eq!(workspaces[4]["kind"], "single_page");
    assert_eq!(workspaces[4]["block"]["kind"], "assistant_panel");

    let (active_ws, pages, docks) = state::initial_workspace_states_with_persistence(
        &loaded.doc,
        Some("operate"),
        None,
        None,
        false,
        false,
    );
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
fn every_declarative_invoke_in_workbench_template_uses_supported_backend_methods() {
    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P_C.rtstudio.json");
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
        "device.query",
        "device.identify",
        "device.configure",
        "device.toggle",
        "device.connect",
        "device.disconnect",
        "device.enable",
        "device.disable",
        "device.discover",
        "device.clear_fault",
        "device.reboot",
        "device.erase_backup",
        "device.load_description",
        "device.optimize_host",
        "device.action",
        "adapter.exchange",
        "update.transfer",
        "pdo.read",
        "pdo.write",
        "pdo.zero",
        "pdo.enable_neutral",
        "pdo.jog",
        "pdo.tune",
        "pdo.inject",
        "sdo.read",
        "sdo.write",
        "sdo.save",
        "sdo.restore",
        "sdo.history",
        "workflow.start",
        "workflow.confirm",
        "workflow.discard",
        "logs.clear",
    ];
    const RTSCOPE_METHODS: &[&str] = &[
        "ping",
        "daemon.info",
        "scope.configure",
        "scope.read",
        "scope.ingest",
    ];

    fn walk_invoke_specs(v: &serde_json::Value, count: &mut usize) {
        match v {
            serde_json::Value::Object(map) => {
                if map.get("action").and_then(|x| x.as_str()) == Some("invoke") {
                    let service = map
                        .get("service")
                        .and_then(|x| x.as_str())
                        .unwrap_or("rtcode");
                    let method = map.get("method").and_then(|x| x.as_str()).unwrap_or("");
                    match service {
                        "rtcode" => assert!(
                            RTCODE_METHODS.contains(&method),
                            "Unsupported rtcode action method in template: {method}"
                        ),
                        "rtlink" => assert!(
                            RTLINK_METHODS.contains(&method),
                            "Unsupported rtlink action method in template: {method}"
                        ),
                        "rtscope" => assert!(
                            method.is_empty() || RTSCOPE_METHODS.contains(&method),
                            "Unsupported rtscope action method in template: {method}"
                        ),
                        other => panic!("Unknown service in template: {other}"),
                    }
                    *count += 1;
                }
                for child in map.values() {
                    walk_invoke_specs(child, count);
                }
            }
            serde_json::Value::Array(arr) => {
                for item in arr {
                    walk_invoke_specs(item, count);
                }
            }
            _ => {}
        }
    }

    let mut invoke_count = 0usize;
    walk_invoke_specs(&loaded.doc, &mut invoke_count);
    assert!(
        invoke_count >= 35,
        "expected at least 35 declarative invoke bindings, got {invoke_count}"
    );
}

#[test]
fn all_yita_selections_resolve_the_same_project() {
    crate::install();
    let dir = crate::project_profiles::yita_dir();
    for item in [
        "",
        "YITA_100P_C.rtcode.json",
        "YITA_100P_C.rtstudio.json",
        "YITA_100P_C.rtlink.json",
        "YITA_100P_C.rtscope.json",
    ] {
        let wb = workbench::resolve_selection(&dir.join(item)).unwrap();
        assert_eq!(wb.doc["name"], "YITA_100P_C");
        assert_eq!(wb.project_path, Some(dir.join("YITA_100P_C.rtcode.json")));
    }
}

#[test]
fn only_block_kind_controls_playback_and_activity() {
    crate::install();
    let player = json!({"id":"custom-player","blocks":[{"kind":"sound_panel"}]});
    let pendulum = json!({"id":"custom-pendulum","blocks":[{"kind":"gravity_panel"}]});
    let motion = json!({"id":"custom-motion","blocks":[{"kind":"motion_command_panel"}]});
    let scope = json!({"id":"custom-graph","blocks":[{"kind":"oscilloscope"}]});
    let other = json!({"id":"op::sound","blocks":[{"kind":"table"}]});
    assert_eq!(playback(&scope), Some(Playback::Scope));
    assert!(matches!(playback(&player), Some(Playback::Application(_))));
    assert_eq!(playback(&other), None);
    let mut state = json!({"connected":true,"enabled":false,"sound":{"playing":true,"paused":false},
            "gravity":{"phase":"identifying"},"workflows":[{"phase":"running"}]});
    let live = Activity::from_link(&state);
    assert!(
        live.is_live(&scope)
            && live.is_live(&player)
            && live.is_live(&pendulum)
            && live.is_live(&motion)
    );
    assert!(!live.is_live(&other));
    state["sound"]["paused"] = json!(true);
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
    std::fs::write(&file, r#"{"name":"invalid","schema":"rtlink-profile/v1"}"#).unwrap();
    assert!(workbench::resolve_selection(&file).is_err());
}

#[test]
fn pdo_group_icons_are_registered_in_the_workbench() {
    crate::install();
    for label in [
        "全部",
        "输出轴",
        "电机轴",
        "电流电压",
        "功率",
        "温度",
        "状态",
    ] {
        assert!(crate::ui::theme::tab_icon(label).is_some(), "{label}");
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
    assert_eq!(power["onActiveClick"]["method"], "device.disable");
    assert_eq!(
        resolve(panels, "op::backup").unwrap()["blocks"][0]["kind"],
        "backup_panel"
    );
    assert!(resolve(panels, "op::assistant").is_none());
    for preset in ws["presets"].as_array().unwrap() {
        let tabs = preset["layout"]["bottom"]["root"]["panels"]
            .as_array()
            .unwrap();
        assert!(tabs.iter().any(|id| id == "op::backup"));
        assert!(!tabs.iter().any(|id| id == "op::assistant"));
    }
    for id in ["op::scope", "op::control", "op::backup"] {
        assert_eq!(resolve(panels, id).unwrap()["closable"], true);
    }
    assert_eq!(
        loaded.doc["topbar"]["connectButton"]["connectLabel"],
        "连接设备"
    );
    assert_eq!(
        loaded.doc["topbar"]["connectButton"]["disconnectLabel"],
        "断开设备"
    );
    assert!(
        loaded.doc["topbar"]["transport"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|opt| opt["value"] == "serial")
    );
    assert!(
        resolve(panels, "op::control").unwrap()["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["kind"] == "external_device_panel")
    );
    assert!(resolve(panels, "op::connection").is_none());
    for preset in ws["presets"].as_array().unwrap() {
        let layout = workbench::build_dock_layout_from_json(&preset["layout"]);
        assert!(!state::layout_contains_panel(&layout, "op::connection"));
    }
    assert!(
        loaded.doc["topbar"]["settingsButton"]["popover"]["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["when"]["eq"] == "serial")
    );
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
                "op::harmonic_reducer_torque_ripple_result",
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
            "op::harmonic_reducer_torque_ripple_result",
            "op::zero_result",
        ] {
            assert!(!state::layout_has_panel(&cleaned, transient), "{transient}");
        }
    }
}

#[test]
fn neo_communication_page_binds_shared_memory_cards_and_tables() {
    crate::install();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let proj_file = root.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let loaded = workbench::load_workbench(None, Some(&proj_file), None);
    let project_path = loaded.project_path.as_ref().expect("NEO_75H_LD project");
    let service = rtcode::service::ProjectService::new(root.into(), Some(project_path)).unwrap();
    let code = service.build_project_state();
    let empty = json!({});
    let dc = crate::ui::data_bind::DataContext {
        code: &code,
        link_full: &empty,
        link_fast: &empty,
        scope: &empty,
        ui: &empty,
        aliases: &loaded.doc["aliases"],
    };

    let comm_page = loaded.doc["workspaces"][0]["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "app-communication")
        .expect("app-communication page");
    let visible: Vec<_> = comm_page["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|b| dc.eval_when(&b["when"]))
        .collect();
    assert!(visible.iter().any(|b| b["title"] == "可选通信"));
    assert!(!visible.iter().any(|b| b["title"] == "CAN-FD 通信参数"));

    let kpi = visible
        .iter()
        .find(|b| b["kind"] == "kpi_grid")
        .expect("shared memory kpi_grid");
    let kpi_items = kpi["items"].as_array().unwrap();
    assert_eq!(kpi_items.len(), 3);
    assert!(!kpi_items.iter().any(|it| it["label"] == "核间分工"));
    for item in kpi_items {
        let val = dc.resolve_ref(item["valuePath"].as_str().unwrap());
        let caption = dc.resolve_ref(item["captionPath"].as_str().unwrap());
        assert!(
            !val.as_str().unwrap_or("").is_empty(),
            "empty value: {item}"
        );
        assert!(
            !caption.as_str().unwrap_or("").is_empty(),
            "empty caption: {item}"
        );
    }

    for title in ["共享内存配置", "共享内存地址映射", "特殊命令码"] {
        let card = visible
            .iter()
            .find(|b| b["title"] == title)
            .unwrap_or_else(|| panic!("missing visible card: {title}"));
        if title == "共享内存配置" {
            assert!(card["headerActions"].is_null());
        }
        if let Some(rt) = card["rightText"].as_str() {
            let rendered = dc.interpolate(rt);
            assert!(
                !rendered.is_empty() && !rendered.contains("{{"),
                "{rendered}"
            );
        }
        let table = &card["children"][0];
        assert_eq!(table["kind"], "data_table");
        assert_eq!(table["projectOnly"], true);
        let rows = dc.rows(table["rowsPath"].as_str().unwrap());
        assert!(!rows.is_empty(), "empty rows for {title}");
        if title == "共享内存配置" {
            assert!(!rows.iter().any(|r| r["name"] == "微秒计时器"));
        }
        for col in table["columns"].as_array().unwrap() {
            let key = col["key"].as_str().unwrap();
            assert!(
                rows.iter()
                    .all(|r| !r[key].as_str().unwrap_or("").is_empty()),
                "missing column {key} in {title}"
            );
        }
    }
}

#[test]
fn flash_card_exposes_three_partition_option_buttons() {
    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P_C.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&wb_file), None, None);
    let build_page = loaded.doc["workspaces"][0]["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "build")
        .expect("build page");
    let flash_card = build_page["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["title"] == "烧录固件")
        .expect("flash card");
    let field = flash_card["children"][0]["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["valuePath"] == "$link/connection/flashOptions")
        .expect("flashOptions field");
    assert_eq!(field["control"], "multiselect");
    assert_eq!(field["onChange"]["method"], "device.configure");
    assert_eq!(field["onChange"]["params"]["flashOptions"], "$value");
    let options: Vec<(&str, &str)> = field["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| (o["value"].as_str().unwrap(), o["label"].as_str().unwrap()))
        .collect();
    assert_eq!(
        options,
        vec![
            ("overwrite_parameters", "覆盖参数区"),
            ("clear_calibration", "清空校准区"),
            ("clear_logs", "清空日志区"),
        ]
    );
}

#[test]
fn build_page_header_exposes_build_and_flash_actions_and_stats_headers_are_bilingual() {
    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P_C.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&wb_file), None, None);
    let build_page = loaded.doc["workspaces"][0]["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "build")
        .expect("build page");
    let header_actions = build_page["headerActions"]
        .as_array()
        .expect("build headerActions");
    assert_eq!(header_actions.len(), 2);
    assert_eq!(header_actions[0]["label"], "增量编译");
    assert_eq!(header_actions[0]["onClick"]["action"], "project_build");
    assert_eq!(
        header_actions[0]["disableWhenErrorsPath"],
        "$code/validation/totalErrors"
    );
    assert_eq!(header_actions[1]["label"], "烧录固件");
    assert_eq!(header_actions[1]["onClick"]["method"], "update.transfer");

    let stats_panel = loaded.doc["workspaces"][1]["panels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "op::stats")
        .expect("stats panel");
    let headers: Vec<&str> = stats_panel["blocks"][0]["headers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h.as_str().unwrap())
        .collect();
    assert_eq!(
        headers,
        vec![
            "通道",
            "最新值",
            "平均值",
            "有效值",
            "峰峰值",
            "最大值",
            "最小值"
        ]
    );
}

#[test]
fn user_mode_hides_project_workspace_and_menus_and_exposes_settings_and_schedule_theme() {
    crate::install();
    let loaded = workbench::load_workbench(None, None, None);
    let workspaces = loaded.doc["workspaces"].as_array().unwrap();
    assert_eq!(workspaces[0]["id"], "configure");
    assert_eq!(workspaces[0]["title"], "工程");
    assert_eq!(workspaces[0]["developerOnly"], true);

    let user_ws: Vec<&str> = workspaces
        .iter()
        .filter(|w| w["developerOnly"] != true)
        .filter_map(|w| w["id"].as_str())
        .collect();
    assert_eq!(user_ws, vec!["operate", "test", "database", "assistant"]);

    let (default_user_ws, _, _) = state::initial_workspace_states_with_persistence(
        &loaded.doc,
        None,
        None,
        None,
        false,
        false,
    );
    assert_eq!(default_user_ws, "operate");
    let (blocked_req_ws, _, _) = state::initial_workspace_states_with_persistence(
        &loaded.doc,
        Some("configure"),
        None,
        None,
        false,
        false,
    );
    assert_eq!(blocked_req_ws, "operate");
    let (default_dev_ws, _, _) = state::initial_workspace_states_with_persistence(
        &loaded.doc,
        None,
        None,
        None,
        true,
        false,
    );
    assert_eq!(default_dev_ws, "configure");

    let menus = loaded.doc["topbar"]["menus"].as_array().unwrap();
    let user_menu_ids: Vec<&str> = menus
        .iter()
        .filter(|m| m["developerOnly"] != true)
        .filter_map(|m| m["id"].as_str())
        .collect();
    assert_eq!(user_menu_ids, vec!["appearance", "settings", "help"]);
    let dev_menu_ids: Vec<&str> = menus.iter().filter_map(|m| m["id"].as_str()).collect();
    assert_eq!(
        dev_menu_ids,
        vec!["project", "build", "appearance", "settings", "help"]
    );

    let appearance = menus.iter().find(|m| m["id"] == "appearance").unwrap();
    let modes: Vec<&str> = appearance["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["onClick"]["mode"].as_str())
        .collect();
    assert_eq!(modes, vec!["system", "schedule", "light", "dark"]);

    let settings = menus.iter().find(|m| m["id"] == "settings").unwrap();
    assert_eq!(settings["title"], "设置");
    let user_settings_actions: Vec<&str> = settings["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["developerOnly"] != true)
        .filter_map(|item| item["onClick"]["action"].as_str())
        .collect();
    assert_eq!(user_settings_actions, vec!["toggle_developer_mode"]);
    let dev_settings_actions: Vec<&str> = settings["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["onClick"]["action"].as_str())
        .collect();
    assert_eq!(
        dev_settings_actions,
        vec!["toggle_developer_mode", "open_components"]
    );

    let help = menus.iter().find(|m| m["id"] == "help").unwrap();
    let help_actions: Vec<&str> = help["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["onClick"]["action"].as_str())
        .collect();
    assert_eq!(help_actions, vec!["open_updates", "guide"]);

    let test_ws = workspaces.iter().find(|w| w["id"] == "test").unwrap();
    assert!(test_ws.get("dockPanels").is_none());
}

#[test]
fn embedded_ui_fonts_decode_to_misans() {
    for raw in [
        include_bytes!("../assets/fonts/MiSans-Medium.woff2").as_slice(),
        include_bytes!("../assets/fonts/MiSans-Semibold.woff2").as_slice(),
        include_bytes!("../assets/fonts/MiSans-Bold.woff2").as_slice(),
    ] {
        let decoded = nsh_core::font_data(raw).expect("WOFF2 font must decode");
        assert_eq!(&decoded[..4], b"OTTO");
        assert_eq!(nsh_core::font_family(&decoded).unwrap(), "MiSans");
    }
}

#[test]
fn all_page_workspaces_share_single_outer_border_frame() {
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root, prelude::*};
    use std::cell::RefCell;

    thread_local! {
        static WS_CASE: RefCell<(serde_json::Value, String)> =
            const { RefCell::new((serde_json::Value::Null, String::new())) };
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct WorkspaceFrameProbeProps {}

    #[component]
    fn WorkspaceFrameProbe(
        _props: WorkspaceFrameProbeProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let (doc, ws_id) = WS_CASE.with(|slot| slot.borrow().clone());
        let ctx = crate::ui::state::StudioCtx::new_headless(doc.clone(), true);
        crate::panels::bind(&ctx);
        let ws_spec = doc["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&ws_id)))
            .cloned()
            .expect("workspace spec");
        view()
            .size_full()
            .child(crate::ui::renderer::render_workspace(&ctx, &ws_spec))
    }

    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P_C.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&wb_file), None, None);

    let mut baseline_pos = None;
    for (ws_id, expected_title) in [
        ("configure", "工程"),
        ("test", "测试"),
        ("database", "数据库"),
        ("assistant", "AI 助手"),
    ] {
        WS_CASE.with(|slot| *slot.borrow_mut() = (loaded.doc.clone(), ws_id.to_owned()));
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1200.0), px(800.0)));
        core.mount_root(&Root::new::<WorkspaceFrameProbe>(
            WorkspaceFrameProbeProps::default,
        ));
        let commit = core.commit().expect("workspace mount commit");

        let has_single_inset = commit.items.iter().any(|item| match item {
            MountItem::Create { id, .. } => core.measure(*id).is_some_and(|b| {
                (b.page.x.0 - 1.0).abs() < 0.1
                    && (b.page.y.0 - 1.0).abs() < 0.1
                    && (b.frame.size.width.0 - 1198.0).abs() < 0.1
            }),
            _ => false,
        });
        assert!(
            has_single_inset,
            "workspace {ws_id} must render inside a 1px outer border frame"
        );

        let has_double_inset = commit.items.iter().any(|item| match item {
            MountItem::Create { id, .. } => core.measure(*id).is_some_and(|b| {
                (b.page.x.0 - 2.0).abs() < 0.1
                    && (b.page.y.0 - 2.0).abs() < 0.1
                    && (b.frame.size.width.0 - 1196.0).abs() < 0.1
            }),
            _ => false,
        });
        assert!(
            !has_double_inset,
            "workspace {ws_id} must not render a nested double outer border"
        );

        let title_pos = commit
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Text { id, text, .. } if text.text.as_str() == expected_title => {
                    core.measure(*id).map(|b| (b.page.x.0, b.page.y.0))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing header title {expected_title} in {ws_id}"));
        let expected_pos = *baseline_pos.get_or_insert(title_pos);
        assert!(
            (title_pos.0 - expected_pos.0).abs() < 0.1
                && (title_pos.1 - expected_pos.1).abs() < 0.1,
            "header title position for {ws_id} ({title_pos:?}) diverged from baseline ({expected_pos:?})"
        );
    }
}

#[test]
fn zhifang_bench_console_mounts_and_executes_safety_interlocked_workflow() {
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
        element::Root, prelude::*,
    };
    use std::{cell::RefCell, sync::Arc};

    type StepFn = Box<dyn FnOnce(&crate::ui::state::StudioCtx)>;

    thread_local! {
        static WB_DOC: RefCell<serde_json::Value> = const { RefCell::new(serde_json::Value::Null) };
        static ZF_STEP: RefCell<Option<StepFn>> = const { RefCell::new(None) };
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ZhifangProbeProps {}

    #[component]
    fn ZhifangProbe(_props: ZhifangProbeProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let doc = WB_DOC.with(|slot| slot.borrow().clone());
        let mut ctx = crate::ui::state::StudioCtx::new_headless(doc.clone(), true);
        ctx.active_workspace.set("test".into());
        ctx.orch = Arc::new(crate::ui::cli_client::CliOrchestrator::for_test(None, None));
        crate::panels::bind(&ctx);
        let ws_spec = doc["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some("test")))
            .cloned()
            .expect("test workspace spec");
        let rendered = crate::ui::renderer::render_workspace(&ctx, &ws_spec);
        let driver_ctx = ctx.clone();
        view()
            .size_full()
            .on_press(move || {
                if let Some(step) = ZF_STEP.with(|slot| slot.borrow_mut().take()) {
                    step(&driver_ctx);
                }
            })
            .child(rendered)
    }

    fn fire_zf_step(
        core: &mut Core<ApproxTextEngine>,
        driver: NodeId,
        f: impl FnOnce(&crate::ui::state::StudioCtx) + 'static,
    ) {
        ZF_STEP.with(|slot| *slot.borrow_mut() = Some(Box::new(f)));
        assert!(core.component_event(
            driver,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
    }

    crate::install();
    let wb_file = project_profiles::yita_dir().join("YITA_100P_C.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&wb_file), None, None);
    WB_DOC.with(|slot| *slot.borrow_mut() = loaded.doc);

    let mut core = Core::new(ApproxTextEngine, Size::new(px(1280.0), px(820.0)));
    core.mount_root(&Root::new::<ZhifangProbe>(ZhifangProbeProps::default));
    let initial_commit = core.commit().expect("initial test workspace commit");
    let driver = initial_commit
        .items
        .iter()
        .find_map(|item| match item {
            MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
            _ => None,
        })
        .expect("mounted ZhifangProbe driver node");
    assert!(
        initial_commit.items.iter().any(
            |item| matches!(item, MountItem::Text { text, .. } if text.text.as_str() == "志方台架")
        ),
        "test header must expose the 志方台架 dock toggle button"
    );

    fire_zf_step(&mut core, driver, |ctx| {
        let snap0 = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({"action": "hw_test", "op": "open_bench_dock"}),
        )
        .expect("open Zhifang bench dock");
        assert_eq!(snap0["hardwareTest"]["suiteKind"], "release");
    });
    let commit_a = core.commit();
    let commit_b = core.commit();

    let all_mounted_texts: Vec<String> = initial_commit
        .items
        .iter()
        .chain(commit_a.iter().flat_map(|c| c.items.iter()))
        .chain(commit_b.iter().flat_map(|c| c.items.iter()))
        .filter_map(|item| match item {
            MountItem::Text { text, .. } => Some(text.text.as_str().to_owned()),
            _ => None,
        })
        .collect();
    for expected_label in ["连接台架", "负载使能", "位置", "速度", "力矩", "气缸"] {
        assert!(
            all_mounted_texts.iter().any(|t| t == expected_label),
            "bench dock panel missing control label: {expected_label}"
        );
    }

    fire_zf_step(&mut core, driver, |ctx| {
        let snap_conn = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "zhifang_connect",
                "params": {
                    "virtual": true,
                    "netId": "192.168.2.100.1.1",
                    "adsPort": 801
                }
            }),
        )
        .expect("connect virtual TwinCAT ADS PLC");
        assert_eq!(
            snap_conn["hardwareTest"]["zhifangBench"]["plc"]["connected"],
            true
        );
        assert!(
            snap_conn["hardwareTest"]["zhifangBench"]["plc"]["resolvedCount"]
                .as_u64()
                .unwrap_or(0)
                >= 14
        );

        let snap_scan = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "zhifang_scan_symbols",
                "params": {"filter": "RmtInt"}
            }),
        )
        .expect("scan PLC symbols");
        assert!(
            snap_scan["hardwareTest"]["zhifangBench"]["scannedSymbolCount"]
                .as_u64()
                .unwrap_or(0)
                >= 10
        );

        assert!(
            crate::panels::hardware_test::handle_action(
                ctx,
                &json!({"action": "hw_test", "op": "zhifang_enable_load"}),
            )
            .is_err(),
            "enable_load before claiming ownership must be rejected"
        );
        let after_err = crate::panels::hardware_test::snapshot(ctx);
        assert!(
            !after_err["zhifangBench"]["retainedError"].is_null(),
            "rejected action must surface retainedError"
        );

        crate::panels::hardware_test::handle_action(
            ctx,
            &json!({"action": "hw_test", "op": "zhifang_claim"}),
        )
        .expect("claim control ownership");

        crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "zhifang_cylinder",
                "params": {"lock": true}
            }),
        )
        .expect("lock cylinder");
        assert!(
            crate::panels::hardware_test::handle_action(
                ctx,
                &json!({"action": "hw_test", "op": "zhifang_enable_load"}),
            )
            .is_err(),
            "enable_load while cylinder is locked must be rejected"
        );

        crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "zhifang_cylinder",
                "params": {"lock": false}
            }),
        )
        .expect("release cylinder");

        crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "zhifang_set_draft",
                "unit": "speed",
                "input": "120"
            }),
        )
        .expect("set target draft");
        let snap_mode = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "zhifang_select_mode",
                "params": {"mode": "torque"}
            }),
        )
        .expect("select torque mode");
        assert_eq!(snap_mode["hardwareTest"]["zhifangBench"]["targetInput"], "");
        assert_eq!(
            snap_mode["hardwareTest"]["zhifangBench"]["plc"]["selectedMode"],
            "torque"
        );

        let snap_en = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({"action": "hw_test", "op": "zhifang_enable_load"}),
        )
        .expect("enable load servo");
        assert_eq!(
            snap_en["hardwareTest"]["zhifangBench"]["plc"]["feedback"]["loadRunning"],
            true
        );
        assert!(
            snap_en["hardwareTest"]["zhifangBench"]["plc"]["commandedTarget"].is_null(),
            "enabling load must not automatically transmit a motion target"
        );

        let snap_tgt = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "zhifang_set_target",
                "params": {"mode": "torque", "value": 4.25}
            }),
        )
        .expect("set torque target");
        assert_eq!(
            snap_tgt["hardwareTest"]["zhifangBench"]["plc"]["commandedTarget"],
            4.25
        );

        let snap_stop = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({"action": "hw_test", "op": "zhifang_stop_load"}),
        )
        .expect("stop load servo");
        assert_eq!(
            snap_stop["hardwareTest"]["zhifangBench"]["plc"]["feedback"]["loadRunning"],
            false
        );

        crate::panels::hardware_test::handle_action(
            ctx,
            &json!({"action": "hw_test", "op": "zhifang_release_control"}),
        )
        .expect("release control ownership");

        let snap_char = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({
                "action": "hw_test",
                "op": "set_bench_rig",
                "preset": "zhifang_dual_motor"
            }),
        )
        .expect("select Zhifang dual-motor preset");
        assert_eq!(
            snap_char["hardwareTest"]["benchRig"]["companionTransport"],
            "twincat_ads"
        );
        assert_eq!(
            snap_char["hardwareTest"]["benchRig"]["adsNetId"],
            "192.168.2.100.1.1"
        );
        assert_eq!(snap_char["hardwareTest"]["benchRig"]["adsPort"], 801);
    });
    let _ = core.commit().expect("post-workflow UI commit");

    fire_zf_step(&mut core, driver, |ctx| {
        let snap_disc = crate::panels::hardware_test::handle_action(
            ctx,
            &json!({"action": "hw_test", "op": "zhifang_disconnect"}),
        )
        .expect("disconnect PLC");
        assert_eq!(
            snap_disc["hardwareTest"]["zhifangBench"]["plc"]["connected"],
            false
        );
        ctx.orch.shutdown();
    });
    let _ = core.commit();
}

fn workflow_fixture(id: &str) -> serde_json::Value {
    let definitions: serde_json::Value = serde_json::from_str(include_str!(
        "../../m2_rtcode/catalog/templates/joint-module.workflows.json"
    ))
    .unwrap();
    let mut workflow = definitions
        .as_array()
        .unwrap()
        .iter()
        .find(|def| def["workflow"]["id"] == id)
        .unwrap()["workflow"]
        .clone();
    workflow["phase"] = serde_json::Value::from("running");
    workflow
}

#[test]
fn device_feedback_and_inferred_steps_follow_the_active_variant() {
    use crate::ui::state::workflow::{can_confirm, segment_view};
    let mut wf = workflow_fixture("encoder_joint");
    wf["id"] = json!("renamed");
    wf["progressPct"] = json!(66);
    let progress = |w: &serde_json::Value| segment_view(w).unwrap().progress;
    assert_eq!(progress(&wf).completed, 11);
    wf["stage"] = json!(11);
    wf["activeVariant"] = json!("output");
    assert_eq!(progress(&wf).completed, 2);
    assert_eq!(segment_view(&wf).unwrap().rows[0]["label"], "输出轴");
    wf["stage"] = json!(0);
    wf["progressPct"] = json!(40);
    assert_eq!(progress(&wf).completed, 3);
    wf["activeVariant"] = json!("motor");
    assert_eq!(progress(&wf).completed, 3);
    wf["feedbackSeen"] = json!(false);
    assert!(!progress(&wf).scanning);
    assert!(!can_confirm(&wf));
    wf["requiresConfirm"] = json!(true);
    assert!(can_confirm(&wf));
}

#[test]
fn step_maps_and_offsets_are_profile_driven() {
    use crate::ui::state::workflow::step_index;
    let friction = workflow_fixture("friction_id");
    assert_eq!(step_index(&friction["progressView"], 0x52), 3);
    assert_eq!(step_index(&friction["progressView"], 0x5e), 6);
    let ripple = workflow_fixture("harmonic_reducer_torque_ripple");
    assert_eq!(step_index(&ripple["progressView"], 3), 2);
    assert_eq!(step_index(&ripple["progressView"], 6), 4);
}

#[test]
fn electrical_cycles_follow_the_motor_and_the_device_direction() {
    use crate::ui::state::workflow::cycle_progress;
    let workflow = workflow_fixture("electrical_zero");
    let spec = &workflow["progressView"];
    let project = json!({"actuator":{"motor":{"polePairs":14}},"firmware":{"policy":{"calibrationStartS":1.2,"calibrationSweepS":1,"calibrationHoldS":1,"calibrationRampS":1}}});
    let cycles = |stage, pct| cycle_progress(spec, &project, stage, pct).unwrap();
    assert_eq!(cycles(1, 0.).completed, 0);
    assert_eq!(cycles(2, 50.).completed, 13);
    assert_eq!(cycles(3, 50.).completed, 14);
    assert_eq!(cycles(3, 74.).completed, 20);
    assert_eq!(cycles(4, 99.).completed, 28);
    assert!(!cycles(5, 100.).scanning);
    let other = json!({"actuator":{"motor":{"polePairs":7}}});
    assert_eq!(cycle_progress(spec, &other, 5, 100.).unwrap().completed, 14);
}
