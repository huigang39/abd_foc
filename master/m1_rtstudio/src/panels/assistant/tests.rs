use super::*;
use std::fs;
fn fixture() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().canonicalize().unwrap();
    fs::create_dir_all(p.join("master/m2_rtcode/catalog")).unwrap();
    fs::create_dir_all(p.join("master/workbench")).unwrap();
    fs::create_dir_all(p.join("slave/firmware")).unwrap();
    fs::write(
        p.join("master/m2_rtcode/catalog/project_options.json"),
        r#"{"devices":[]}"#,
    )
    .unwrap();
    fs::write(
        p.join("master/workbench/workbench.rtstudio.json"),
        r#"{"workspaces":[{"pages":[{"id":"algo-filter"}]}]}"#,
    )
    .unwrap();
    fs::write(p.join("slave/library.json"), r#"{"files":[]}"#).unwrap();
    fs::write(p.join("slave/firmware/sample.c"), "int original;\r\n").unwrap();
    (tmp, p)
}
fn edit(
    e: &mut source::Edits,
    p: &Path,
    name: &str,
    old: &str,
    new: &str,
) -> Result<String, String> {
    e.tool(p, "studio_edit", &json!({"path":name,"old":old,"new":new}))
}
#[test]
fn show_code_reuses_the_scoped_overlay_and_returns_only_metadata() {
    let (_tmp, root) = fixture();
    let (events, rx) = mpsc::channel();
    let job = Job {
        events,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let mut changes = source::Edits::default();
    let name = "slave/firmware/sample.c";
    edit(&mut changes, &root, name, "original", "updated").unwrap();
    assert!(
        media::show_code(
            &job,
            &changes,
            &root,
            &json!({"paths":[name,"slave/../forbidden.h"]})
        )
        .is_err()
    );
    assert!(rx.try_recv().is_err());
    let result = media::show_code(
        &job,
        &changes,
        &root,
        &json!({"paths":[name,"master/m2_rtcode/catalog/project_options.json"]}),
    )
    .unwrap();
    assert!(!result.contains("int updated"));
    let Event::Display("源码", raw) = rx.try_recv().unwrap() else {
        panic!()
    };
    let blocks: Vec<nsh_base::text_view::CodeBlock> = serde_json::from_str(&raw).unwrap();
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].code, "int updated;\r\n");
    assert!(blocks[0].meta.as_ref().unwrap().contains("暂存"));
    assert_eq!(
        fs::read_to_string(root.join(name)).unwrap(),
        "int original;\r\n"
    );
}
#[test]
fn overlay_is_scoped_and_never_builds_or_edits_the_host() {
    let (_tmp, p) = fixture();
    let mut e = source::Edits::default();
    for f in [
        "slave/../bad.c",
        "slave/d:bad.c",
        "slave/a\\test.c",
        "master/m2_rtcode/catalog/templates/new.json",
        "master/m1_rtstudio/src/main.rs",
        "projects/FOO/data.json",
        "slave/.git/HEAD",
        "slave/firmware/x.exe",
    ] {
        assert!(edit(&mut e, &p, f, "", "test").is_err(), "{f}");
    }
    let path = "slave/firmware/sample.c";
    edit(&mut e, &p, path, "int original;\n", "int changed;\n").unwrap();
    let r = e
        .tool(
            &p,
            "studio_find",
            &json!({"path":"slave/","query":"changed","start":1}),
        )
        .unwrap();
    assert!(r.contains("changed"));
    assert!(
        e.diff()
            .iter()
            .any(|file| file.patch.contains("+int changed;"))
    );
    assert_eq!(
        fs::read_to_string(p.join(path)).unwrap(),
        "int original;\r\n"
    );
    let ext = r#"{"id":"test","schema":1,"title":"滤波","page":"algo-filter","fields":[{"type":"boolean","label":"开关","default":false,"key":"active"}]}"#;
    edit(
        &mut e,
        &p,
        "master/m2_rtcode/catalog/extensions/test.json",
        "",
        ext,
    )
    .unwrap();
    e.apply(&p).unwrap();
    assert_eq!(
        fs::read_to_string(p.join(path)).unwrap(),
        "int changed;\r\n"
    );
    assert_eq!(
        fs::read_to_string(p.join("master/m2_rtcode/catalog/extensions/test.json")).unwrap(),
        ext
    );
}
#[test]
fn staged_comparisons_keep_the_original_snapshot_and_count_only_source_lines() {
    let (_tmp, root) = fixture();
    let mut e = source::Edits::default();
    let path = "slave/firmware/sample.c";
    edit(&mut e, &root, path, "int original;\n", "int a;\nint b;\n").unwrap();
    edit(
        &mut e,
        &root,
        "slave/firmware/other.h",
        "",
        "+++ data\n--- old\n",
    )
    .unwrap();
    fs::write(root.join(path), "unrelated\n").unwrap();
    assert_eq!(
        e.sides(path),
        Some(("int original;\r\n", "int a;\r\nint b;\r\n"))
    );
    let files = e.diff();
    assert_eq!(files.len(), 2);
    assert!(files[0].created);
    assert_eq!((files[0].added, files[0].deleted), (2, 0));
    assert!(!files[1].created);
    assert_eq!((files[1].added, files[1].deleted), (2, 1));
    assert!(files[1].patch.contains("-int original;"));
    assert_eq!(fs::read_to_string(root.join(path)).unwrap(), "unrelated\n");
}

#[test]
fn invalid_manifests_and_conflicts_block_the_whole_batch() {
    let (_tmp, p) = fixture();
    let mut e = source::Edits::default();
    edit(&mut e, &p, "slave/firmware/filter.c", "", "int x;").unwrap();
    assert!(e.validate(&p).is_err());
    edit(
        &mut e,
        &p,
        "slave/library.json",
        "[]",
        r#"[{"path":"firmware/filter.c"}]"#,
    )
    .unwrap();
    e.validate(&p).unwrap();
    fs::write(p.join("slave/library.json"), "{}").unwrap();
    assert!(e.apply(&p).is_err());
    assert!(!p.join("slave/firmware/filter.c").exists());
    assert_eq!(
        fs::read_to_string(p.join("slave/library.json")).unwrap(),
        "{}"
    );
}
#[test]
fn interface_edits_are_previewable_without_modifying_the_template() {
    let (_tmp, p) = fixture();
    let file = "master/workbench/ui.json";
    let mut e = source::Edits::default();
    edit(
        &mut e,
        &p,
        file,
        "",
        r##"{"schema":1,"colors":{"PRIMARY":["#1199FF","#22AACC"]},"layout":{"gap":16}}"##,
    )
    .unwrap();
    e.validate(&p).unwrap();
    assert_eq!(e.design().unwrap().unwrap().layout.gap, 16);
    assert!(!p.join(file).exists());
    e.apply(&p).unwrap();
    let mut invalid = source::Edits::default();
    edit(&mut invalid, &p, file, "#1199FF", "bad").unwrap();
    assert!(invalid.apply(&p).is_err());
    assert!(
        fs::read_to_string(p.join(file))
            .unwrap()
            .contains("#1199FF")
    );
}
#[test]
fn subscription_guard() {
    assert_eq!(
        server::check_usage(&json!({"rateLimits":{
            "primary":{"usedPercent":15,"windowDurationMins":300},
            "secondary":{"usedPercent":60,"windowDurationMins":10080,"resetsAt":123}
        }}))
        .unwrap(),
        "ChatGPT · 5 小时额度剩余 85% / 周额度剩余 40%"
    );
    assert!(server::check_usage(&json!({"rateLimits":{"primary":{"usedPercent":100}}})).is_err());
    assert!(server::check_usage(&json!({"ordinaryUsageAllowed":false})).is_err());
    assert!(server::check_usage(&json!({})).is_err());
    assert_eq!(
        server::check_usage(
            &json!({"rateLimits":{"primary":{"usedPercent":20,"windowDurationMins":43200}}})
        )
        .unwrap(),
        "ChatGPT · 月额度剩余 80%"
    );
    assert!(
        server::check_usage(&json!({"rateLimits":{"primary":{"usedPercent":35}}}))
            .unwrap()
            .contains("65%")
    );
}
#[test]
#[ignore = "Requires a locally signed-in Codex CLI. Does not send a model turn."]
fn codex_handshake() {
    let (_tmp, p) = fixture();
    let (events, _rx) = mpsc::channel();
    let job = Job {
        events,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let mut s = Session::open(Some(p), &job).unwrap();
    s.check(&job, false).unwrap();
    s.list_models(&job).unwrap();
    s.choice = s.choice.resolve(&s.models);
    assert!(!s.choice.model.is_empty());
    s.start(&job).unwrap();
    assert!(!s.thread.is_empty());
}
#[test]
#[ignore = "Requires a locally signed-in Antigravity CLI (agy). Does not send a model turn."]
fn antigravity_handshake() {
    let (_tmp, p) = fixture();
    let (events, _rx) = mpsc::channel();
    let job = Job {
        events,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let mut s = Session::open_with(models::Provider::Antigravity, Some(p), false, &job).unwrap();
    s.check(&job, false).unwrap();
    s.list_models(&job).unwrap();
    s.choice = s.choice.resolve(&s.models);
    assert!(!s.choice.model.is_empty());
    assert!(!s.choice.effort.is_empty());
    assert!(
        s.account.contains("剩余"),
        "unexpected account: {}",
        s.account
    );
    assert!(!s.thread.is_empty());
}
#[test]
#[ignore = "Sends a synthetic prompt with no private data using ChatGPT plan quota"]
fn codex_synthetic_change() {
    let (_tmp, p) = fixture();
    fs::create_dir_all(p.join("master/m2_rtcode/catalog/extensions")).unwrap();
    fs::write(
        p.join("master/m2_rtcode/catalog/extensions/README.md"),
        "Synthetic test only. Do not use any external systems.",
    )
    .unwrap();
    let (events, _rx) = mpsc::channel();
    let job = Job {
        events,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let mut s = Session::open(Some(p.clone()), &job).unwrap();
    s.ask(&job,"这是隔离的合成测试. 用 studio_read 查看 codebase/firmware/sample.c, 将 original 重命名为附件指定的名字, 仅需调用 studio_edit 和 studio_check, 最后回复 OK.",&[
        Attachment{name:"test.txt".into(),body:"new identifier = sensor_sample".into(),image:false}
    ], None).unwrap();
    assert!(
        s.diff
            .iter()
            .any(|file| file.patch.contains("+int sensor_sample;"))
    );
    assert!(s.problem.is_none());
    assert_eq!(
        fs::read_to_string(p.join("slave/firmware/sample.c")).unwrap(),
        "int original;\r\n"
    );
    s.edits.apply(&p).unwrap();
    assert_eq!(
        fs::read_to_string(p.join("slave/firmware/sample.c")).unwrap(),
        "int sensor_sample;\r\n"
    );
}
