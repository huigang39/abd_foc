use super::plan::{build, report};
use super::*;

fn op(name: &str, value: f64, duration_ms: u64) -> Operation {
    Operation::Device {
        action: name.into(),
        index: "0x9302".into(),
        value,
        duration_ms,
    }
}
fn fixture() -> (Value, Value, Value) {
    let fast = json!({"deviceSessionId":82,"connected":true,"enabled":true,"effectiveMode":9,
            "targetUnit":"rad/s","targetMax":10,"rxpdoValues":{"controlword":15,"target":0}});
    let full = json!({"connected":true,"assistedControlVersion":1,"deviceSessionId":82,"sdoSource":"firmware",
            "sdoVersion":[1,2],"sdoEntries":[{"id":"sdo.9302","index":"0x9302","label":"速度环增益",
            "min":0,"max":10,"value":3,"activeValue":4,"writable":true}]});
    (
        fast,
        full,
        json!({"projectName":"demo","revision":1,"projectPath":"demo.rtcode.json","dirty":false}),
    )
}

#[test]
fn workbench_writes_need_plans_and_bind_session_mode_and_variant() {
    let (mut fast, mut full, code) = fixture();
    let operation = |name: &str, args: Value| Operation::Workbench {
        name: name.to_owned(),
        arguments: args.to_string(),
    };
    for name in [
        "project.save",
        "workflow.start",
        "scope.clear",
        "logs.clear",
        "pdo.manual",
        "device.reboot",
        "sdo.restore",
        "export.session",
        "invoke",
    ] {
        assert!(workbench::display(name, &json!({})).is_none());
    }
    let ui = workbench::display(
        "float_panel",
        &json!({"panel":"op::scope","cmd":"quit","action":"invoke"}),
    )
    .unwrap();
    assert_eq!(ui["cmd"], "action");
    assert_eq!(ui["spec"]["action"], "float_panel");
    assert!(workbench::display("scope.configure", &json!({"action":"export_csv"})).is_none());
    assert!(build(&operation("invoke", json!({})), &fast, &full, &code).is_err());
    assert!(
        build(
            &operation("export.session", json!({"sn":"../escape","id":1})),
            &fast,
            &full,
            &code
        )
        .is_err()
    );
    let jog = operation(
        "pdo.manual",
        json!({"target":0.01,"controlword":15,"writes":{"rxpdo.target":77}}),
    );
    let plan = build(&jog, &fast, &full, &code).unwrap();
    assert_eq!(plan.command["params"]["writes"]["rxpdo.target"], 0.01);
    assert!(
        plan.command["params"]["writes"]
            .get("controlword")
            .is_none()
    );
    assert!(
        build(
            &operation("pdo.manual", json!({"target":99})),
            &fast,
            &full,
            &code
        )
        .is_err()
    );
    let start = operation("workflow.start", json!({"id":"friction_id","variant":"70"}));
    fast["workflows"] = json!([{"id":"friction_id","title":"摩擦辨识","phase":"idle","variants":[{"id":"70","label":"70 °C"}]}]);
    assert!(build(&start, &fast, &full, &code).is_err());
    fast["enabled"] = false.into();
    fast["rxpdoValues"]["controlword"] = 6.into();
    assert!(
        build(
            &operation("workflow.start", json!({"id":"friction_id"})),
            &fast,
            &full,
            &code
        )
        .is_err()
    );
    let proposal = build(&start, &fast, &full, &code).unwrap();
    assert_eq!(proposal.command["params"]["variant"], "70");
    assert!(proposal.detail.contains("70 °C"));
    fast["deviceSessionId"] = 83.into();
    full["deviceSessionId"] = 83.into();
    assert_ne!(proposal, build(&start, &fast, &full, &code).unwrap());
    assert_eq!(
        build(
            &operation("project.save", json!({"cmd":"quit"})),
            &fast,
            &full,
            &code
        )
        .unwrap()
        .command,
        json!({"cmd":"project","op":"save"})
    );
    assert!(
        build(
            &operation("project.mutate", json!({"op":"quit"})),
            &fast,
            &full,
            &code
        )
        .is_err()
    );
}

#[test]
fn complete_project_table_is_bound_to_one_review_and_its_source() {
    let (mut fast, full, mut code) = fixture();
    fast["enabled"] = false.into();
    fast["connected"] = false.into();
    let mut rules: Vec<_> = (0..16)
        .map(|n| {
            json!({
                "id":format!("rule-{n}"), "code": n+0x4100,
                "detection":{"kind":format!("test_{n}"),"threshold":n},
                "description": "保留原有保护说明".repeat(12)
            })
        })
        .collect();
    code["configuration"] = json!({"design":{"faults":rules}});
    code["faultRows"] = json!([{"id":"rule-0","kind":"test_0","displayName":"编码器通信超时"}]);
    let original = code.clone();
    rules.reverse();
    for (name, args) in [
        (
            "project.set",
            json!({"path":"/design/faults","value":rules}),
        ),
        (
            "project.mutate",
            json!({"op":"set_pointer","pointer":"/design/faults","value":rules}),
        ),
    ] {
        assert!(args.to_string().len() > 4096);
        assert!(workbench::display(name, &args).is_none());
        let op = Operation::Workbench {
            name: name.into(),
            arguments: args.to_string(),
        };
        let plan = build(&op, &fast, &full, &code).unwrap();
        let review = plan.preview.as_ref().unwrap();
        assert_eq!(review.order.len(), 16);
        assert_eq!(
            review.order[0],
            (
                "0x4100    编码器通信超时".to_owned(),
                "0x410F    rule-15".to_owned()
            )
        );
        assert!(plan.detail.contains("16 项 → 16 项") && plan.detail.contains("仅顺序变化"));
        let before: Value = serde_json::from_str(review.before.as_deref().unwrap()).unwrap();
        let after: Value = serde_json::from_str(&review.after).unwrap();
        assert_eq!(
            before["value"],
            original["configuration"]["design"]["faults"]
        );
        assert_eq!(after, args);
        let submitted = if name == "project.set" {
            &plan.command
        } else {
            &plan.command["params"]
        };
        assert_eq!(submitted["value"], after["value"]);
        assert_eq!(code, original);
        let mut changed = code.clone();
        changed["configuration"]["design"]["faults"][15]["description"] = "changed".into();
        let updated = build(&op, &fast, &full, &changed).unwrap();
        assert!(!updated.detail.contains("仅顺序变化"));
        assert!(updated.preview.as_ref().unwrap().order.is_empty());
        assert_ne!(plan, updated);
        fast["enabled"] = true.into();
        assert!(build(&op, &fast, &full, &code).is_err());
        fast["enabled"] = false.into();
    }
    let short = workbench::plan(
        "project.set",
        r#"{"path":"/design/faults","value":[]}"#,
        &fast,
        &full,
        &code,
    )
    .unwrap();
    assert!(short.preview.is_some() && short.detail.contains("16 项 → 0 项"));
}

#[test]
fn long_review_is_bounded_and_only_for_project_edits() {
    let (mut fast, full, mut code) = fixture();
    fast["enabled"] = false.into();
    code["configuration"] = json!({"name":"demo"});
    let args = |n| json!({"path":"/name","value":"x".repeat(n)}).to_string();
    let plan = |name: &str, raw: &str| workbench::plan(name, raw, &fast, &full, &code);
    assert!(plan("project.set", &args(2)).unwrap().preview.is_none());
    assert!(plan("project.set", &args(800)).unwrap().preview.is_some());
    assert!(plan("project.set", &args(65536)).is_err());
    assert!(plan("project.save", &args(800)).is_err());
    assert!(plan("device.reboot", &args(5000)).is_err());
    let raw =
        json!({"op":"set_fault_detection","faultId":"test","value":"a".repeat(5000)}).to_string();
    let preview = plan("project.mutate", &raw).unwrap().preview.unwrap();
    assert!(preview.before.is_none());
    assert_eq!(
        serde_json::from_str::<Value>(&preview.after)
            .unwrap()
            .to_string(),
        raw
    );
}

#[test]
fn sdo_confirm_uses_the_correct_bank_and_binds_the_readback() {
    let (fast, mut full, code) = fixture();
    let temp = op("sdo_tune", 5., 0);
    let plan = build(&temp, &fast, &full, &code).unwrap();
    assert!(plan.detail.contains("速度环增益") && plan.detail.contains("4 → 5"));
    let p = &plan.command["params"];
    assert_eq!(p["expectedValue"], 4);
    assert_eq!(p["expectedSessionId"], 82);
    assert_eq!(p["expectedMode"], 9);
    assert_eq!(p["expectedSdoVersion"], json!([1, 2]));
    assert_eq!(
        build(&op("sdo_stage", 5., 0), &fast, &full, &code)
            .unwrap()
            .command["params"]["expectedValue"],
        3
    );
    assert!(build(&op("sdo_tune", 15., 0), &fast, &full, &code).is_err());
    assert!(build(&op("sdo_save", 0., 0), &fast, &full, &code).is_err());
    let result = |v: &Value| report(&plan.command, &json!({"ok":true,"result":v}));
    assert_eq!(result(&full)["ok"], false);
    full["sdoEntries"][0]["activeValue"] = json!(5.);
    assert_eq!(result(&full)["readBack"], 5.);
    assert_ne!(plan, build(&temp, &fast, &full, &code).unwrap());
    full["sdoEntries"][0]["writable"] = false.into();
    assert!(build(&temp, &fast, &full, &code).is_err());
}

#[test]
fn approval_countdown_uses_the_original_request_deadline() {
    let created = Instant::now();
    let request = Request {
        operation: op("connect", 0., 0),
        reply: mpsc::channel().0,
        cancel: Arc::new(AtomicBool::new(false)),
        created,
    };
    for (ms, expected) in [
        (0, 90),
        (999, 90),
        (1_000, 89),
        (44_820, 46),
        (80_000, 10),
        (89_999, 1),
        (90_000, 0),
        (112_000, 0),
    ] {
        assert_eq!(
            request.seconds_left(created + Duration::from_millis(ms)),
            expected
        );
    }
    request.cancel.store(true, Ordering::Release);
    assert_eq!(request.seconds_left(created + Duration::from_secs(2)), 0);
}

#[test]
fn countdown_refreshes_the_mounted_label() {
    use nsh_core::{
        ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, element::Root,
    };
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct ClockProps {}
    #[component]
    fn Clock(_props: ClockProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let seconds = signal(90_u64);
        view()
            .on_press(move || seconds.set(89))
            .child(countdown(seconds))
    }
    let mut core = Core::new(ApproxTextEngine, Size::new(px(464.), px(160.)));
    core.mount_root(&Root::new::<Clock>(ClockProps::default));
    let initial = core.commit().unwrap();
    let label = |item: &MountItem, expected: &str| matches!(item, MountItem::Text { text, .. } if text.text.as_str() == expected);
    assert!(
        initial
            .items
            .iter()
            .any(|item| label(item, "仅本次有效, 剩余 90 秒"))
    );
    let trigger = initial
        .items
        .iter()
        .find_map(|item| match item {
            MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
            _ => None,
        })
        .unwrap();
    assert!(core.component_event(
        trigger,
        EventKind::Press,
        &EventPayload::Press(PressEvent::default())
    ));
    let update = core.commit().unwrap();
    assert!(
        update
            .items
            .iter()
            .any(|item| label(item, "仅本次有效, 剩余 89 秒"))
    );
}

#[test]
fn only_a_matching_explicit_confirmation_can_be_consumed_once() {
    let (fast, full, code) = fixture();
    let pending = |elapsed| {
        let operation = op("jog", 0.01, 3000);
        let plan = build(&operation, &fast, &full, &code).unwrap();
        let request = Request {
            operation,
            reply: mpsc::channel().0,
            cancel: Arc::new(AtomicBool::new(false)),
            created: Instant::now() - elapsed,
        };
        Rc::new(Pending { request, plan })
    };
    let p = pending(Duration::ZERO);
    let mut slot = Some(p.clone());
    assert!(!consume(&pending(Duration::ZERO), &mut slot, true));
    assert!(consume(&p, &mut slot, true));
    assert!(!consume(&p, &mut slot, true));
    assert!(!consume(&p, &mut Some(p.clone()), false));
    let expired = pending(LIMIT);
    assert!(!consume(&expired, &mut Some(expired.clone()), true));
    p.request.cancel.store(true, Ordering::Release);
    assert!(!consume(&p, &mut Some(p.clone()), true));
}

#[test]
fn ui_operations_cannot_smuggle_invoke_actions_or_arbitrary_paths() {
    assert_eq!(
        ui_command("scope_fft", "", "on").unwrap(),
        json!({"cmd":"scope","op":"fft","value":true})
    );
    assert_eq!(
        ui_command("open", "op::scope", "").unwrap()["cmd"],
        "navigate"
    );
    for name in [
        "invoke",
        "action",
        "pdo.write",
        "scope_clear",
        "update.transfer",
        "sdo.write",
        "project",
        "quit",
    ] {
        assert!(ui_command(name, "", "").is_err());
    }
    assert!(
        serde_json::from_value::<Operation>(json!({"studio_device":{"action":"flash","index":"",
            "value":0,"durationMs":0,"path":"other.bin","approved":true}}))
        .is_err()
    );
    let (mut fast, full, code) = fixture();
    for action in [
        "device.enable",
        "pdo.write",
        "enable",
        "flash",
        "disconnect",
    ] {
        assert!(build(&op(action, 0., 0), &fast, &full, &code).is_err());
    }
    let jog = op("jog", 0.02, 1000);
    assert!(build(&jog, &fast, &full, &code).is_ok());
    fast["deviceSessionId"] = 83.into();
    assert!(build(&jog, &fast, &full, &code).is_err());
}

#[test]
fn flash_approval_tracks_the_manifest_probe_and_project() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("build");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("firmware.hex"), b"test").unwrap();
    let code = json!({"dirty":false,"projectPath":root.path().join("demo.rtcode.json")});
    let fast = json!({"connected":false,"enabled":false});
    let mut full = json!({"connected":false,"assistedControlVersion":1,
            "connection":{"debuggerProbe":"1234","debuggerDevice":"test"}} );
    let action = op("flash", 0., 0);
    assert!(build(&action, &fast, &full, &code).is_err());
    let update = |c: &str| {
        std::fs::write(
            dir.join("manifest.json"),
            json!({"status":"built","firmwareReady":true,
            "artifacts":[{"path":"firmware.hex","kind":"hex","sha256":c.repeat(64)}]})
            .to_string(),
        )
        .unwrap()
    };
    update("a");
    let p = build(&action, &fast, &full, &code).unwrap();
    update("b");
    assert_ne!(p, build(&action, &fast, &full, &code).unwrap());
    update("a");
    full["connection"]["debuggerProbe"] = "9876".into();
    assert_ne!(p, build(&action, &fast, &full, &code).unwrap());
}
