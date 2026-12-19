use crate::{extension, state::ScopeSampleBuffer};
use serde_json::{Value, json};
use std::borrow::Cow;

pub struct Target<'a> {
    pub workspace: &'a str,
    pub id: &'a str,
    pub block: &'a Value,
}

impl Target<'_> {
    pub fn tab(&self) -> Option<(&str, &Value)> {
        let condition = &self.block["when"];
        let key = condition["path"].as_str()?.strip_prefix("$ui/")?;
        (!key.is_empty() && !key.contains('/')).then_some((key, condition.get("eq")?))
    }
}

pub fn find<'a>(doc: &'a Value, kind: &str, preferred: &str) -> Option<Target<'a>> {
    let mut fallback = None;
    for workspace in doc["workspaces"].as_array()? {
        let Some(ws) = workspace["id"].as_str() else {
            continue;
        };
        for panel in workspace["panels"].as_array().into_iter().flatten() {
            let Some(id) = panel["id"].as_str() else {
                continue;
            };
            if let Some(block) = panel["blocks"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|b| b["kind"] == kind)
            {
                let target = Target {
                    workspace: ws,
                    id,
                    block,
                };
                if ws == preferred {
                    return Some(target);
                }
                fallback.get_or_insert(target);
            }
        }
    }
    fallback
}

pub(crate) fn workspace_of<'a>(doc: &'a Value, id: &str) -> Option<&'a str> {
    doc["workspaces"].as_array()?.iter().find_map(|ws| {
        let specs = ws["panels"].as_array()?;
        if !specs.iter().any(|p| p["id"] == id) && derived_scope(specs, id).is_none() {
            return None;
        }
        ws["id"].as_str()
    })
}

fn derived_scope<'a, 'b>(panels: &'a [Value], id: &'b str) -> Option<(&'a Value, &'b str)> {
    panels
        .iter()
        .filter_map(|panel| {
            let base = panel["id"].as_str()?;
            let suffix = id.strip_prefix(base)?.strip_prefix(':')?;
            (!suffix.is_empty() && block_kinds(panel).any(|kind| kind == "oscilloscope"))
                .then_some((panel, suffix))
        })
        .min_by_key(|(_, suffix)| suffix.len())
}

fn is_numbered_scope_suffix(suffix: &str) -> bool {
    !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit())
}

pub(crate) fn is_transient(panels: &[Value], pid: &str) -> bool {
    if let Some(found) = panels.iter().find(|p| p["id"].as_str() == Some(pid)) {
        return found["transient"].as_bool().unwrap_or(false);
    }
    if let Some((_, suffix)) = derived_scope(panels, pid) {
        return !is_numbered_scope_suffix(suffix);
    }
    (extension::current().dynamic_panel)(pid).is_some()
}

pub(crate) fn is_transient_id(pid: &str) -> bool {
    let tail = pid.rsplit_once("::").map_or(pid, |(_, after)| after);
    if let Some((_, suffix)) = tail.split_once(':') {
        return !is_numbered_scope_suffix(suffix);
    }
    (extension::current().dynamic_panel)(pid).is_some()
}

pub fn resolve<'a>(panels: &'a [Value], pid: &str) -> Option<Cow<'a, Value>> {
    if let Some(found) = panels.iter().find(|p| p["id"].as_str() == Some(pid)) {
        return Some(Cow::Borrowed(found));
    }
    if let Some((base, suffix)) = derived_scope(panels, pid) {
        let mut cloned = base.clone();
        cloned["id"] = json!(pid);
        cloned["closable"] = json!(true);
        cloned["scopeTab"] = json!(suffix);
        return Some(Cow::Owned(cloned));
    }
    (extension::current().dynamic_panel)(pid).map(Cow::Owned)
}

pub(crate) fn dynamic_title(
    specs: &[Value],
    id: &str,
    scope: &ScopeSampleBuffer,
    link: &Value,
) -> Option<String> {
    if let Some((_, suffix)) = derived_scope(specs, id) {
        return Some(scope.scope_title(suffix, link));
    }
    (extension::current().dynamic_panel)(id)?["title"]
        .as_str()
        .map(str::to_owned)
}

fn block_kinds(panel: &Value) -> impl Iterator<Item = &str> {
    panel["blocks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["kind"].as_str())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    connected: bool,
    live: Vec<&'static str>,
}

impl Activity {
    pub fn from_link(state: &Value) -> Self {
        let connected = state["connected"] == true;
        let live = extension::current().panels.iter()
            .filter(|panel| connected && panel.active.is_some_and(|check| check(state)))
            .map(|panel| panel.kind)
            .collect();
        Self { connected, live }
    }

    pub fn is_live(&self, panel: &Value) -> bool {
        self.connected && block_kinds(panel).any(|kind| kind == "oscilloscope" || self.live.contains(&kind))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Playback {
    Scope,
    Application(&'static str),
}

pub fn playback(panel: &Value) -> Option<Playback> {
    block_kinds(panel).find_map(|kind| {
        if kind == "oscilloscope" {
            Some(Playback::Scope)
        } else {
            let panel = extension::current().panel(kind)?;
            panel.toggle.map(|_| Playback::Application(panel.kind))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_finds_the_declared_block_and_only_extends_scopes() {
        let doc = json!({"workspaces":[
            {"id":"other","panels":[{"id":"chart","blocks":[{"kind":"oscilloscope"}]}]},
            {"id":"lab","panels":[
                {"id":"bench::meter","blocks":[{"kind":"oscilloscope"}]},
                {"id":"bench::console","blocks":[{"kind":"device_status","when":{"path":"$ui/view","eq":"health"}}]}
            ]}
        ]});
        let scope = find(&doc, "oscilloscope", "lab").unwrap();
        assert_eq!((scope.workspace, scope.id), ("lab", "bench::meter"));
        let status = find(&doc, "device_status", "other").unwrap();
        assert_eq!(status.tab(), Some(("view", &json!("health"))));
        assert_eq!(workspace_of(&doc, "bench::meter:4"), Some("lab"));
        assert_eq!(workspace_of(&doc, "bench::console:4"), None);
        let panels = doc["workspaces"][1]["panels"].as_array().unwrap();
        let derived = resolve(panels, "bench::meter:thermal").unwrap();
        assert_eq!(derived["scopeTab"], "thermal");
        assert_eq!(derived["closable"], true);
        assert!(resolve(panels, "bench::meter:").is_none());
        assert!(resolve(panels, "bench::console:2").is_none());
    }
}
