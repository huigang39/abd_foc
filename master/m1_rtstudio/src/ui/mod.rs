pub mod canvas_plot;
pub mod cli_client;
pub mod data_bind;
pub mod extension;
pub mod format;
pub mod renderer;
pub mod shell;
pub mod state;
pub mod theme;
pub mod widgets;
pub mod workbench;

#[cfg(test)]
mod stress_tests;

pub const APP_VERSION: &str = match option_env!("RTSTUDIO_RELEASE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

pub use rt_shared::{spectrum_math, terminal};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn dual_axis_scope_canvas_renders_y2_ticks_trigger_cursors_and_hover_readout() {
        let plot = canvas_plot::ScopePlot {
            axes: json!({
                "xLabel": "t (s)",
                "yLabel": "Y1 (u1)",
                "y2Label": "Y2 (u2)",
                "xMin": 0.0,
                "xMax": 2.0,
                "scaleMode": "dual",
                "compact": true,
                "triggerMarker": {
                    "t": 0.5,
                    "level": 0.15,
                    "channel": "ch1",
                    "locked": true
                },
                "cursorA": 0.4,
                "cursorB": 1.4
            }),
            curves: vec![
                canvas_plot::ScopeCurve {
                    source_col: 1,
                    normalization: None,
                    label: "CH1".into(),
                    unit: "u1".into(),
                    rgb: [0x0E, 0xA5, 0xE9],
                    right_axis: false,
                    pattern: canvas_plot::CurvePattern::Solid,
                    line_width: 1.8,
                    point_size: 0.0,
                    points: vec![[0.0, -0.2], [0.5, 0.15], [1.5, 0.25]],
                    overview: Vec::new(),
                    latest: Some("0.25 u1".into()),
                },
                canvas_plot::ScopeCurve {
                    source_col: 2,
                    normalization: None,
                    label: "CH2".into(),
                    unit: "u2".into(),
                    rgb: [0x10, 0xB9, 0x81],
                    right_axis: true,
                    pattern: canvas_plot::CurvePattern::Dashed,
                    line_width: 1.8,
                    point_size: 0.0,
                    points: vec![[0.0, -8.0], [1.0, 4.0], [2.0, 12.0]],
                    overview: Vec::new(),
                    latest: Some("12 u2".into()),
                },
            ],
        };
        let (_, _, x_min, x_max) = plot.x_bounds((800.0, 360.0), None);
        assert_eq!((x_min, x_max), (0.0, 2.0));
        let (painter, readout) =
            canvas_plot::paint_scope_plot(&plot, 800.0, 360.0, false, Some(340.0), None);
        assert!(!painter.finish().ops.is_empty());
        let readout = readout.expect("crosshair readout");
        assert_eq!(readout.items.len(), 2);
        assert!(readout.items[0].value_text.ends_with(" u1"));
        assert!(readout.items[1].value_text.ends_with(" u2"));
    }

    #[test]
    fn macos_config_path_uses_application_support_instead_of_tmp() {
        let p = cli_client::StudioPaths::preferences_file();
        assert!(p.ends_with("rtstudio/preferences.json"));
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
                json!({"value": "csv", "label": "CSV", "note": "周期同步速度"}),
                json!({"value": "csp", "label": "CSP", "note": "周期同步位置"}),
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
        let contains = |items: &[MountItem], label: &str| {
            items.iter().any(
                |item| matches!(item, MountItem::Text {text, ..} if text.text.as_str() == label),
            )
        };
        assert!(contains(&batch0.items, "CSV") && contains(&batch0.items, "周期同步速度"));
        assert!(!contains(&batch0.items, "周期同步位置"));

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
        let closed = core.commit().expect("selected item updates the trigger");
        assert!(contains(&closed.items, "CSP") && contains(&closed.items, "周期同步位置"));
        let picked = CHOSEN.lock().unwrap().clone();
        assert_eq!(
            picked.as_deref(),
            Some("csp"),
            "pressing dropdown option must invoke on_select callback"
        );
    }
}
