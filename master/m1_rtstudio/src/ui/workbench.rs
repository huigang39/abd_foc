use nsh_base::dock::{DockAreaLayout, DockLayout, DockNode, DockPlacement, DockRegion};
use nsh_core::geometry::px;
use rt_shared::project::{RTSTUDIO_EXT, is_workbench_file, sibling_tool_file};
use serde_json::{Map, Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

mod open;
pub mod panels;
pub use open::resolve_selection;
pub(crate) use open::{load_startup_workbench, remember_project};

pub const SCHEMA_RTSTUDIO_V1: &str = "rtstudio-workbench/v1";
pub const SCHEMA_VERSION: u64 = 1;

#[derive(Clone, Debug)]
pub struct LoadedWorkbench {
    pub doc: Value,
    pub workbench_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub rtlink_profile_path: Option<PathBuf>,
    pub rtscope_profile_path: Option<PathBuf>,
}

const REGISTERED_PAGE_ACTIONS: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "read_sdo",
        "rtlink",
        "sdo.read",
        Some("$link/capabilities/canSdoRead"),
    ),
    (
        "write_sdo",
        "rtlink",
        "sdo.write",
        Some("$link/capabilities/canSdoWrite"),
    ),
    (
        "save_sdo",
        "rtlink",
        "sdo.save",
        Some("$link/capabilities/canSdoSave"),
    ),
    (
        "read_pdo",
        "rtlink",
        "pdo.read",
        Some("$link/capabilities/canPdoRead"),
    ),
    (
        "write_pdo",
        "rtlink",
        "pdo.write",
        Some("$link/capabilities/canPdoWrite"),
    ),
    ("connect_device", "rtlink", "device.connect", None),
    ("disconnect_device", "rtlink", "device.disconnect", None),
    ("query_device", "rtlink", "device.query", None),
    (
        "transfer_update",
        "rtlink",
        "update.transfer",
        Some("$link/capabilities/canUpdateTransfer"),
    ),
    ("open_project", "rtcode", "project.open", None),
    ("build_project", "rtcode", "project.build", None),
    ("configure_scope", "rtscope", "scope.configure", None),
    ("read_scope", "rtscope", "scope.read", None),
];

pub fn lookup_registered_action(
    name: &str,
) -> Option<(&'static str, &'static str, Option<&'static str>)> {
    REGISTERED_PAGE_ACTIONS
        .iter()
        .find(|(action, _, _, _)| *action == name)
        .map(|(_, service, method, capability)| (*service, *method, *capability))
}

fn embedded_page(rel: &str) -> Option<&'static str> {
    let normalized = rel.replace('\\', "/");
    crate::ui::extension::current()
        .template_pages
        .iter()
        .find(|(path, _)| *path == normalized)
        .map(|(_, text)| *text)
}

fn load_page_file(rel: &str, base_dir: Option<&Path>) -> Result<Value, String> {
    if rel.is_empty() || rel.contains("..") || Path::new(rel).is_absolute() {
        return Err(format!("无效的工作台页面路径: {rel}"));
    }
    let raw = if let Some(dir) = base_dir {
        let disk = dir.join(rel);
        if disk.is_file() {
            fs::read_to_string(&disk)
                .map_err(|e| format!("读取页面 {} 失败: {e}", disk.display()))?
        } else if let Some(text) = embedded_page(rel) {
            text.to_owned()
        } else {
            return Err(format!("找不到工作台页面文件: {}", disk.display()));
        }
    } else if let Some(text) = embedded_page(rel) {
        text.to_owned()
    } else {
        return Err(format!("找不到内嵌工作台页面: {rel}"));
    };
    serde_json::from_str(&raw).map_err(|e| format!("解析工作台页面 {rel} 失败: {e}"))
}

fn resolve_file_refs(
    value: &mut Value,
    base_dir: Option<&Path>,
    file_depth: usize,
) -> Result<(), String> {
    if file_depth > 8 {
        return Err("工作台页面引用嵌套层数超过上限".into());
    }
    match value {
        Value::Object(map) => {
            if let Some(rel) = map.get("file").and_then(Value::as_str).map(str::to_owned) {
                let mut loaded = load_page_file(&rel, base_dir)?;
                resolve_file_refs(&mut loaded, base_dir, file_depth + 1)?;
                let mut overrides = Map::new();
                for (k, v) in std::mem::take(map) {
                    if k != "file" {
                        overrides.insert(k, v);
                    }
                }
                if !overrides.is_empty() {
                    deep_merge_json(&mut loaded, &Value::Object(overrides));
                }
                *value = loaded;
                return Ok(());
            }
            for (_, v) in map.iter_mut() {
                resolve_file_refs(v, base_dir, file_depth)?;
            }
        }
        Value::Array(items) => {
            for item in items.iter_mut() {
                resolve_file_refs(item, base_dir, file_depth)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn compile_declarative_page(page_id: &str, title: &str, page_doc: &Value) -> Result<Value, String> {
    let layout = page_doc["layout"].as_str().unwrap_or("column");
    if !matches!(layout, "column" | "row") {
        return Err(format!("页面 {page_id} 的布局无效: {layout}"));
    }
    let controls = page_doc["controls"]
        .as_array()
        .ok_or_else(|| format!("页面 {page_id} 缺少 controls 定义"))?;
    let mut blocks = Vec::new();
    for ctrl in controls {
        let kind = ctrl["type"].as_str().unwrap_or("");
        let label = ctrl["label"].as_str().unwrap_or("");
        match kind {
            "value" => {
                let binding = ctrl["binding"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("页面 {page_id} 的 value 控件缺少 binding"))?;
                let path = if binding.starts_with('$') || binding.starts_with('/') {
                    binding.to_owned()
                } else {
                    format!("$sdo/{binding}")
                };
                blocks.push(json!({
                    "kind": "field",
                    "label": label,
                    "control": "text",
                    "readOnly": true,
                    "path": path
                }));
            }
            "button" => {
                let action = ctrl["action"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("页面 {page_id} 的 button 控件缺少 action"))?;
                let (service, method, capability) = lookup_registered_action(action)
                    .ok_or_else(|| format!("页面 {page_id} 引用了未注册的动作: {action}"))?;
                let mut block = json!({
                    "kind": "field",
                    "label": label,
                    "control": "button",
                    "action": {
                        "kind": "invoke",
                        "service": service,
                        "method": method,
                        "params": ctrl.get("params").cloned().unwrap_or_else(|| json!({}))
                    }
                });
                if let Some(cap) = capability {
                    block["disabledWhen"] = json!({"path": cap, "eq": false});
                }
                blocks.push(block);
            }
            other => return Err(format!("页面 {page_id} 不支持的控件类型: {other}")),
        }
    }
    Ok(json!({
        "id": page_id,
        "title": title,
        "layout": layout,
        "blocks": [{
            "kind": "card",
            "title": title,
            "blocks": blocks
        }]
    }))
}

fn validate_and_normalize_workbench(
    doc: &mut Value,
    base_dir: Option<&Path>,
) -> Result<(), String> {
    if let Some(version) = doc.get("schemaVersion").and_then(Value::as_u64)
        && version != SCHEMA_VERSION
    {
        return Err(format!("不支持的工作台版本: schemaVersion={version}"));
    }
    if let Some(topbar) = doc.get_mut("topbar") {
        resolve_file_refs(topbar, base_dir, 0)?;
    }
    if let Some(workspaces) = doc.get_mut("workspaces") {
        resolve_file_refs(workspaces, base_dir, 0)?;
    }
    if !doc["workspaces"].is_array()
        && let Some(pages_arr) = doc.get("pages").and_then(Value::as_array).cloned()
    {
        if pages_arr.is_empty() {
            return Err("工作台 pages 列表不能为空".into());
        }
        let mut compiled_pages = Vec::new();
        let mut group_items = Vec::new();
        for entry in &pages_arr {
            let pid = entry["id"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("工作台页面条目缺少 id")?;
            let title = entry["title"].as_str().unwrap_or(pid);
            let file = entry["file"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("工作台页面 {pid} 缺少 file 路径"))?;
            let page_doc = load_page_file(file, base_dir)?;
            compiled_pages.push(compile_declarative_page(pid, title, &page_doc)?);
            group_items.push(json!({"id": pid, "title": title}));
        }
        let default_page = pages_arr[0]["id"].as_str().unwrap_or("main");
        doc["schema"] = json!(SCHEMA_RTSTUDIO_V1);
        doc["workspaces"] = json!([{
            "id": "workbench",
            "title": doc["title"].as_str().unwrap_or("工作台"),
            "kind": "sidebar_pages",
            "defaultPage": default_page,
            "groups": [{"title": "", "items": group_items}],
            "pages": compiled_pages
        }]);
    }
    Ok(())
}

fn default_document() -> Value {
    let mut doc: Value = serde_json::from_str(crate::ui::extension::current().template)
        .unwrap_or_else(
            |_| json!({ "schema": SCHEMA_RTSTUDIO_V1, "schemaVersion": 1, "workspaces": [] }),
        );
    let _ = validate_and_normalize_workbench(&mut doc, None);
    doc
}

pub fn workbench_load(path: &Path) -> Result<LoadedWorkbench, String> {
    let doc = load_and_resolve_extends(path, 0)?;
    if !doc["workspaces"]
        .as_array()
        .is_some_and(|w| !w.is_empty() && w.iter().all(|a| a["id"].is_string()))
    {
        return Err("工作台缺少有效页面".into());
    }
    Ok(assemble_workbench(doc, Some(path.to_owned()), None, None))
}

pub fn presentation(path: &Path) -> Result<Value, String> {
    let loaded = workbench_load(path)?;
    if loaded.doc["schema"] != SCHEMA_RTSTUDIO_V1 {
        return Err("工作台 schema 无效, 已保留当前布局".into());
    }
    Ok(loaded.doc)
}

pub(crate) fn empty_workbench() -> LoadedWorkbench {
    assemble_workbench(default_document(), None, None, None)
}

pub fn load_workbench(
    explicit_workbench: Option<&Path>,
    explicit_project: Option<&Path>,
    explicit_profile: Option<&Path>,
) -> LoadedWorkbench {
    let candidate = match (explicit_workbench, explicit_project) {
        (Some(path), _) => Some(path.to_owned()),
        (None, Some(path)) => sibling_workbench_for_project(path),
        (None, None) => discover_workspace_workbench(),
    };
    let (doc, path) = candidate
        .and_then(|path| {
            load_and_resolve_extends(&path, 0)
                .ok()
                .map(|doc| (doc, Some(path)))
        })
        .unwrap_or_else(|| (default_document(), None));
    assemble_workbench(doc, path, explicit_project, explicit_profile)
}

fn assemble_workbench(
    mut doc: Value,
    wb_path: Option<PathBuf>,
    explicit_project: Option<&Path>,
    explicit_profile: Option<&Path>,
) -> LoadedWorkbench {
    if doc.get("overrides").is_some_and(Value::is_object) {
        let ov = doc["overrides"].clone();
        deep_merge_json(&mut doc, &ov);
    }

    let resolve_rel = |key: &str| -> Option<PathBuf> {
        let rel = doc
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())?;
        let path = wb_path
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or_else(|| Path::new("."))
            .join(rel);
        path.is_file().then_some(path)
    };

    let project_path = explicit_project
        .map(PathBuf::from)
        .or_else(|| resolve_rel("project"))
        .or_else(|| sibling(wb_path.as_deref()?, "rtcode"));
    let rtlink_profile_path = explicit_profile
        .map(PathBuf::from)
        .or_else(|| resolve_rel("rtlinkProfile"))
        .or_else(|| sibling(project_path.as_deref()?, "rtlink"));
    let rtscope_profile_path =
        resolve_rel("rtscopeProfile").or_else(|| sibling(project_path.as_deref()?, "rtscope"));

    LoadedWorkbench {
        doc,
        workbench_path: wb_path,
        project_path,
        rtlink_profile_path,
        rtscope_profile_path,
    }
}

fn sibling(path: &Path, tool: &str) -> Option<PathBuf> {
    sibling_tool_file(path, tool)
}

pub fn sibling_workbench_for_project(project_file: &Path) -> Option<PathBuf> {
    if is_workbench_file(project_file) {
        return project_file.is_file().then(|| project_file.to_path_buf());
    }
    sibling(project_file, "rtstudio")
}

fn discover_workspace_workbench() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    if let Ok(entries) = fs::read_dir(&cwd) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(RTSTUDIO_EXT))
            {
                return Some(p);
            }
        }
    }
    let projects_dir = cwd.join("projects");
    if let Ok(entries) = fs::read_dir(&projects_dir)
        && let Some(first) = entries
            .flatten()
            .filter_map(|entry| {
                let sub = entry.path();
                let stem = sub.file_name()?.to_str()?;
                let wb = sub.join(format!("{stem}{RTSTUDIO_EXT}"));
                wb.is_file().then_some(wb)
            })
            .min()
    {
        return Some(first);
    }
    if let Some(updates) = crate::ui::extension::current().updates
        && cwd.join(updates.root_file).is_file()
        && (updates.installed_base)().is_some()
    {
        return None;
    }
    let tpl = cwd.join(crate::ui::extension::current().template_path);
    tpl.is_file().then_some(tpl)
}

fn load_and_resolve_extends(path: &Path, depth: usize) -> Result<Value, String> {
    if depth > 6 {
        return Err("rtstudio.json `extends` 继承层级超过上限".into());
    }
    let bytes = fs::read(path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
    let mut child: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("解析 {} 失败: {e}", path.display()))?;
    let parent_dir = path.parent().unwrap_or_else(|| Path::new("."));
    validate_and_normalize_workbench(&mut child, Some(parent_dir))?;

    let Some(ext_rel) = child
        .get("extends")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Ok(child);
    };

    let ext_path = parent_dir.join(ext_rel);
    let installed_template = crate::ui::extension::current()
        .updates
        .and_then(|u| (u.installed_base)())
        .is_some_and(|base| {
            ext_path.ends_with(crate::ui::extension::current().template_path)
                && ext_path.canonicalize().is_ok_and(|p| {
                    base.join(crate::ui::extension::current().template_path)
                        .canonicalize()
                        .is_ok_and(|old| old == p)
                })
        });
    let mut base = if !installed_template && ext_path.exists() {
        load_and_resolve_extends(&ext_path, depth + 1)?
    } else {
        default_document()
    };

    if let Some(parent_patch) = base.as_object_mut().and_then(|obj| obj.remove("overrides"))
        && parent_patch.is_object()
    {
        deep_merge_json(&mut base, &parent_patch);
    }
    if let Some(fields) = child.as_object_mut() {
        fields.remove("extends");
    }
    deep_merge_json(&mut base, &child);
    Ok(base)
}

pub fn deep_merge_json(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b_map), Value::Object(p_map)) => {
            for (k, p_val) in p_map {
                if let Some(b_val) = b_map.get_mut(k) {
                    deep_merge_json(b_val, p_val);
                } else {
                    b_map.insert(k.clone(), p_val.clone());
                }
            }
        }
        (Value::Array(b_arr), Value::Array(p_arr))
            if !p_arr.is_empty()
                && b_arr
                    .iter()
                    .all(|x| x.get("id").and_then(Value::as_str).is_some())
                && p_arr
                    .iter()
                    .all(|x| x.get("id").and_then(Value::as_str).is_some()) =>
        {
            for p_item in p_arr {
                let pid = p_item["id"].as_str().unwrap_or("");
                if let Some(existing) = b_arr.iter_mut().find(|x| x["id"].as_str() == Some(pid)) {
                    deep_merge_json(existing, p_item);
                } else {
                    b_arr.push(p_item.clone());
                }
            }
        }
        (b_slot, p_val) => {
            *b_slot = p_val.clone();
        }
    }
}

pub fn build_dock_layout_from_json(spec: &Value) -> DockAreaLayout {
    let center = parse_dock_node(&spec["center"]);
    let mut area = DockAreaLayout::new(center);

    for (key, placement) in [
        ("left", DockPlacement::Left),
        ("right", DockPlacement::Right),
        ("bottom", DockPlacement::Bottom),
    ] {
        if let Some(reg_spec) = spec.get(key).filter(|v| v.is_object()) {
            let root_node = reg_spec.get("root").unwrap_or(reg_spec);
            let mut region = DockRegion::new(parse_dock_node(root_node));
            if let Some(sz) = reg_spec["size"].as_f64() {
                region.size = Some(px(sz as f32));
            }
            region.open = Some(reg_spec["open"].as_bool().unwrap_or(true));
            area = area.with_dock(placement, region);
        }
    }
    area.normalized()
}

fn parse_dock_node(node: &Value) -> DockNode {
    parse_dock_layout_builder(node).into()
}

fn parse_dock_layout_builder(node: &Value) -> DockLayout {
    match node["kind"].as_str().unwrap_or("tabs") {
        "h_split" => {
            let mut layout = DockLayout::h_split();
            if let Some(children) = node["children"].as_array() {
                let any_sized = children.iter().any(|c| c["size"].as_f64().is_some());
                for ch in children {
                    let sub = ch.get("node").unwrap_or(ch);
                    let sz = ch["size"]
                        .as_f64()
                        .map(|s| px(s as f32))
                        .or_else(|| any_sized.then(|| px(400.0)));
                    layout = layout.child(parse_dock_layout_builder(sub), sz);
                }
            }
            layout
        }
        "v_split" => {
            let mut layout = DockLayout::v_split();
            if let Some(children) = node["children"].as_array() {
                let any_sized = children.iter().any(|c| c["size"].as_f64().is_some());
                for ch in children {
                    let sub = ch.get("node").unwrap_or(ch);
                    let sz = ch["size"]
                        .as_f64()
                        .map(|s| px(s as f32))
                        .or_else(|| any_sized.then(|| px(400.0)));
                    layout = layout.child(parse_dock_layout_builder(sub), sz);
                }
            }
            layout
        }
        _ => {
            let mut tabs = DockLayout::tabs();
            if let Some(arr) = node["panels"].as_array() {
                for p in arr.iter().filter_map(Value::as_str) {
                    tabs = tabs.panel(p.to_owned());
                }
            }
            tabs
        }
    }
}

#[cfg(test)]
pub(crate) fn load_repo_workbench() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../workbench/workbench.rtstudio.json");
    workbench_load(&path)
        .expect("load master/workbench/workbench.rtstudio.json")
        .doc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workbench_load_resolves_pages_validates_actions_and_rejects_bad_versions() {
        let dir = tempfile::tempdir().unwrap();
        let pages = dir.path().join("pages");
        fs::create_dir_all(&pages).unwrap();
        fs::write(
            pages.join("tuning.json"),
            json!({
                "layout": "column",
                "controls": [
                    {"type": "value", "label": "电阻", "binding": "actuator.resistanceOhm"},
                    {"type": "button", "label": "读取参数", "action": "read_sdo"},
                    {"type": "button", "label": "保存参数", "action": "save_sdo"}
                ]
            })
            .to_string(),
        )
        .unwrap();
        let wb = dir.path().join("demo.rtstudio.json");
        fs::write(
            &wb,
            json!({
                "schemaVersion": 1,
                "pages": [{"id": "tuning", "title": "调参", "file": "pages/tuning.json"}]
            })
            .to_string(),
        )
        .unwrap();
        let loaded = workbench_load(&wb).unwrap();
        let page = &loaded.doc["workspaces"][0]["pages"][0];
        assert_eq!(page["id"], "tuning");
        let blocks = page["blocks"][0]["blocks"].as_array().unwrap();
        assert_eq!(blocks[0]["path"], "$sdo/actuator.resistanceOhm");
        assert_eq!(blocks[1]["action"]["method"], "sdo.read");
        assert_eq!(blocks[2]["action"]["method"], "sdo.save");
        assert_eq!(
            blocks[2]["disabledWhen"]["path"],
            "$link/capabilities/canSdoSave"
        );

        fs::write(
            &wb,
            json!({"schemaVersion": 99, "pages": [{"id": "tuning", "title": "调参", "file": "pages/tuning.json"}]}).to_string(),
        )
        .unwrap();
        assert!(workbench_load(&wb).is_err());

        fs::write(
            pages.join("bad.json"),
            json!({"layout": "column", "controls": [{"type": "button", "label": "未知", "action": "unknown_action"}]}).to_string(),
        )
        .unwrap();
        fs::write(
            &wb,
            json!({"schemaVersion": 1, "pages": [{"id": "bad", "title": "坏页", "file": "pages/bad.json"}]}).to_string(),
        )
        .unwrap();
        assert!(workbench_load(&wb).is_err());
    }

    #[test]
    fn project_overrides_apply_after_inherited_panels_and_preserve_siblings() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, doc: Value| {
            let path = dir.path().join(name);
            fs::write(&path, doc.to_string()).unwrap();
            path
        };
        write(
            "base.json",
            json!({
                "workspaces":[{"id":"custom","panels":[
                    {"id":"measure","title":"Original","settings":{"gain":2}},
                    {"id":"report","title":"Report"}
                ]}]
            }),
        );
        write(
            "family.json",
            json!({
                "extends":"base.json",
                "overrides":{"workspaces":[{"id":"custom","panels":[
                    {"id":"measure","title":"Family","settings":{"scale":3}}
                ]}]}
            }),
        );
        let path = write(
            "demo.rtstudio.json",
            json!({
                "extends":"family.json",
                "workspaces":[{"id":"custom","panels":[{"id":"measure","title":"Project"}]}],
                "overrides":{"workspaces":[{"id":"custom","panels":[
                    {"id":"measure","settings":{"gain":5}},
                    {"id":"new","title":"Extra"}
                ]}]}
            }),
        );
        let loaded = load_workbench(Some(&path), None, None);
        let panels = &loaded.doc["workspaces"][0]["panels"];
        assert_eq!(panels[0]["title"], "Project");
        assert_eq!(panels[0]["settings"], json!({"gain":5,"scale":3}));
        assert_eq!(panels[1]["title"], "Report");
        assert_eq!(panels[2]["title"], "Extra");
    }

    #[test]
    fn template_inheritance_merges_by_id_and_builds_dock_layout() {
        let mut base = json!({
            "schema": SCHEMA_RTSTUDIO_V1,
            "workspaces": [
                {
                    "id": "operate",
                    "title": "Base",
                    "kind": "dock_area",
                    "panels": [
                        { "id": "p1", "title": "One" },
                        { "id": "p2", "title": "Two" }
                    ]
                }
            ]
        });
        let patch = json!({
            "workspaces": [
                {
                    "id": "operate",
                    "panels": [
                        { "id": "p2", "title": "Two Custom" },
                        { "id": "p3", "title": "Three" }
                    ]
                }
            ]
        });
        deep_merge_json(&mut base, &patch);
        let panels = base["workspaces"][0]["panels"].as_array().unwrap();
        assert_eq!(panels.len(), 3);
        assert_eq!(panels[0]["title"], "One");
        assert_eq!(panels[1]["title"], "Two Custom");
        assert_eq!(panels[2]["title"], "Three");

        let dock_spec = json!({
            "left": { "size": 280, "root": { "kind": "tabs", "panels": ["p1"] } },
            "center": { "kind": "tabs", "panels": ["p2", "p3"] }
        });
        let built = build_dock_layout_from_json(&dock_spec);
        assert!(built.left.is_some());
    }
}
