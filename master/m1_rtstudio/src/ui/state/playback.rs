use super::*;
use crate::ui::workbench::panels::{self, Playback};
use std::collections::BTreeSet;

pub(crate) const SCOPE_CLEAR_SHORTCUT: &str = "mod+l";
pub(crate) const SCOPE_CLEAR_SHORTCUT_LABEL: &str = if cfg!(target_os = "macos") {
    "⌘L"
} else {
    "Ctrl+L"
};

fn workspace_panels<'a>(doc: &'a Value, workspace: &str) -> Option<&'a [Value]> {
    let ws = doc["workspaces"]
        .as_array()?
        .iter()
        .find(|ws| ws["id"] == workspace)?;
    if ws["kind"] == "dock_area" {
        let list = panels::workspace_panels(ws);
        return (!list.is_empty()).then_some(list);
    }
    let shared = panels::shared_dock_panels(doc);
    if !shared.is_empty() {
        return Some(shared);
    }
    let list = panels::workspace_panels(ws);
    (!list.is_empty()).then_some(list)
}

fn is_scope_panel(doc: &Value, workspace: &str, panel_id: &str) -> bool {
    workspace_panels(doc, workspace)
        .and_then(|specs| panels::resolve(specs, panel_id))
        .is_some_and(|spec| panels::playback(&spec) == Some(Playback::Scope))
}

fn active_media(
    doc: &Value,
    workspace: &str,
    layout: &DockAreaLayout,
    preferred: &str,
    scope_only: bool,
) -> Option<(String, Playback)> {
    let specs = workspace_panels(doc, workspace)?;
    let mut chosen = None;
    let select = |id: &str| {
        if chosen.is_some() && id != preferred {
            return;
        }
        if let Some(spec) = panels::resolve(specs, id)
            && let Some(action) = panels::playback(&spec)
            && (!scope_only || action == Playback::Scope)
        {
            chosen = Some((id.to_owned(), action));
        }
    };
    visit_visible_panels(layout, select);
    chosen
}

fn main_window_clear_target(
    doc: &Value,
    workspace: &str,
    layout: &DockAreaLayout,
    preferred: &str,
    floating: &BTreeSet<String>,
) -> Option<String> {
    let specs = workspace_panels(doc, workspace)?;
    let is_scope = |id: &str| {
        panels::resolve(specs, id)
            .is_some_and(|spec| panels::playback(&spec) == Some(Playback::Scope))
    };
    let mut docked = None;
    let mut detached_tab = None;
    visit_visible_panels(layout, |id| {
        if !is_scope(id) {
            return;
        }
        if !floating.contains(id) {
            if docked.is_none() || id == preferred {
                docked = Some(id.to_owned());
            }
        } else if detached_tab.is_none() || id == preferred {
            detached_tab = Some(id.to_owned());
        }
    });
    if docked.is_some() {
        return docked;
    }
    if detached_tab.is_some() {
        return detached_tab;
    }
    let mut floated = None;
    for id in floating {
        if is_scope(id) && (floated.is_none() || id == preferred) {
            floated = Some(id.clone());
        }
    }
    floated
}

fn modal_blocking(ctx: &StudioCtx) -> bool {
    ctx.pending_unsaved_action.get().is_some()
        || ctx.connection_prompt.get().is_some()
        || ctx.show_components.get()
        || ctx.show_updates.get()
        || ctx.show_developer_prompt.get()
        || ctx.notification_detail.get().is_some()
}

fn visit_visible_panels(layout: &DockAreaLayout, mut select: impl FnMut(&str)) {
    visit_active_tabs(&layout.center, &mut select);
    for region in [&layout.left, &layout.right, &layout.bottom]
        .into_iter()
        .flatten()
    {
        if region.open != Some(false) {
            visit_active_tabs(&region.layout, &mut select);
        }
    }
}

pub(crate) fn collect_all_scope_panels(layout: &DockAreaLayout, out: &mut Vec<String>) {
    visit_all_tabs(&layout.center, &mut |id| {
        if id.starts_with("op::scope")
            && !crate::ui::state::is_history_scope_id(id)
            && !out.iter().any(|existing| existing == id)
        {
            out.push(id.to_owned());
        }
    });
    for region in [&layout.left, &layout.right, &layout.bottom]
        .into_iter()
        .flatten()
    {
        visit_all_tabs(&region.layout, &mut |id| {
            if id.starts_with("op::scope")
                && !crate::ui::state::is_history_scope_id(id)
                && !out.iter().any(|existing| existing == id)
            {
                out.push(id.to_owned());
            }
        });
    }
}

fn visit_all_tabs(node: &DockNode, visit: &mut impl FnMut(&str)) {
    match node {
        DockNode::Tabs { panels, .. } => {
            for id in panels {
                visit(id.as_str());
            }
        }
        DockNode::Split { children, .. } => {
            for child in children {
                visit_all_tabs(child, visit);
            }
        }
    }
}

fn visit_active_tabs(node: &DockNode, visit: &mut impl FnMut(&str)) {
    match node {
        DockNode::Tabs {
            panels,
            active_index,
            ..
        } => {
            if let Some(id) = panels.get(*active_index) {
                visit(id.as_str());
            }
        }
        DockNode::Split { children, .. } => {
            for child in children {
                visit_active_tabs(child, visit);
            }
        }
    }
}

impl StudioCtx {
    pub(crate) fn visible_panels(&self) -> Vec<String> {
        let mut panels = Vec::new();
        if let Some(layout) = self
            .dock_layouts
            .get_untracked()
            .get(&self.active_workspace.get_untracked())
        {
            visit_visible_panels(layout, |id| panels.push(id.to_owned()));
        }
        panels
    }

    pub(crate) fn active_scope(&self) -> Option<String> {
        let active = self.active_workspace.get();
        let layouts = self.dock_layouts.get();
        let layout = layouts.get(&active)?;
        active_media(
            &self.workbench.get(),
            &active,
            layout,
            &self.media_panel.get(),
            true,
        )
        .map(|(id, _)| id)
    }

    pub(crate) fn clearable_scope(&self) -> Option<String> {
        let active = self.active_workspace.get();
        let layouts = self.dock_layouts.get();
        let layout = layouts.get(&active)?;
        let floating = self
            .floating_panels
            .with(|open| open.keys().cloned().collect::<BTreeSet<_>>());
        main_window_clear_target(
            &self.workbench.get(),
            &active,
            layout,
            &self.media_panel.get(),
            &floating,
        )
    }

    pub(crate) fn clearable_scope_untracked(&self) -> Option<String> {
        let active = self.active_workspace.get_untracked();
        let layouts = self.dock_layouts.get_untracked();
        let layout = layouts.get(&active)?;
        let floating = self
            .floating_panels
            .with_untracked(|open| open.keys().cloned().collect::<BTreeSet<_>>());
        main_window_clear_target(
            &self.workbench.get_untracked(),
            &active,
            layout,
            &self.media_panel.get_untracked(),
            &floating,
        )
    }

    pub(crate) fn clear_scope_panel(&self, panel: &str) -> bool {
        let command = self.scope_controls.borrow().get(panel).cloned();
        if let Some(command) = command {
            command(&json!({"op": "clear"})).is_ok()
        } else {
            false
        }
    }

    pub(crate) fn bind_playback_key(&self) {
        let ctx = self.clone();
        effect(move || {
            if modal_blocking(&ctx) || ctx.piano_keys.active.get() {
                return;
            }
            let docks = ctx.dock_layouts.get();
            let active = ctx.active_workspace.get();
            let Some(layout) = docks.get(&active) else {
                return;
            };

            let Some((panel, action)) = active_media(
                &ctx.workbench.get(),
                &active,
                layout,
                &ctx.media_panel.get(),
                false,
            ) else {
                return;
            };
            let target = ctx.clone();
            on_key_with(
                "space",
                KeyOptions {
                    when: nsh_core::keymap::When::NotEditing,
                    over_focused: nsh_core::keymap::OverFocused::Pointer,
                    ..Default::default()
                },
                move |_| match action {
                    Playback::Application(kind) => {
                        if let Some(toggle) = crate::ui::extension::current()
                            .panel(kind)
                            .and_then(|panel| panel.toggle)
                        {
                            toggle(&target);
                        }
                    }
                    Playback::Scope => {
                        let command = target.scope_controls.borrow().get(&panel).cloned();
                        if let Some(command) = command {
                            let _ = command(&json!({"op":"toggle_pause"}));
                        }
                    }
                },
            );
        });
    }

    pub(crate) fn bind_scope_clear_key(&self) {
        let ctx = self.clone();
        effect(move || {
            if modal_blocking(&ctx) || ctx.piano_keys.active.get() {
                return;
            }
            let Some(panel) = ctx.clearable_scope() else {
                return;
            };
            let target = ctx.clone();
            on_key_with(SCOPE_CLEAR_SHORTCUT, KeyOptions::default(), move |_| {
                if !target.has_blocking_modal() {
                    target.clear_scope_panel(&panel);
                }
            });
        });
    }

    pub(crate) fn bind_floating_scope_clear_key(&self, workspace: &str, panel_id: &str) {
        let ctx = self.clone();
        let workspace = workspace.to_owned();
        let panel_id = panel_id.to_owned();
        effect(move || {
            if modal_blocking(&ctx) || ctx.piano_keys.active.get() {
                return;
            }
            if !is_scope_panel(&ctx.workbench.get(), &workspace, &panel_id) {
                return;
            }
            let target = ctx.clone();
            let panel = panel_id.clone();
            on_key_with(SCOPE_CLEAR_SHORTCUT, KeyOptions::default(), move |_| {
                if !target.has_blocking_modal() {
                    target.clear_scope_panel(&panel);
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{keymap::Keystroke, platform::Os};

    #[test]
    fn custom_workspace_shortcut_follows_an_active_panel_only() {
        crate::ui::extension::with_test_default(|| {
            let doc = json!({"workspaces":[{"id":"lab","panels":[
                {"id":"plot","blocks":[{"kind":"oscilloscope"}]},
                {"id":"player","blocks":[{"kind":"test_player"}]}
            ]}]});
            let layout = build_dock_layout_from_json(
                &json!({"center":{"kind":"tabs","panels":["plot","player"]}}),
            );
            assert_eq!(
                active_media(&doc, "lab", &layout, "player", false),
                Some(("plot".into(), Playback::Scope))
            );
            assert!(active_media(&doc, "wrong", &layout, "plot", false).is_none());
            let layout =
                build_dock_layout_from_json(&json!({"center":{"kind":"tabs","panels":["player"]}}));
            assert!(active_media(&doc, "lab", &layout, "player", true).is_none());
            assert!(matches!(
                active_media(&doc, "lab", &layout, "plot", false),
                Some((_, Playback::Application(_)))
            ));
        });
    }

    #[test]
    fn scope_clear_target_prefers_docked_scope_and_falls_back_to_floating_scope() {
        let doc = json!({"workspaces":[{"id":"operate","panels":[
            {"id":"op::scope","blocks":[{"kind":"oscilloscope"}]},
            {"id":"op::sdo","blocks":[{"kind":"sdo_table"}]}
        ]}]});
        let split = build_dock_layout_from_json(&json!({
            "center": {
                "kind": "h_split",
                "children": [
                    { "size": 500, "node": { "kind": "tabs", "panels": ["op::scope"] } },
                    { "size": 500, "node": { "kind": "tabs", "panels": ["op::scope:2"] } }
                ]
            }
        }));
        let empty = BTreeSet::new();
        assert_eq!(
            main_window_clear_target(&doc, "operate", &split, "op::scope:2", &empty),
            Some("op::scope:2".into())
        );

        let detached_primary = BTreeSet::from(["op::scope".to_owned()]);
        assert_eq!(
            main_window_clear_target(&doc, "operate", &split, "op::scope", &detached_primary),
            Some("op::scope:2".into())
        );

        let sdo_only =
            build_dock_layout_from_json(&json!({"center":{"kind":"tabs","panels":["op::sdo"]}}));
        assert_eq!(
            main_window_clear_target(&doc, "operate", &sdo_only, "", &empty),
            None
        );
        let floating_mixed = BTreeSet::from([
            "history::1".to_owned(),
            "op::sdo".to_owned(),
            "op::scope".to_owned(),
            "op::scope:2".to_owned(),
        ]);
        assert_eq!(
            main_window_clear_target(&doc, "operate", &sdo_only, "op::scope:2", &floating_mixed),
            Some("op::scope:2".into())
        );
        assert!(is_scope_panel(&doc, "operate", "op::scope:2"));
        assert!(!is_scope_panel(&doc, "operate", "op::sdo"));

        let sdo_active_with_bg_scope = build_dock_layout_from_json(&json!({
            "center": {
                "kind": "tabs",
                "panels": ["op::sdo", "op::scope", "op::backup", "op::scope:hist-1"]
            }
        }));
        assert_eq!(
            main_window_clear_target(&doc, "operate", &sdo_active_with_bg_scope, "", &empty),
            None
        );
        let mut all_open = Vec::new();
        collect_all_scope_panels(&sdo_active_with_bg_scope, &mut all_open);
        assert_eq!(all_open, vec!["op::scope".to_owned()]);
    }

    #[test]
    fn scope_clear_shortcut_is_valid_unreserved_and_safe_in_text_inputs() {
        for (os, apple) in [(Os::Windows, false), (Os::Linux, false), (Os::MacOs, true)] {
            let parsed = Keystroke::parse_with(SCOPE_CLEAR_SHORTCUT, apple).unwrap();
            assert_eq!(parsed.reserved(os), None);
            assert!(!parsed.reloads(os));
            assert!(!parsed.edits_text());
        }
    }
}
