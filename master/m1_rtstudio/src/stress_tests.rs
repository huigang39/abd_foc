use crate::ui::{
    shell::{dispatch_local, render_workbench},
    state::StudioCtx,
    workbench,
};
use nsh_core::{
    ApproxTextEngine, Core, EventKind, EventPayload, MountItem, NodeId, PressEvent, element::Root,
    platform::Appearance, prelude::*,
};
use serde_json::{Value, json};
use std::{cell::RefCell, path::Path, rc::Rc, sync::mpsc};

type StepFn = Box<dyn FnOnce(&StudioCtx)>;

thread_local! {
    static WB_DOC: RefCell<Value> = const { RefCell::new(Value::Null) };
    static WB_STEP: RefCell<Option<StepFn>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
struct FullWorkbenchStressProps {}

#[component]
fn FullWorkbenchStressApp(
    _props: FullWorkbenchStressProps,
    _cx: Scope<NoEvent>,
) -> impl IntoElement {
    let doc = WB_DOC.with(|slot| slot.borrow().clone());
    let ctx = StudioCtx::new_headless(doc, true);
    crate::panels::bind(&ctx);
    let driver_ctx = ctx.clone();
    view()
        .size_full()
        .on_press(move || {
            if let Some(step) = WB_STEP.with(|slot| slot.borrow_mut().take()) {
                step(&driver_ctx);
            }
        })
        .child(render_workbench(&ctx))
}

fn run_step(
    core: &mut Core<ApproxTextEngine>,
    driver: NodeId,
    action: impl FnOnce(&StudioCtx) + 'static,
) {
    WB_STEP.with(|slot| *slot.borrow_mut() = Some(Box::new(action)));
    assert!(core.component_event(
        driver,
        EventKind::Press,
        &EventPayload::Press(PressEvent::default()),
    ));
    let _ = core.commit();
}

fn dispatch_sync(ctx: &StudioCtx, cmd: Value) -> Value {
    let (tx, rx) = mpsc::channel();
    dispatch_local(ctx, &cmd, tx);
    rx.try_recv().unwrap_or_else(|_| json!({"ok": false}))
}

#[test]
fn full_workbench_shell_thrashing_all_workspaces_and_invalid_inputs() {
    crate::install();
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let neo_proj = root_dir.join("projects/NEO_75H_LD/NEO_75H_LD.rtcode.json");
    let loaded = workbench::load_workbench(None, Some(&neo_proj), None);
    let project_path = loaded.project_path.as_ref().expect("NEO_75H_LD project");
    let service = rtcode::service::ProjectService::new(root_dir.into(), Some(project_path))
        .expect("ProjectService for NEO_75H_LD");
    let mut code_state = service.build_project_state();
    code_state["driverDevices"]["hasTorque"] = json!(true);

    WB_DOC.with(|slot| *slot.borrow_mut() = loaded.doc.clone());
    let mut core = Core::new(ApproxTextEngine, Size::new(px(1380.0), px(860.0)));
    let root = Root::new::<FullWorkbenchStressApp>(FullWorkbenchStressProps::default);
    core.mount_root(&root);
    let batch0 = core.commit().expect("initial mount batch");
    let driver = batch0
        .items
        .iter()
        .find_map(|item| match item {
            MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
            _ => None,
        })
        .expect("mounted workbench driver node");

    run_step(&mut core, driver, move |ctx| {
        ctx.code_state.set(Rc::new(code_state));
        ctx.link_fast.set(Rc::new(json!({
            "connected": true,
            "enabled": false,
            "transport": "virtual",
            "actualSampleHz": 200.0,
            "deviceSessionId": 42,
            "feedbackFresh": true,
            "statusSummary": {"state": "ready", "faultWords": [0, 0, 0, 0, 0, 0]},
            "txpdoValues": {
                "statusword": 33,
                "bus_voltage_v": 48.0,
                "iq_a": 0.1,
                "id_a": 0.0,
                "motor_temp_c": 36.0,
                "inverter_temp_c": 35.0,
                "output_position_rad": 1.25,
                "output_velocity_rad_s": 0.0,
                "valid_flags": 2
            }
        })));
    });

    let workspaces = ["configure", "operate", "test", "database", "assistant"];
    let pages = [
        "overview",
        "board",
        "actuator",
        "app-communication",
        "algo-current",
        "build",
    ];
    let viewports = [
        (320.0, 240.0),
        (640.0, 480.0),
        (1020.0, 660.0),
        (1380.0, 860.0),
        (2560.0, 1440.0),
        (3840.0, 2160.0),
    ];

    for step in 0..36usize {
        let ws = workspaces[step % workspaces.len()];
        let page = pages[step % pages.len()];
        let (w, h) = viewports[step % viewports.len()];
        core.set_viewport(Size::new(px(w), px(h)));
        run_step(&mut core, driver, move |ctx| {
            set_color_scheme(if step % 2 == 0 {
                Appearance::Light
            } else {
                Appearance::Dark
            });
            ctx.viewport_width.set(w);
            ctx.developer_mode.set(step % 5 != 0);
            ctx.active_workspace.set(ws.into());
            if ws == "configure" {
                ctx.navigate_page(Some("configure"), page);
            }
        });
        assert!(core.measure(driver).is_some());
    }

    run_step(&mut core, driver, |ctx| {
        ctx.developer_mode.set(true);
        ctx.active_workspace.set("test".into());
    });

    for spec in [
        json!({"action": "hw_test", "op": "set_threshold", "key": "minBusV", "value": -999.0}),
        json!({"action": "hw_test", "op": "set_threshold", "key": "minBusV", "value": 999999.0}),
        json!({"action": "hw_test", "op": "set_threshold", "key": "unknownKey", "value": 1.0}),
        json!({"action": "hw_test", "op": "set_duration", "id": "state_mode_csv", "value": 0.0}),
        json!({"action": "hw_test", "op": "set_duration", "id": "state_mode_csv", "value": 99999.0}),
        json!({"action": "hw_test", "op": "judge", "id": "nonexistent_case", "status": "pass"}),
        json!({"action": "hw_test", "op": "judge", "id": "state_mode_csv", "status": "invalid"}),
        json!({"action": "hw_test", "op": "filter", "filter": "failed"}),
        json!({"action": "hw_test", "op": "filter", "filter": "all"}),
        json!({"action": "hw_test", "op": "toggle_group", "group": "algo-control"}),
        json!({"action": "hw_test", "op": "set_suite", "suite": "characteristic"}),
        json!({"action": "hw_test", "op": "set_bench_rig", "loadMode": "locked_rotor", "torqueSource": "dyn200_modbus"}),
        json!({"action": "hw_test", "op": "set_char_param", "key": "ktPointCount", "value": 8}),
        json!({"action": "hw_test", "op": "set_suite", "suite": "factory"}),
        json!({"action": "hw_test", "op": "set_suite", "suite": "release"}),
        json!({"action": "hw_test", "op": "reset_thresholds"}),
        json!({"action": "hw_test", "op": "reset"}),
        json!({"action": "hw_test", "op": "bogus_op"}),
    ] {
        run_step(&mut core, driver, move |ctx| {
            let _ = dispatch_sync(ctx, json!({"cmd": "action", "spec": spec}));
        });
    }

    run_step(&mut core, driver, |ctx| {
        ctx.active_workspace.set("database".into());
    });
    for spec in [
        json!({"action": "database", "op": "select", "sn": "CON"}),
        json!({"action": "database", "op": "select", "sn": "../escape"}),
        json!({"action": "database", "op": "select", "sn": ""}),
        json!({"action": "database", "op": "search", "query": "NEO"}),
        json!({"action": "database", "op": "search", "query": ""}),
    ] {
        run_step(&mut core, driver, move |ctx| {
            let _ = dispatch_sync(ctx, json!({"cmd": "action", "spec": spec}));
        });
    }

    run_step(&mut core, driver, |ctx| {
        let inspect = dispatch_sync(ctx, json!({"cmd": "inspect"}));
        assert_eq!(inspect["ok"], true);
        assert!(inspect["hardwareTest"]["total"].as_u64().unwrap_or(0) > 10);
        set_color_scheme(Appearance::Light);
    });
}

#[test]
fn calibration_cases_render_unified_card_strips_across_lifecycle() {
    crate::install();
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let yita_wb = crate::project_profiles::yita_dir().join("YITA_100P_C.rtstudio.json");
    let loaded = workbench::load_workbench(Some(&yita_wb), None, None);
    let project_path = loaded.project_path.as_ref().expect("YITA_100P_C project");
    let service = rtcode::service::ProjectService::new(root_dir.into(), Some(project_path))
        .expect("ProjectService for YITA_100P_C");
    let mut code_state = service.build_project_state();
    code_state["driverDevices"]["hasTorque"] = json!(true);

    WB_DOC.with(|slot| *slot.borrow_mut() = loaded.doc.clone());
    let mut core = Core::new(ApproxTextEngine, Size::new(px(1380.0), px(860.0)));
    let root = Root::new::<FullWorkbenchStressApp>(FullWorkbenchStressProps::default);
    core.mount_root(&root);
    let batch0 = core.commit().expect("initial mount batch");
    let driver = batch0
        .items
        .iter()
        .find_map(|item| match item {
            MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
            _ => None,
        })
        .expect("mounted driver");

    let collect_texts = |core: &mut Core<ApproxTextEngine>,
                         driver: NodeId,
                         action: Box<dyn FnOnce(&StudioCtx)>|
     -> Vec<String> {
        WB_STEP.with(|slot| *slot.borrow_mut() = Some(action));
        assert!(core.component_event(
            driver,
            EventKind::Press,
            &EventPayload::Press(PressEvent::default()),
        ));
        let Some(batch) = core.commit() else {
            return Vec::new();
        };
        batch
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.as_str().to_owned()),
                _ => None,
            })
            .collect()
    };

    let _ = collect_texts(
        &mut core,
        driver,
        Box::new(move |ctx| {
            ctx.code_state.set(Rc::new(code_state));
            ctx.active_workspace.set("test".into());
        }),
    );

    let fric_texts = collect_texts(
        &mut core,
        driver,
        Box::new(|ctx| {
            let _ = dispatch_sync(
                ctx,
                json!({"cmd": "action", "spec": {"action": "hw_test", "op": "expand", "id": "cal_friction_id"}}),
            );
        }),
    );
    for expected in ["全部辨识", "30 °C", "50 °C", "70 °C", "测试"] {
        assert!(
            fric_texts.iter().any(|t| t == expected),
            "cal_friction_id missing {expected}: {fric_texts:?}"
        );
    }
    assert!(
        !fric_texts
            .iter()
            .any(|t| t == "启动辨识" || t == "确认写入")
    );

    let ez_idle = collect_texts(
        &mut core,
        driver,
        Box::new(|ctx| {
            let _ = dispatch_sync(
                ctx,
                json!({"cmd": "action", "spec": {"action": "hw_test", "op": "expand", "id": "cal_electrical_zero"}}),
            );
        }),
    );
    assert!(ez_idle.iter().any(|t| t == "零位校准"));
    assert!(ez_idle.iter().any(|t| t == "测试"));
    assert!(!ez_idle.iter().any(|t| t == "启动校准" || t == "确认写入"));

    let ez_pending = collect_texts(
        &mut core,
        driver,
        Box::new(|ctx| {
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "workflows": [{
                    "id": "electrical_zero",
                    "phase": "pending_confirm",
                    "requiresConfirm": true,
                    "scatterCount": 96,
                    "calibrated": false
                }]
            })));
        }),
    );
    for expected in ["待确认", "确认写入", "放弃"] {
        assert!(
            ez_pending.iter().any(|t| t == expected),
            "pending electrical_zero missing {expected}: {ez_pending:?}"
        );
    }

    let rip_pending = collect_texts(
        &mut core,
        driver,
        Box::new(|ctx| {
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "txpdoValues": {"load_torque_nm": 0.125},
                "workflows": [{
                    "id": "harmonic_reducer_torque_ripple",
                    "phase": "pending_confirm",
                    "requiresConfirm": true,
                    "hasResult": true,
                    "calibrated": false
                }]
            })));
            let _ = dispatch_sync(
                ctx,
                json!({"cmd": "action", "spec": {"action": "hw_test", "op": "expand", "id": "cal_harmonic_reducer_torque_ripple"}}),
            );
        }),
    );
    for expected in [
        "谐波减速机力矩倍频辨识",
        "待确认",
        "查看",
        "确认写入",
        "放弃",
    ] {
        assert!(
            rip_pending.iter().any(|t| t == expected),
            "pending harmonic_reducer_torque_ripple missing {expected}: {rip_pending:?}"
        );
    }

    let trq_done = collect_texts(
        &mut core,
        driver,
        Box::new(|ctx| {
            ctx.link_fast.set(Rc::new(json!({
                "connected": true,
                "workflows": [{
                    "id": "load_torque_zero",
                    "phase": "committed",
                    "requiresConfirm": true,
                    "hasResult": true,
                    "calibrated": true
                }]
            })));
            let _ = dispatch_sync(
                ctx,
                json!({"cmd": "action", "spec": {"action": "hw_test", "op": "expand", "id": "cal_torque_zero"}}),
            );
        }),
    );
    for expected in ["零位校准", "已校准", "查看", "重测"] {
        assert!(
            trq_done.iter().any(|t| t == expected),
            "committed load_torque_zero missing {expected}: {trq_done:?}"
        );
    }
}
