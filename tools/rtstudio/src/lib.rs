pub mod canvas_plot;
pub mod cli_client;
pub mod data_bind;
pub mod format;
pub mod renderer;
pub mod shell;
pub mod state;
pub mod svg_canvas;
pub mod theme;
pub mod widgets;
pub mod workbench;

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_base::dock::{DockAreaLayout, PanelKeys};
    use serde_json::json;
    use std::path::Path;

    #[test]
    fn svg_renderers_produce_valid_markup_for_charts_and_2d_vectors() {
        let chart = json!({
            "xLabel": "X",
            "yLabel": "Y",
            "series": [
                {"id": "s1", "label": "A", "color": "#EF4444", "style": "line", "points": [[-5.0, -0.3], [0.0, 0.0], [5.0, 0.3]]},
                {"id": "s2", "label": "B", "color": "#0EA5E9", "style": "scatter", "points": [[-4.0, -0.25], [4.0, 0.25]]}
            ]
        });
        let (svg_chart, readout, overlay) =
            svg_canvas::render_chart_tab_svg_interactive(&chart, 640.0, 280.0, true, Some(320.0));
        assert!(svg_chart.starts_with("<svg"));
        assert!(svg_chart.contains("<path"));
        assert!(svg_chart.contains("<circle"));
        assert!(!svg_chart.contains("<text"));
        assert_eq!(overlay.legend.len(), 2);
        let readout = readout.expect("hover inside plot bounds should produce readout");
        assert_eq!(readout.items.len(), 2);

        let lcd_drawing = canvas_plot::paint_lcd_pdo_row(
            260.0,
            36.0,
            "5.736",
            "rad",
            &[[0.0, 5.1], [0.5, 5.5], [1.0, 5.736]],
            0,
            None,
            true,
            false,
        );
        assert!(!lcd_drawing.finish().ops.is_empty());

        let (osc_drawing, osc_readout) =
            canvas_plot::paint_oscilloscope_canvas(&chart, 720.0, 340.0, false, Some(340.0));
        assert!(!osc_drawing.finish().ops.is_empty());
        assert!(osc_readout.is_some());
    }

    #[test]
    fn dual_axis_oscilloscope_svg_renders_y2_ticks_trigger_and_cursors() {
        let tab = json!({
            "xLabel": "t (s)",
            "yLabel": "Y1 (u1)",
            "y2Label": "Y2 (u2)",
            "xMin": 0.0,
            "xMax": 2.0,
            "scaleMode": "dual",
            "triggerMarker": {
                "t": 0.5,
                "level": 0.15,
                "channel": "ch1",
                "locked": true
            },
            "cursorA": 0.4,
            "cursorB": 1.4,
            "series": [
                {
                    "id": "ch1",
                    "label": "CH1",
                    "shortLabel": "CH1",
                    "unit": "u1",
                    "color": "#0EA5E9",
                    "yAxis": "left",
                    "style": "line",
                    "points": [[0.0, -0.2], [0.5, 0.15], [1.5, 0.25]]
                },
                {
                    "id": "ch2",
                    "label": "CH2",
                    "shortLabel": "CH2",
                    "unit": "u2",
                    "color": "#10B981",
                    "yAxis": "right",
                    "style": "line",
                    "points": [[0.0, -8.0], [1.0, 4.0], [2.0, 12.0]]
                }
            ]
        });
        let (pad_l, plot_w, x_min, x_max) = svg_canvas::chart_plot_x_bounds(&tab, 800.0);
        assert_eq!(pad_l, 62.0);
        assert!((plot_w - 676.0).abs() < 1e-6);
        assert_eq!((x_min, x_max), (0.0, 2.0));

        let (svg_out, readout, overlay) =
            svg_canvas::render_chart_tab_svg_interactive(&tab, 800.0, 360.0, false, Some(400.0));
        assert!(svg_out.starts_with("<svg"));
        assert!(!svg_out.contains("<text"));
        assert_eq!(overlay.y1_label, "Y1 (u1)");
        assert_eq!(overlay.y2_label.as_deref(), Some("Y2 (u2)"));
        assert!(overlay.trigger_badge_y.is_some());
        assert_eq!(overlay.cursor_badges.len(), 2);
        assert_eq!(overlay.y1_ticks.len(), 5);
        assert_eq!(overlay.y2_ticks.len(), 5);
        let readout = readout.expect("crosshair readout");
        assert_eq!(readout.items.len(), 2);
        assert!(readout.items[0].value_text.ends_with(" u1"));
        assert!(readout.items[1].value_text.ends_with(" u2"));
    }

    #[test]
    fn macos_config_path_uses_application_support_instead_of_tmp() {
        let p = cli_client::ToolPathsConfig::config_file();
        assert!(p.ends_with("rtstudio/tools.json"));
        #[cfg(target_os = "macos")]
        if std::env::var_os("HOME").is_some() {
            assert!(
                p.to_string_lossy().contains("Library/Application Support"),
                "expected Application Support path on macOS, got {}",
                p.display()
            );
        }
    }

    #[test]
    fn project_rtstudio_json_inherits_template_and_resolves_four_companion_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let wb_file = root.join("projects/YITA_100P/YITA_100P.rtstudio.json");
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
        assert_eq!(workspaces.len(), 2);
        assert_eq!(workspaces[0]["kind"], "sidebar_pages");
        assert_eq!(workspaces[1]["kind"], "dock_area");

        let (active_ws, pages, docks) =
            state::initial_workspace_states(&loaded.doc, Some("operate"), None, None);
        assert_eq!(active_ws, "operate");
        assert_eq!(pages.get("configure").map(String::as_str), Some("overview"));
        let op_dock = docks.get("operate").expect("operate dock layout");
        let serialized = serde_json::to_value(op_dock.to_state(&PanelKeys)).unwrap();
        let restored = DockAreaLayout::from_state(
            &serde_json::from_value(serialized).unwrap(),
            &mut PanelKeys,
        );
        assert!(state::layout_has_panel(&restored, "op::scope"));
        assert!(state::layout_has_panel(&restored, "op::control"));
    }

    #[test]
    fn every_declarative_rpc_in_workbench_template_uses_supported_backend_methods() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let wb_file = root.join("projects/YITA_100P/YITA_100P.rtstudio.json");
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
            "scope.state",
            "scope.action",
            "scope.load_profile",
            "scope.apply_profile",
            "scope.ingest",
            "scope.ingest_batch",
            "scope.poll_samples",
            "scope.open_tab",
            "scope.open_live_tab",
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
    fn dropdown_select_and_menu_popover_open_overlay_and_select_on_press() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent,
            ViewKind, element::Root, prelude::*,
        };
        use std::sync::Mutex;

        static CHOSEN: Mutex<Option<String>> = Mutex::new(None);

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct TestDropdownProps {}

        #[component]
        fn TestDropdownApp(_props: TestDropdownProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let opts = vec![
                json!({"value": "csv", "label": "同步速度 (CSV)"}),
                json!({"value": "csp", "label": "同步位置 (CSP)"}),
            ];
            view().child(widgets::dropdown_select(
                &json!("csv"),
                &opts,
                "控制模式",
                220.0,
                move |v| {
                    if let Ok(mut g) = CHOSEN.lock() {
                        *g = v.as_str().map(str::to_owned);
                    }
                },
            ))
        }

        if let Ok(mut g) = CHOSEN.lock() {
            *g = None;
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(800.0), px(600.0)));
        let root = Root::new::<TestDropdownApp>(TestDropdownProps::default);
        core.mount_root(&root);
        let batch0 = core.commit().expect("initial mount batch");

        let mut pressable_ids: Vec<NodeId> = Vec::new();
        for item in &batch0.items {
            if let MountItem::Create {
                id,
                kind: ViewKind::View,
                ..
            } = item
                && core.listens(*id, EventKind::Press)
            {
                pressable_ids.push(*id);
            }
        }
        assert!(
            !pressable_ids.is_empty(),
            "dropdown trigger view must listen for Press events"
        );
        let trigger_id = pressable_ids[0];

        let handled = core.component_event(
            trigger_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        );
        assert!(handled, "pressing dropdown trigger must be handled");
        let batch_open = core
            .commit()
            .expect("pressing dropdown trigger must mount popup overlay");
        let mut option_rows: Vec<(NodeId, String)> = Vec::new();
        for i in &batch_open.items {
            if let MountItem::ViewProps { id, props } = i
                && props.accessibility.role == AccessibilityRole::Option
                && core.listens(*id, EventKind::Press)
            {
                let lbl = props
                    .accessibility
                    .label
                    .as_deref()
                    .unwrap_or_default()
                    .to_owned();
                option_rows.push((*id, lbl));
            } else if let MountItem::AccessibilityLabel { id, label } = i
                && let Some(entry) = option_rows.iter_mut().find(|(oid, _)| oid == id)
            {
                entry.1 = label.as_deref().unwrap_or_default().to_owned();
            }
        }
        assert!(
            option_rows.len() >= 2,
            "opened dropdown overlay must mount clickable AccessibilityRole::Option rows on press, got {:?}",
            option_rows
        );
        let csp_id = option_rows
            .iter()
            .find(|(_, lbl)| lbl.contains("CSP"))
            .map(|(id, _)| *id)
            .unwrap_or_else(|| option_rows.last().unwrap().0);
        core.component_event(
            csp_id,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        );
        let _ = core.commit();
        let picked = CHOSEN.lock().unwrap().clone();
        assert_eq!(
            picked.as_deref(),
            Some("csp"),
            "pressing dropdown option must invoke on_select callback"
        );
    }
}

#[path = "../../rtcode/src/terminal/mod.rs"]
pub mod terminal;
#[path = "../../rtscope/src/spectrum_math.rs"]
pub mod spectrum_math;
