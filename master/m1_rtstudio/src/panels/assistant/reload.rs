use super::*;
use crate::ui::theme::live::Style;
use std::{collections::BTreeMap, fs, time::SystemTime};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Paths {
    catalog: PathBuf,
    library: PathBuf,
    workbench: Option<PathBuf>,
}
impl Paths {
    fn from(ctx: &StudioCtx) -> Option<Self> {
        let state = ctx.code_state.get_untracked();
        Some(Self {
            catalog: state["catalogPath"].as_str()?.into(),
            library: state["buildEnv"]["codebasePath"].as_str()?.into(),
            workbench: ctx.workbench_path.get_untracked(),
        })
    }
    fn repo_root(&self) -> PathBuf {
        self.catalog
            .ancestors()
            .find(|p| p.join("master/workbench").is_dir())
            .map(Path::to_owned)
            .unwrap_or_else(|| self.catalog.parent().unwrap_or(&self.catalog).to_owned())
    }
    fn template(&self) -> PathBuf {
        self.repo_root()
            .join("master/workbench/workbench.rtstudio.json")
    }
    fn design_file(&self) -> PathBuf {
        let wb = self.repo_root().join("master/workbench/ui.json");
        if wb.is_file() {
            wb
        } else {
            self.catalog.join("ui.json")
        }
    }
    fn shared_catalog(&self) -> PathBuf {
        let shared = self.repo_root().join("master/shared/catalog");
        if shared.is_dir() {
            shared
        } else {
            self.catalog.clone()
        }
    }
}

type Stamp = (u64, Option<SystemTime>);
type Files = BTreeMap<PathBuf, Stamp>;
fn stamp(path: &Path) -> Option<Stamp> {
    let m = path.metadata().ok()?;
    Some((m.len(), m.modified().ok()))
}

fn collect(dir: &Path, files: &mut Files, depth: u8) {
    let Ok(entries) = dir.read_dir() else { return };
    for item in entries.flatten() {
        let name = item.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.')
            || matches!(
                &*name,
                "build" | "vendor" | "target" | "devices" | "data" | "node_modules"
            )
        {
            continue;
        }
        let Ok(m) = item.metadata() else { continue };
        if m.is_symlink() {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        if m.is_dir() && depth > 0 {
            collect(&item.path(), files, depth - 1);
        }
        if m.is_file()
            && matches!(
                name.rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .as_str(),
                "json" | "c" | "h" | "s" | "cpp" | "hpp" | "inc" | "ld" | "sct"
            )
        {
            files.insert(item.path(), (m.len(), m.modified().ok()));
        }
    }
}

#[derive(Default, PartialEq)]
struct Snapshot {
    design: Option<Stamp>,
    template: Option<Stamp>,
    workbench: Option<Stamp>,
    schemas: Files,
    sdo: Option<Stamp>,
    sources: Files,
}
impl Snapshot {
    fn read(p: &Paths, scan_sources: bool, prev_sources: &Files) -> Self {
        let mut s = Self {
            design: stamp(&p.design_file()),
            template: stamp(&p.template()),
            workbench: p.workbench.as_deref().and_then(stamp),
            ..Self::default()
        };
        let shared = p.shared_catalog();
        collect(&shared.join("platforms"), &mut s.schemas, 0);
        for dir in ["mcus", "boards", "actuators", "extensions"] {
            collect(&p.catalog.join(dir), &mut s.schemas, 0);
        }
        let project_options = p.catalog.join("project_options.json");
        if let Some(t) = stamp(&project_options) {
            s.schemas.insert(project_options, t);
        }
        s.sdo = stamp(&shared.join("sdo.json"));
        if scan_sources {
            collect(&p.library, &mut s.sources, 24);
        } else {
            s.sources = prev_sources.clone();
        }
        s
    }
}

#[derive(Default)]
struct Update {
    style: Option<Result<Style, String>>,
    document: Option<Result<Value, String>>,
    schemas: bool,
    sdo: bool,
    sources: bool,
}
#[derive(Default)]
struct Scanner {
    paths: Option<Paths>,
    last: Snapshot,
    pending: Option<Snapshot>,
    deferred: Option<Update>,
}

fn read_design(file: &Path) -> Result<Style, String> {
    if !file.try_exists().map_err(|e| e.to_string())? {
        return Ok(Style::bundled());
    }
    let bytes = fs::read(file).map_err(|e| e.to_string())?;
    Style::parse(serde_json::from_slice(&bytes).map_err(|e| e.to_string())?)
}
impl Scanner {
    #[cfg(test)]
    fn poll(&mut self, p: &Paths) -> Update {
        self.poll_with(p, true)
    }

    fn poll_with(&mut self, p: &Paths, scan_sources: bool) -> Update {
        if let Some(change) = self.deferred.take()
            && self.paths.as_ref() == Some(p)
        {
            return change;
        }
        let initial = self.paths.as_ref() != Some(p);
        let fresh = Snapshot::read(p, initial || scan_sources, &self.last.sources);
        if !initial {
            if fresh == self.last {
                self.pending = None;
                return Update::default();
            }
            if self.pending.as_ref() != Some(&fresh) {
                self.pending = Some(fresh);
                return Update::default();
            }
        }
        let document_changed = (!initial && self.last.workbench != fresh.workbench)
            || (self.last.template != fresh.template && (!initial || p.workbench.is_none()));
        let update = Update {
            style: (initial || self.last.design != fresh.design || document_changed)
                .then(|| read_design(&p.design_file())),
            document: document_changed.then(|| {
                let file = p.workbench.clone().unwrap_or_else(|| p.template());
                crate::ui::workbench::presentation(&file)
            }),
            schemas: !initial && self.last.schemas != fresh.schemas,
            sdo: !initial && self.last.sdo != fresh.sdo,
            sources: !initial && self.last.sources != fresh.sources,
        };
        self.paths = Some(p.clone());
        self.pending = None;
        self.last = fresh;
        update
    }
}

fn update(ctx: &StudioCtx, change: Update) {
    if let Some(doc) = change.document {
        match doc {
            Ok(doc)
                if doc["workspaces"].as_array().is_some_and(|a| {
                    a.iter()
                        .any(|w| w["id"] == ctx.active_workspace.get_untracked())
                }) =>
            {
                ctx.workbench.set(Rc::new(doc));
            }
            Ok(_) => ctx.push_toast("warning", "未切换布局", "新模板缺少当前工作区"),
            Err(e) => ctx.push_toast("warning", "已保留原布局", e),
        }
    }
    if let Some(style) = change.style {
        match style {
            Ok(s) => {
                if ctx.design.get_untracked().as_ref() != &s {
                    ctx.design.set(Rc::new(s));
                }
            }
            Err(e) => ctx.push_toast("warning", "已保留原配色和布局", e),
        }
    }
    if change.schemas || change.sdo || change.sources {
        let notice = if change.sources {
            "源码库已刷新"
        } else if change.sdo && !change.schemas {
            "SDO 已刷新"
        } else if change.schemas && change.sdo {
            "预设模板与 SDO 已刷新"
        } else {
            "预设模板已刷新"
        };
        ctx.call_rtcode(
            "project.mutate",
            json!({"op":"reload_schemas","syncProfiles":false}),
            Some(notice),
        );
        if change.sources {
            ctx.mark_firmware_changed();
        }
    }
}

pub(super) fn bind(ctx: &StudioCtx) {
    let ctx = ctx.clone();
    let scanner = Rc::new(RefCell::new(Some(Scanner::default())));
    let tick_count = Rc::new(std::cell::Cell::new(0u32));
    set_interval(Duration::from_millis(2000), move || {
        if ctx.active_job.get_untracked().is_some() || ctx.pending_edits.get_untracked() > 0 {
            return;
        }
        let Some(p) = Paths::from(&ctx) else { return };
        let Some(mut scan) = scanner.borrow_mut().take() else {
            return;
        };
        let n = tick_count.get().wrapping_add(1);
        tick_count.set(n);
        let scan_sources = ctx.developer_mode.get_untracked() || n.is_multiple_of(4);
        let slot = scanner.clone();
        let c = ctx.clone();
        ctx.spawn_task(async move {
            let result = blocking(move || {
                let change = scan.poll_with(&p, scan_sources);
                (scan, p, change)
            })
            .await;
            if let Ok((scan, path, change)) = result {
                if Paths::from(&c).as_ref() == Some(&path)
                    && c.active_job.get_untracked().is_none()
                    && c.pending_edits.get_untracked() == 0
                {
                    update(&c, change);
                    slot.replace(Some(scan));
                } else {
                    let mut retry = scan;
                    retry.deferred = Some(change);
                    slot.replace(Some(retry));
                }
            } else {
                slot.replace(Some(Scanner::default()));
            }
        });
    });
}

#[test]
fn observes_only_stable_changes_and_keeps_ui_changes_separate() {
    let t = tempfile::tempdir().unwrap();
    let p = Paths {
        catalog: t.path().join("catalog"),
        library: t.path().join("slave"),
        workbench: None,
    };
    fs::create_dir_all(p.catalog.join("extensions")).unwrap();
    fs::create_dir_all(&p.library).unwrap();
    let mut s = Scanner::default();
    assert!(s.poll(&p).style.unwrap().is_ok());
    fs::write(p.catalog.join("ui.json"), "{").unwrap();
    assert!(s.poll(&p).style.is_none());
    assert!(s.poll(&p).style.unwrap().is_err());
    fs::write(
        p.catalog.join("ui.json"),
        r#"{"schema":1,"layout":{"gap":16}}"#,
    )
    .unwrap();
    assert!(s.poll(&p).style.is_none());
    let change = s.poll(&p);
    assert_eq!(change.style.unwrap().unwrap().layout.gap, 16);
    assert!(!change.schemas && !change.sources);
    fs::write(p.catalog.join("extensions/test.json"), "{}").unwrap();
    fs::write(p.library.join("file.c"), "// test").unwrap();
    assert!(!s.poll(&p).schemas);
    let next = s.poll(&p);
    assert!(next.schemas && next.sources && !next.sdo && next.style.is_none());
    assert!(!s.poll(&p).sources);
    fs::write(p.catalog.join("sdo.json"), "{}").unwrap();
    assert!(!s.poll(&p).sdo);
    let sdo_change = s.poll(&p);
    assert!(sdo_change.sdo && !sdo_change.schemas && !sdo_change.sources);
}
