use super::*;

fn destinations(doc: &Value, developer_mode: bool) -> Vec<Value> {
    let mut items = vec![];
    for ws in doc["workspaces"].as_array().into_iter().flatten() {
        if !developer_mode && ws["developerOnly"] == true {
            continue;
        }
        for group in ["workspaces", "pages", "panels", "presets"] {
            let list = if group == "workspaces" {
                std::slice::from_ref(ws)
            } else {
                ws[group].as_array().map(Vec::as_slice).unwrap_or_default()
            };
            for item in list {
                items.push(json!({"group":group,"workspace":ws["id"],"id":item["id"],"title":item["title"]}));
            }
        }
    }
    items
}

fn include_shared_panels(items: &mut Vec<Value>, doc: &Value, workspace: &str) {
    if !items
        .iter()
        .any(|item| item["group"] == "workspaces" && item["id"] == workspace)
    {
        return;
    }
    let Some(spec) = doc["workspaces"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|item| item["id"] == workspace && !item["panels"].is_array())
    else {
        return;
    };
    for panel in crate::ui::workbench::panels::workspace_panels(spec)
        .iter()
        .chain(crate::ui::workbench::panels::shared_dock_panels(doc))
    {
        if !items
            .iter()
            .any(|item| item["workspace"] == workspace && item["id"] == panel["id"])
        {
            items.push(json!({"workspace": workspace,"group":"panels","id":panel["id"],"title":panel["title"]}));
        }
    }
}

fn include_open_panels(
    items: &mut Vec<Value>,
    ws: &str,
    specs: &[Value],
    panels: Vec<String>,
    scope: &crate::ui::state::ScopeSampleBuffer,
    link: &Value,
) {
    for id in panels {
        if items.iter().any(|v| v["workspace"] == ws && v["id"] == id) {
            continue;
        }
        let Some(title) = crate::ui::workbench::panels::dynamic_title(specs, &id, scope, link)
        else {
            continue;
        };
        items.push(json!({"workspace":ws,"group":"panels","id":id,"title":title}));
    }
}

fn live_destinations(ctx: &StudioCtx) -> Vec<Value> {
    let doc = ctx.workbench.get_untracked();
    let dev_mode = ctx.developer_mode.get_untracked();
    let mut items = destinations(&doc, dev_mode);
    for (ws, layout) in ctx.dock_layouts.get_untracked().iter() {
        if !ctx.workspace_allowed(ws) {
            continue;
        }
        let specs = doc["workspaces"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|spec| spec["id"] == *ws)
            .map(|spec| crate::ui::workbench::panels::dock_panels(&doc, spec))
            .unwrap_or_default();
        let open_ids = collect_layout_panels(layout);
        for id in &open_ids {
            if !items
                .iter()
                .any(|v| v["workspace"] == *ws && v["id"] == *id)
                && let Some(title) = ctx.history_scope_title(id)
            {
                items.push(json!({"workspace":ws,"group":"panels","id":id,"title":title}));
            }
        }
        include_open_panels(
            &mut items,
            ws,
            &specs,
            open_ids,
            &ctx.scope_buf.borrow(),
            &ctx.link_fast.get_untracked(),
        );
    }
    items
}

pub(super) fn list(ctx: &StudioCtx, group: &str) -> Result<Value, String> {
    let items = match group {
        "projects" => ctx.code_state.get_untracked()["presets"]["workspaceProjects"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|p| json!({"id":p["value"],"title":p["note"],"path":p["path"]}))
            .collect(),
        "channels" => {
            let b = ctx.scope_buf.borrow();
            let frame = ctx.scope_frame.get_untracked();
            let defs = if b.channel_defs.is_empty() {
                frame["channelChips"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or_default()
            } else {
                &b.channel_defs
            };
            let mut items = defs
                .iter()
                .map(|d| json!({"id":d["id"],"title":d["label"],"unit":d["unit"]}))
                .collect::<Vec<_>>();
            for id in &b.channels {
                if !items.iter().any(|c| c["id"] == *id) {
                    items.push(json!({"id":id}));
                }
            }
            items
        }
        "views" | "workspaces" | "pages" | "panels" | "presets" => live_destinations(ctx)
            .into_iter()
            .filter(|v| group == "views" || v["group"] == group)
            .collect(),
        _ => {
            return Err(format!(
                "未知列表 {group}, 运行 rtstudio help list 查看选项"
            ));
        }
    };
    Ok(json!({"items":items,"group":group}))
}

fn resolve(
    items: &[Value],
    group: &str,
    query: &str,
    workspace: Option<&str>,
) -> Result<Value, String> {
    if query.is_empty() {
        return Err("缺少页面或面板名称".into());
    }
    let options = items.iter().filter(|it| {
        (group == "views" || it["group"] == group)
            && workspace.is_none_or(|ws| it["workspace"] == ws)
    });
    if let Some(item) = options.clone().find(|v| v["id"] == query) {
        return Ok(item.clone());
    }
    let mut matches = options.filter(|v| {
        v["title"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case(query))
            || v["id"]
                .as_str()
                .is_some_and(|s| s.trim_start_matches("op::").eq_ignore_ascii_case(query))
    });
    match (matches.next(), matches.next()) {
        (Some(item), None) => Ok(item.clone()),
        (None, _) => Err(format!(
            "找不到 {query}, 运行 rtstudio list 查看可用页面和面板"
        )),
        _ => Err(format!("有多个同名项目 {query}, 请指定完整 ID")),
    }
}

pub(super) fn navigate(ctx: &StudioCtx, cmd: &Value) -> Result<Value, String> {
    let ws = cmd["workspace"].as_str();
    let (group, target) = if let Some(page) = cmd["page"].as_str() {
        ("pages", page)
    } else if let Some(panel) = cmd["panel"].as_str() {
        ("panels", panel)
    } else if let Some(preset) = cmd["preset"].as_str() {
        ("presets", preset)
    } else if let Some(id) = cmd["target"].as_str() {
        ("views", id)
    } else {
        ("workspaces", ws.ok_or("请指定工作区, 页面或面板")?)
    };
    let mut items = live_destinations(ctx);
    if matches!(group, "panels" | "views")
        && let Some(workspace) = ws
    {
        include_shared_panels(&mut items, &ctx.workbench.get_untracked(), workspace);
    }
    if matches!(group, "panels" | "views")
        && !items
            .iter()
            .any(|item| item["id"] == target && ws.is_none_or(|id| item["workspace"] == id))
        && let Some((base, index)) = target.rsplit_once(':')
        && index.parse::<usize>().is_ok_and(|n| (2..=32).contains(&n))
    {
        let doc = ctx.workbench.get_untracked();
        if let Some(owner) = crate::ui::workbench::panels::workspace_of(&doc, target)
            && let Some(panel) = items.iter().find(|v| {
                v["workspace"] == ws.unwrap_or(owner) && v["group"] == "panels" && v["id"] == base
            })
        {
            let mut generated = panel.clone();
            generated["id"] = target.into();
            generated["title"] = format!("示波器 {index}").into();
            items.push(generated);
        }
    }
    let dest = resolve(&items, group, target, ws)?;
    let workspace = dest["workspace"].as_str().ok_or("工作区未设置 ID")?;
    let id = dest["id"].as_str().ok_or("目标未设置 ID")?;
    match dest["group"].as_str() {
        Some("panels") => ctx.focus_or_open_dock_panel(Some(workspace), id),
        Some("pages") => ctx.navigate_page(Some(workspace), id),
        Some("presets") => {
            ctx.active_workspace.set(workspace.into());
            ctx.apply_dock_preset(workspace, id);
        }
        _ => ctx.active_workspace.set(workspace.into()),
    }
    Ok(json!({"target":dest,"message":format!("已切换到 {}",dest["title"].as_str().unwrap_or(id))}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_panel_routes_only_exist_in_visible_workspaces() {
        let doc = json!({"workspaces":[
            {"id":"configure","developerOnly":true,"kind":"sidebar_pages"},
            {"id":"operate","kind":"dock_area","panels":[{"id":"op::scope","title":"示波器"}]},
            {"id":"test","dockPanels":[{"id":"op::scope","title":"测试示波器"}]}
        ]});
        let mut items = destinations(&doc, false);
        include_shared_panels(&mut items, &doc, "configure");
        assert!(resolve(&items, "panels", "scope", Some("configure")).is_err());
        include_shared_panels(&mut items, &doc, "test");
        assert_eq!(
            resolve(&items, "panels", "scope", Some("test")).unwrap()["title"],
            "测试示波器"
        );
        let mut items = destinations(&doc, true);
        include_shared_panels(&mut items, &doc, "configure");
        assert_eq!(
            resolve(&items, "panels", "op::scope", Some("configure")).unwrap()["title"],
            "示波器"
        );
    }

    #[test]
    fn match_workspace_views_without_guessing_an_unknown_id() {
        let mut doc = destinations(
            &json!({"workspaces":[{"id":"configure","pages":[{"id":"build","title":"构建"}]},{"id":"operate","panels":[{"id":"op::scope","title":"示波器"}]}]}),
            true,
        );
        let zero = "op::scope:electrical_zero";
        include_open_panels(
            &mut doc,
            "operate",
            &[json!({"id":"op::scope","blocks":[{"kind":"oscilloscope"}]})],
            vec!["op::scope".into(), zero.into()],
            &Default::default(),
            &json!({"workflows":[{"id":"electrical_zero","title":"电角度零位校准"}]}),
        );
        for name in [zero, "电角度零位校准", "scope:electrical_zero"] {
            assert_eq!(
                resolve(&doc, "panels", name, Some("operate")).unwrap()["id"],
                zero
            );
        }
        for name in ["scope", "示波器", "op::scope"] {
            assert_eq!(
                resolve(&doc, "views", name, None).unwrap()["id"],
                "op::scope"
            );
        }
        assert_eq!(
            resolve(&doc, "pages", "构建", None).unwrap()["workspace"],
            "configure"
        );
        assert!(resolve(&doc, "pages", "scope", None).is_err());
        assert!(resolve(&doc, "panels", "scope", Some("configure")).is_err());
        assert!(resolve(&doc, "views", "unknown", None).is_err());
    }
}
