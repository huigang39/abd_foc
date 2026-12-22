use crate::ui::{
    canvas_plot::{
        CurvePattern, ScopeCurve, ScopePlot, paint_oscilloscope_canvas, paint_scope_plot,
    },
    shell::render_workbench,
    spectrum_math::{FFT_SIZES, WindowFft},
    state::{PositionView, ScopeSampleBuffer, StudioCtx},
};
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent, element::Root,
    platform::Appearance, prelude::*,
};
use serde_json::{Value, json};
use std::{cell::RefCell, rc::Rc, time::Instant};

type StepFn = Box<dyn FnOnce(&StudioCtx)>;

thread_local! {
    static TEST_WB: RefCell<Value> = const { RefCell::new(Value::Null) };
    static NEXT_STEP: RefCell<Option<StepFn>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
struct StressShellProps {}

#[component]
fn StressShellApp(_props: StressShellProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    let wb = TEST_WB.with(|slot| slot.borrow().clone());
    let ctx = StudioCtx::new_headless(wb, true);
    let driver_ctx = ctx.clone();
    view()
        .size_full()
        .on_press(move || {
            if let Some(step) = NEXT_STEP.with(|slot| slot.borrow_mut().take()) {
                step(&driver_ctx);
            }
        })
        .child(render_workbench(&ctx))
}

fn mount_stress_shell(wb: Value) -> (Core<ApproxTextEngine>, NodeId) {
    crate::ui::extension::with_test_default(|| {
        TEST_WB.with(|slot| *slot.borrow_mut() = wb);
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1380.0), px(860.0)));
        let root = Root::new::<StressShellApp>(StressShellProps::default);
        core.mount_root(&root);
        let batch0 = core.commit().expect("initial mount batch");
        let driver = batch0
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .expect("mounted driver node");
        (core, driver)
    })
}

fn run_step(
    core: &mut Core<ApproxTextEngine>,
    driver: NodeId,
    action: impl FnOnce(&StudioCtx) + 'static,
) {
    crate::ui::extension::with_test_default(|| {
        NEXT_STEP.with(|slot| *slot.borrow_mut() = Some(Box::new(action)));
        assert!(core.component_event(
            driver,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        let _ = core.commit();
    });
}

fn minimal_stress_workbench() -> Value {
    json!({
        "schema": "rtstudio-workbench/v1",
        "name": "stress-unit",
        "window": {"title": "Stress", "width": 1380, "height": 860},
        "topbar": {"menus": []},
        "aliases": {},
        "workspaces": [
            {
                "id": "operate",
                "title": "运行",
                "kind": "dock_area",
                "layout": {
                    "center": {"kind": "tabs", "panels": ["op::scope", "op::sdo"]},
                    "left": {"size": 300, "root": {"kind": "tabs", "panels": ["op::pdo"]}},
                    "bottom": {"size": 180, "root": {"kind": "tabs", "panels": ["op::logs"]}}
                },
                "panels": [
                    {"id": "op::scope", "title": "示波器", "closable": true, "blocks": [{"kind": "oscilloscope"}]},
                    {"id": "op::sdo", "title": "SDO", "closable": true, "blocks": [{"kind": "sdo_table"}]},
                    {"id": "op::pdo", "title": "PDO", "closable": true, "blocks": [{"kind": "pdo_table"}]},
                    {"id": "op::logs", "title": "日志", "closable": true, "blocks": [{"kind": "logs"}]}
                ]
            }
        ]
    })
}

#[test]
fn scope_buffer_320k_rows_16_channels_nan_rollover_and_fft_budget() {
    let mut buf = ScopeSampleBuffer::default();
    let channels: Vec<String> = (0..16).map(|i| format!("ch_{i}")).collect();
    let stride = channels.len() + 1;
    let total_rows = 320_000usize;
    let batch_rows = 8_000usize;

    let start_ingest = Instant::now();
    let mut seq = 0u64;
    for chunk_idx in 0..(total_rows / batch_rows) {
        let mut flat = Vec::with_capacity(batch_rows * stride);
        for local in 0..batch_rows {
            let idx = chunk_idx * batch_rows + local;
            let t = idx as f64 * 0.001;
            flat.push(t);
            for ch in 0..channels.len() {
                let val = if idx.is_multiple_of(10_007) && ch == 0 {
                    f64::NAN
                } else if idx.is_multiple_of(15_013) && ch == 1 {
                    f64::INFINITY
                } else {
                    (t * (20.0 + ch as f64 * 3.0) * std::f64::consts::TAU).sin()
                };
                flat.push(val);
            }
        }
        seq += batch_rows as u64;
        let b64 = rt_shared::f64_b64::encode_f64s(&flat);
        let delta = if chunk_idx == 0 {
            json!({
                "seq": seq,
                "uiRevision": 1,
                "channels": channels,
                "rowStride": stride,
                "rowsB64": b64
            })
        } else {
            json!({
                "seq": seq,
                "uiRevision": 1,
                "rowStride": stride,
                "rowsB64": b64
            })
        };
        assert!(buf.ingest_delta(&delta));
    }
    assert_eq!(buf.rows.len(), 300_000);
    assert!(
        start_ingest.elapsed().as_secs_f64() < 15.0,
        "320k-row ingestion took {:?}",
        start_ingest.elapsed()
    );

    let last_t = buf.rows.back().unwrap()[0];
    let epoch_before = buf.epoch;
    let mut jitter_row = vec![last_t - 0.05];
    jitter_row.extend(std::iter::repeat_n(1.0, channels.len()));
    assert!(!buf.ingest_delta(&json!({
        "seq": seq + 1,
        "uiRevision": 1,
        "rows": [jitter_row]
    })));
    assert_eq!(buf.epoch, epoch_before);
    assert_eq!(buf.rows.len(), 300_000);

    for &n_fft in &[FFT_SIZES[0], 2048, *FFT_SIZES.last().unwrap()] {
        let fft_started = Instant::now();
        let mut fft =
            WindowFft::new(0..buf.rows.len(), n_fft, |i| buf.rows[i][0]).expect("valid FFT window");
        let (mean, pts) = fft
            .spectrum(|i| Some(buf.rows[i][3]))
            .expect("finite channel spectrum");
        assert!(mean.is_finite() && !pts.is_empty());
        assert!(
            fft_started.elapsed().as_millis() < 2000,
            "FFT {n_fft} on 300k rows took {:?}",
            fft_started.elapsed()
        );
    }

    let pts = buf.sparkline("ch_0", 240, PositionView::default());
    assert!(!pts.is_empty() && pts.len() <= 960);

    let plot = ScopePlot {
        axes: json!({"xMin": 0.0, "xMax": 10.0, "scaleMode": "dual"}),
        curves: vec![
            ScopeCurve {
                source_col: 1,
                normalization: None,
                label: "CH0".into(),
                unit: "A".into(),
                rgb: [0x0E, 0xA5, 0xE9],
                right_axis: false,
                pattern: CurvePattern::Solid,
                line_width: 1.8,
                point_size: 3.0,
                points: vec![
                    [0.0, 1.0],
                    [1.0, f64::NAN],
                    [2.0, f64::INFINITY],
                    [3.0, -2.5],
                ],
                overview: vec![[0.0, 1.0], [3.0, -2.5]],
                latest: Some("-2.50".into()),
            },
            ScopeCurve {
                source_col: 2,
                normalization: None,
                label: "CH1".into(),
                unit: "V".into(),
                rgb: [0x10, 0xB9, 0x81],
                right_axis: true,
                pattern: CurvePattern::Dashed,
                line_width: 1.5,
                point_size: 0.0,
                points: vec![[0.0, 48.0], [5.0, 48.2], [10.0, 47.9]],
                overview: vec![[0.0, 48.0], [10.0, 47.9]],
                latest: Some("47.9".into()),
            },
        ],
    };
    for &(w, h) in &[(120.0, 60.0), (800.0, 400.0), (3840.0, 2160.0)] {
        for dark in [false, true] {
            let (drawing, _) = paint_scope_plot(&plot, w, h, dark, Some(w * 0.5), None);
            assert!(!drawing.finish().ops.is_empty());
        }
    }
    let chart = json!({
        "xMin": 0.0,
        "xMax": 5.0,
        "series": [{"id": "s", "label": "S", "color": "#EF4444", "points": [[0.0, 0.0], [2.5, 1.0], [5.0, -1.0]]}]
    });
    let (osc, readout) = paint_oscilloscope_canvas(&chart, 640.0, 320.0, true, Some(320.0));
    assert!(!osc.finish().ops.is_empty() && readout.is_some());

    let mut reset_row = vec![0.0];
    reset_row.extend(std::iter::repeat_n(2.0, channels.len()));
    assert!(buf.ingest_delta(&json!({
        "seq": seq + 2,
        "uiRevision": 1,
        "rows": [reset_row]
    })));
    assert_eq!(buf.epoch, epoch_before + 1);
    assert_eq!(buf.rows.len(), 1);
}

#[test]
fn scope_panel_32_cap_and_toast_500_storm_remain_bounded() {
    let (mut core, driver) = mount_stress_shell(minimal_stress_workbench());

    run_step(&mut core, driver, |ctx| {
        let mut spawned = Vec::new();
        for _ in 0..31 {
            let id = ctx
                .spawn_new_scope_panel()
                .expect("scope panels up to 32 must succeed");
            spawned.push(id);
        }
        assert_eq!(spawned.len(), 31);
        assert!(
            ctx.spawn_new_scope_panel().is_err(),
            "33rd scope panel must be rejected by cap"
        );

        ctx.push_keyed_toast("critical:fault", "danger", "严重过流", "相电流超限");
        let huge_detail = "telemetry line\n".repeat(400);
        for i in 0..500u32 {
            match i % 4 {
                0 => ctx.push_toast("info", format!("通知 {i}"), &huge_detail),
                1 => {
                    ctx.push_keyed_toast("job:build", "loading", "编译中", format!("step {i}"));
                    ctx.finish_keyed_toast("job:build", "success", "编译完成", format!("done {i}"));
                }
                2 => {
                    ctx.push_keyed_toast(
                        &format!("warn:{}", i % 5),
                        "warning",
                        "温升预警",
                        format!("T={i}"),
                    );
                }
                _ => {
                    ctx.push_toast("success", format!("操作 {i}"), "ok");
                }
            }
            if i % 10 == 0 {
                ctx.advance_toasts(false);
            }
        }
        let history = ctx.notifications.get_untracked();
        assert!(
            history.len() <= 40,
            "history exceeded 40: {}",
            history.len()
        );
        assert!(
            history
                .iter()
                .any(|n| n.key.as_deref() == Some("critical:fault")),
            "active critical error must survive notification rollover"
        );
        assert!(ctx.visible_toasts.get_untracked().len() <= 3);
    });
    assert!(core.measure(driver).is_some());

    run_step(&mut core, driver, |ctx| {
        ctx.dismiss_all_toasts();
        ctx.clear_notifications();
        assert!(ctx.notifications.get_untracked().is_empty());
        assert_eq!(ctx.unread_count.get_untracked(), 0);
    });
    assert!(core.measure(driver).is_some());
}

#[test]
fn sdo_500_pdo_64_log_1000_telemetry_and_extreme_viewport_sweep() {
    let (mut core, driver) = mount_stress_shell(minimal_stress_workbench());

    run_step(&mut core, driver, |ctx| {
        let sdo_entries: Vec<Value> = (0..520)
            .map(|i| {
                json!({
                    "id": format!("sdo.{:04X}", 0x2000 + i),
                    "name": format!("控制参数 {i}"),
                    "group": format!("分组 {}", i % 8),
                    "layer": if i % 2 == 0 { "control" } else { "hardware" },
                    "type": "f32",
                    "writable": i % 3 != 0,
                    "value": i as f64 * 0.25,
                    "savedValue": i as f64 * 0.25,
                    "min": -1000.0,
                    "max": 1000.0,
                    "modified": i % 17 == 0,
                    "unit": "A"
                })
            })
            .collect();

        let mut txpdo = serde_json::Map::new();
        let mut pdo_channels = Vec::new();
        for i in 0..64 {
            let id = format!("sig_{i:02}");
            txpdo.insert(id.clone(), json!(i as f64 * 0.1));
            pdo_channels.push(json!({
                "id": id,
                "label": format!("信号 {i}"),
                "group": match i % 4 {
                    0 => "输出轴",
                    1 => "电流电压",
                    2 => "温度",
                    _ => "状态",
                },
                "unit": "rad"
            }));
        }
        let logs: Vec<Value> = (0..1200)
            .map(|i| {
                json!({
                    "ts": format!("12:00:{:02}.{:03}", (i / 1000) % 60, i % 1000),
                    "level": if i % 20 == 0 { "error" } else if i % 5 == 0 { "warn" } else { "info" },
                    "msg": format!("遥测日志条目 #{i}")
                })
            })
            .collect();

        ctx.link_full.set(Rc::new(json!({
            "connected": true,
            "sdoSource": "device",
            "sdoEntries": sdo_entries,
            "txpdoChannels": pdo_channels,
            "connection": {"transport": "virtual"}
        })));
        ctx.link_fast.set(Rc::new(json!({
            "connected": true,
            "enabled": true,
            "transport": "virtual",
            "actualSampleHz": 500.0,
            "txpdoValues": Value::Object(txpdo),
            "rxpdoValues": {"mode": 9, "target": 1.5},
            "statusSummary": {"state": "operation_enabled", "faultWords": [0, 0, 0, 0, 0]},
            "logs": logs
        })));
        let mut buf = ctx.scope_buf.borrow_mut();
        let rows: Vec<Vec<f64>> = (0..1000)
            .map(|i| {
                vec![
                    i as f64 * 0.002,
                    (i as f64 * 0.05).sin(),
                    (i as f64 * 0.05).cos(),
                ]
            })
            .collect();
        buf.ingest_delta(&json!({
            "seq": 1000,
            "uiRevision": 1,
            "channels": ["sig_00", "sig_01"],
            "rows": rows
        }));
    });

    let viewports = [
        (320.0, 240.0),
        (640.0, 480.0),
        (1020.0, 660.0),
        (1380.0, 860.0),
        (2560.0, 1440.0),
        (3840.0, 2160.0),
    ];
    let searches = ["参数 12", "200A", "", "不存在的字段"];
    let groups = ["全部", "分组 0", "分组 3", "全部"];
    let pdo_groups = ["全部", "输出轴", "电流电压", "温度"];

    for (idx, &(w, h)) in viewports.iter().enumerate() {
        core.set_viewport(Size::new(px(w), px(h)));
        let search = searches[idx % searches.len()];
        let group = groups[idx % groups.len()];
        let pdo_group = pdo_groups[idx % pdo_groups.len()];
        run_step(&mut core, driver, move |ctx| {
            set_color_scheme(if idx % 2 == 0 {
                Appearance::Light
            } else {
                Appearance::Dark
            });
            ctx.viewport_width.set(w);
            ctx.sdo_search.set(search.into());
            ctx.sdo_group.set(group.into());
            ctx.pdo_group.set(pdo_group.into());
            ctx.show_tools_modal.set(idx == 2);
            ctx.show_exit_modal.set(idx == 4);
            ctx.scope_gen.set((idx + 1) as u64);
            ctx.pdo_gen.set((idx + 1) as u64);
        });
        assert!(core.measure(driver).is_some());
    }
    run_step(&mut core, driver, |ctx| {
        ctx.show_tools_modal.set(false);
        ctx.show_exit_modal.set(false);
        set_color_scheme(Appearance::Light);
    });
}
