pub mod extension;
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

/// Identity of the running binary, independent of a downloaded or pending version.
pub const APP_VERSION: &str = match option_env!("RTSTUDIO_RELEASE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
            items.iter().any(|item| matches!(item, MountItem::Text {text, ..} if text.text.as_str() == label))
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

pub use rt_shared::{spectrum_math, terminal, tr_format};
