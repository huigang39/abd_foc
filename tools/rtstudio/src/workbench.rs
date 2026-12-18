use nsh_base::dock::{DockAreaLayout, DockLayout, DockNode, DockPlacement, DockRegion};
use nsh_core::geometry::px;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

mod open;
pub mod panels;
pub use open::resolve_selection;
pub(crate) use open::{load_startup_workbench, remember_project};

pub const SCHEMA_RTSTUDIO_V1: &str = "rtstudio-workbench/v1";

#[derive(Clone, Debug)]
pub struct LoadedWorkbench {
    pub doc: Value,
    pub workbench_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub rtlink_profile_path: Option<PathBuf>,
    pub rtscope_profile_path: Option<PathBuf>,
}

fn default_document() -> Value {
    serde_json::from_str(crate::extension::current().template)
        .unwrap_or_else(|_| json!({ "schema": SCHEMA_RTSTUDIO_V1, "workspaces": [] }))
}

/// Refresh presentation only. Loading a layout must never switch the live
/// project, profile or hardware session, even if the file contains new paths.
pub fn presentation(path: &Path) -> Result<Value, String> {
    let doc = assemble_workbench(load_and_resolve_extends(path, 0)?, Some(path.to_owned()), None, None).doc;
    if doc["schema"] != SCHEMA_RTSTUDIO_V1
        || !doc["workspaces"].as_array().is_some_and(|w| !w.is_empty() && w.iter().all(|a| a["id"].is_string())) {
        return Err("工作台缺少有效页面，已保留当前布局".into());
    }
    Ok(doc)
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
        (None, Some(path)) => sibling_rtstudio_for_project(path),
        (None, None) => discover_workspace_rtstudio(),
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
    let stem = rt_shared::project::clean_base_stem(path)?;
    let candidate = path.with_file_name(format!("{stem}.{tool}.json"));
    candidate.is_file().then_some(candidate)
}

pub fn sibling_rtstudio_for_project(project_file: &Path) -> Option<PathBuf> {
    if project_file
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.to_ascii_lowercase().ends_with(".rtstudio.json"))
    {
        return project_file.is_file().then(|| project_file.to_path_buf());
    }
    sibling(project_file, "rtstudio")
}

fn discover_workspace_rtstudio() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    if let Ok(entries) = fs::read_dir(&cwd) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".rtstudio.json"))
            {
                return Some(p);
            }
        }
    }
    let projects_dir = cwd.join("projects");
    if let Ok(entries) = fs::read_dir(&projects_dir) {
        if let Some(first) = entries
            .flatten()
            .filter_map(|entry| {
                let sub = entry.path();
                let stem = sub.file_name()?.to_str()?;
                let wb = sub.join(format!("{stem}.rtstudio.json"));
                wb.is_file().then_some(wb)
            })
            .min()
        {
            return Some(first);
        }
    }
    // The Windows shortcut may keep the base install as the working directory.
    // Use the active build's embedded layout when starting without a project.
    if let Some(updates) = crate::extension::current().updates
        && cwd.join(updates.root_file).is_file()
        && (updates.installed_base)().is_some()
    {
        return None;
    }
    let tpl = cwd.join(crate::extension::current().template_path);
    tpl.is_file().then_some(tpl)
}

fn load_and_resolve_extends(path: &Path, depth: usize) -> Result<Value, String> {
    if depth > 6 {
        return Err("rtstudio.json `extends` 继承层级超过上限".into());
    }
    let bytes = fs::read(path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
    let mut child: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("解析 {} 失败: {e}", path.display()))?;

    let Some(ext_rel) = child
        .get("extends")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Ok(child);
    };

    let parent_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let ext_path = parent_dir.join(ext_rel);
    let installed_template = crate::extension::current()
        .updates
        .and_then(|u| (u.installed_base)())
        .is_some_and(|base| {
            ext_path.ends_with(crate::extension::current().template_path)
                && ext_path.canonicalize().is_ok_and(|p| {
                    base.join(crate::extension::current().template_path)
                        .canonicalize()
                        .is_ok_and(|old| old == p)
                })
        });
    let mut base = if !installed_template && ext_path.exists() {
        load_and_resolve_extends(&ext_path, depth + 1)?
    } else {
        serde_json::from_str(crate::extension::current().template).map_err(|e| e.to_string())?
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
mod tests {
    use super::*;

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
