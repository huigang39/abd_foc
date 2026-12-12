use nsh_base::dock::{DockAreaLayout, DockLayout, DockNode, DockPlacement, DockRegion};
use nsh_core::geometry::px;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const SCHEMA_RTSTUDIO_V1: &str = "rtstudio-workbench/v1";

const EMBEDDED_DEFAULT_TEMPLATE: &str =
    include_str!("../../../configuration/templates/joint-module.rtstudio.json");

#[derive(Clone, Debug)]
pub struct LoadedWorkbench {
    pub doc: Value,
    pub workbench_path: Option<PathBuf>,
    pub project_path: Option<PathBuf>,
    pub rtlink_profile_path: Option<PathBuf>,
    pub rtscope_profile_path: Option<PathBuf>,
}

/// Discovers and loads `<NAME>.rtstudio.json` (with recursive `extends` template inheritance
/// and per-project `overrides` deep-merging).
pub fn load_workbench(
    explicit_workbench: Option<&Path>,
    explicit_project: Option<&Path>,
    explicit_profile: Option<&Path>,
) -> LoadedWorkbench {
    let candidate_wb = explicit_workbench
        .map(PathBuf::from)
        .or_else(|| explicit_project.and_then(sibling_rtstudio_for_project))
        .or_else(discover_workspace_rtstudio);

    let (mut doc, wb_dir, wb_path) = if let Some(ref p) = candidate_wb
        && let Ok(loaded) = load_and_resolve_extends(p, 0)
    {
        let dir = p.parent().map(PathBuf::from);
        (loaded, dir, Some(p.clone()))
    } else {
        let fallback: Value = serde_json::from_str(EMBEDDED_DEFAULT_TEMPLATE)
            .unwrap_or_else(|_| json!({ "schema": SCHEMA_RTSTUDIO_V1, "workspaces": [] }));
        (fallback, std::env::current_dir().ok(), None)
    };

    if doc.get("overrides").is_some_and(Value::is_object) {
        let ov = doc["overrides"].clone();
        deep_merge_json(&mut doc, &ov);
    }

    let resolve_rel = |key: &str| -> Option<PathBuf> {
        let rel = doc.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())?;
        let p = Path::new(rel);
        if p.is_absolute() {
            p.exists().then(|| p.to_path_buf())
        } else if let Some(ref base) = wb_dir {
            let joined = base.join(p);
            joined.exists().then_some(joined)
        } else {
            None
        }
    };

    let project_path = explicit_project
        .map(PathBuf::from)
        .or_else(|| resolve_rel("project"))
        .or_else(|| {
            wb_path.as_ref().and_then(|wb| {
                let stem = clean_base_stem(wb)?;
                let dir = wb.parent()?;
                let rtcode_p = dir.join(format!("{stem}.rtcode.json"));
                if rtcode_p.exists() {
                    Some(rtcode_p)
                } else {
                    let legacy_p = dir.join(format!("{stem}.json"));
                    legacy_p.exists().then_some(legacy_p)
                }
            })
        });
    let rtlink_profile_path = explicit_profile
        .map(PathBuf::from)
        .or_else(|| resolve_rel("rtlinkProfile"))
        .or_else(|| {
            project_path.as_ref().and_then(|proj| {
                let stem = clean_base_stem(proj)?;
                let p = proj.parent()?.join(format!("{stem}.rtlink.json"));
                p.exists().then_some(p)
            })
        });
    let rtscope_profile_path = resolve_rel("rtscopeProfile").or_else(|| {
        project_path.as_ref().and_then(|proj| {
            let stem = clean_base_stem(proj)?;
            let p = proj.parent()?.join(format!("{stem}.rtscope.json"));
            p.exists().then_some(p)
        })
    });

    LoadedWorkbench {
        doc,
        workbench_path: wb_path,
        project_path,
        rtlink_profile_path,
        rtscope_profile_path,
    }
}

pub fn clean_base_stem(path: &Path) -> Option<&str> {
    let fname = path.file_name()?.to_str()?;
    for suffix in [
        ".rtcode.json",
        ".rtstudio.json",
        ".rtlink.json",
        ".rtscope.json",
        ".json",
    ] {
        if let Some(s) = fname.strip_suffix(suffix)
            && !s.is_empty()
        {
            return Some(s);
        }
    }
    path.file_stem()?.to_str()
}

pub fn sibling_rtstudio_for_project(project_file: &Path) -> Option<PathBuf> {
    if project_file
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".rtstudio.json"))
    {
        return project_file.exists().then(|| project_file.to_path_buf());
    }
    let stem = clean_base_stem(project_file)?;
    let dir = project_file.parent()?;
    let candidate = dir.join(format!("{stem}.rtstudio.json"));
    candidate.exists().then_some(candidate)
}

fn discover_workspace_rtstudio() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    // 1. Direct *.rtstudio.json in current directory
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
    // 2. Active workspace project inside projects/*/*.rtstudio.json
    let projects_dir = cwd.join("projects");
    if let Ok(entries) = fs::read_dir(&projects_dir) {
        let mut found: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            let sub = entry.path();
            if sub.is_dir()
                && let Some(stem) = sub.file_name().and_then(|n| n.to_str())
            {
                let wb = sub.join(format!("{stem}.rtstudio.json"));
                if wb.exists() {
                    found.push(wb);
                }
            }
        }
        found.sort();
        if let Some(first) = found.into_iter().next() {
            return Some(first);
        }
    }
    // 3. Direct repository template
    let tpl = cwd.join("configuration/templates/joint-module.rtstudio.json");
    tpl.exists().then_some(tpl)
}

fn load_and_resolve_extends(path: &Path, depth: usize) -> Result<Value, String> {
    if depth > 6 {
        return Err("rtstudio.json `extends` 继承层级超过上限".into());
    }
    let bytes = fs::read(path).map_err(|e| format!("读取 {} 失败: {e}", path.display()))?;
    let child: Value =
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
    let mut base = if ext_path.exists() {
        load_and_resolve_extends(&ext_path, depth + 1)?
    } else {
        serde_json::from_str(EMBEDDED_DEFAULT_TEMPLATE).map_err(|e| e.to_string())?
    };

    deep_merge_json(&mut base, &child);
    Ok(base)
}

/// Deep-merges `patch` onto `base`:
/// - Objects merge recursively key-by-key (skipping `"extends"` and empty `"overrides"`).
/// - Arrays of objects that all carry string `"id"` keys merge item-by-item by `"id"` (and append new ids),
///   so a project `.rtstudio.json` can override a single workspace, page, panel, or preset cleanly!
/// - Other arrays/scalars replace `base`.
pub fn deep_merge_json(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(b_map), Value::Object(p_map)) => {
            for (k, p_val) in p_map {
                if k == "extends" || k == "overrides" {
                    continue;
                }
                if let Some(b_val) = b_map.get_mut(k) {
                    deep_merge_json(b_val, p_val);
                } else {
                    b_map.insert(k.clone(), p_val.clone());
                }
            }
        }
        (Value::Array(b_arr), Value::Array(p_arr))
            if !p_arr.is_empty()
                && b_arr.iter().all(|x| x.get("id").and_then(Value::as_str).is_some())
                && p_arr.iter().all(|x| x.get("id").and_then(Value::as_str).is_some()) =>
        {
            for p_item in p_arr {
                let pid = p_item["id"].as_str().unwrap_or("");
                if let Some(existing) = b_arr
                    .iter_mut()
                    .find(|x| x["id"].as_str() == Some(pid))
                {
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

/// Parses a declarative JSON Dock layout spec from `.rtstudio.json` into a `DockAreaLayout`.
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
