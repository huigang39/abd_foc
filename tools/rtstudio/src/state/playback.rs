use super::*;
use crate::workbench::panels::{self, Playback};

fn active_media(
    doc: &Value,
    workspace: &str,
    layout: &DockAreaLayout,
    preferred: &str,
    scope_only: bool,
) -> Option<(String, Playback)> {
    let specs = doc["workspaces"]
        .as_array()?
        .iter()
        .find(|ws| ws["id"] == workspace)?["panels"]
        .as_array()?;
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
        if let Some(layout) = self.dock_layouts.get_untracked().get(&self.active_workspace.get_untracked()) {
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

    pub(crate) fn bind_playback_key(&self) {
        let ctx = self.clone();
        effect(move || {
            if ctx.show_exit_modal.get()
                || ctx.connection_prompt.get().is_some()
                || ctx.show_tools_modal.get()
                || ctx.show_components.get()
                || ctx.notification_detail.get().is_some()
            {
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
                        if let Some(toggle) = crate::extension::current().panel(kind).and_then(|panel| panel.toggle) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_workspace_shortcut_follows_an_active_panel_only() {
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
    }
}
