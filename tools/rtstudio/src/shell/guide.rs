use super::*;
use nsh_core::element::{ElementRef, RevealOptions, element_ref, timer};
use std::{fs::OpenOptions, io, path::Path};

mod overlay;
pub(super) use overlay::render;

#[derive(Clone)]
pub(crate) struct Guide {
    pub(crate) step: Signal<Option<usize>>,
    workbench: Signal<Rc<Value>>,
    developer_mode: Signal<bool>,
    anchors: Rc<BTreeMap<String, ElementRef>>,
    viewport: Signal<(f32, f32)>,
    focus: Signal<Option<(usize, Rect)>>,
    missing: Signal<bool>,
}

pub(super) fn active_steps(doc: &Value, developer_mode: bool) -> Vec<Value> {
    doc["guide"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|step| {
            developer_mode
                || (step["target"].as_str() != Some("workspace:configure")
                    && !step["page"].is_string())
        })
        .cloned()
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Guide {
    pub(super) fn new(workbench: Signal<Rc<Value>>, developer_mode: Signal<bool>) -> Self {
        let doc = workbench.get_untracked();
        let anchors = doc["guide"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["target"].as_str())
            .map(|key| (key.to_owned(), element_ref()))
            .collect();
        Self {
            step: signal(None),
            workbench,
            developer_mode,
            anchors: Rc::new(anchors),
            viewport: signal((0., 0.)),
            focus: signal(None),
            missing: signal(false),
        }
    }

    pub(crate) fn anchor(&self, key: &str) -> Option<ElementRef> {
        self.anchors.get(key).copied()
    }

    pub(crate) fn marker(&self, key: &str) -> Option<AnyElement> {
        self.anchor(key).map(|anchor| {
            view()
                .absolute()
                .inset_0()
                .pointer_events(PointerEvents::None)
                .element_ref(&anchor)
                .into_element()
        })
    }

    pub(crate) fn hit(&self, key: &str) {
        let Some(i) = self.step.get_untracked() else {
            return;
        };
        let steps = active_steps(
            &self.workbench.get_untracked(),
            self.developer_mode.get_untracked(),
        );
        if steps.get(i).is_some_and(|step| step["target"] == key) {
            self.set(Some(i + 1));
        }
    }

    fn set(&self, index: Option<usize>) {
        self.missing.set(false);
        self.focus.set(None);
        self.step.set(index);
    }

    pub(super) fn snapshot(&self) -> Value {
        let Some(i) = self.step.get_untracked() else {
            return Value::Null;
        };
        let steps = active_steps(
            &self.workbench.get_untracked(),
            self.developer_mode.get_untracked(),
        );
        let bounds = self
            .focus
            .get_untracked()
            .filter(|(n, _)| *n == i)
            .map(|(_, b)| [b.x, b.y, b.w, b.h]);
        json!({"id":steps.get(i).map(|s| &s["target"]).unwrap_or(&Value::Null),"bounds":bounds,"missing":self.missing.get_untracked()})
    }

    fn track(&self) {
        let guide = self.clone();
        effect(move || {
            let Some(i) = guide.step.get() else {
                return;
            };
            let doc = guide.workbench.get();
            let steps = active_steps(&doc, guide.developer_mode.get());
            let Some(step) = steps.get(i) else {
                return;
            };
            let Some(anchor) = step["target"].as_str().and_then(|id| guide.anchor(id)) else {
                guide.missing.set(true);
                return;
            };
            let g = guide.clone();
            let cancelled = Rc::new(std::cell::Cell::new(false));
            let stop = cancelled.clone();
            cleanup(move || stop.set(true));
            spawn(async move {
                let mut revealed = None;
                let mut misses = 0;
                while !cancelled.get() && g.step.get_untracked() == Some(i) {
                    let node = anchor.node();
                    if node.is_some() && (node != revealed || matches!(misses, 2 | 5)) {
                        anchor.reveal(RevealOptions::default().animated(false));
                        revealed = node;
                    }
                    let rect = anchor
                        .measure()
                        .await
                        .map(|m| Rect {
                            x: m.page.x.0,
                            y: m.page.y.0,
                            w: m.frame.size.width.0,
                            h: m.frame.size.height.0,
                        })
                        .filter(|b| {
                            let (width, height) = g.viewport.get_untracked();
                            b.inside(width, height)
                        });
                    if cancelled.get() || g.step.get_untracked() != Some(i) {
                        break;
                    }
                    misses = if rect.is_some() { 0 } else { misses + 1 };
                    let next = rect.map(|b| (i, b));
                    if next != g.focus.get_untracked() {
                        g.focus.set(next);
                    }
                    if g.missing.get_untracked() != (misses >= 6) {
                        g.missing.set(misses >= 6);
                    }
                    timer(Duration::from_millis(if misses > 0 && misses < 6 {
                        85
                    } else {
                        140
                    }))
                    .await;
                }
            });
        });
    }
}

fn claim_first_run(path: &Path) -> io::Result<bool> {
    match OpenOptions::new().create_new(true).write(true).open(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(err) => Err(err),
    }
}

pub(super) fn offer_once(ctx: &StudioCtx) {
    if !ctx.workbench.get_untracked()["guide"]
        .as_array()
        .is_some_and(|steps| !steps.is_empty())
    {
        return;
    }
    let path = ToolPathsConfig::config_dir().join("guide-v1.seen");
    match claim_first_run(&path) {
        Ok(false) => return,
        Err(err) => ctx.push_toast("warning", "无法保存新手指引偏好", err.to_string()),
        Ok(true) => {}
    }
    ctx.guide.set(Some(0));
}

impl StudioCtx {
    pub(crate) fn guide_action(&self, action: &str) {
        if matches!(action, "skip" | "finish") {
            self.guide.set(None);
            return;
        }
        let doc = self.workbench.get_untracked();
        let steps = active_steps(&doc, self.developer_mode.get_untracked());
        if steps.is_empty() {
            return;
        }
        if action == "start" {
            self.guide.set(Some(0));
            return;
        }
        let Some(i) = self.guide.step.get_untracked() else {
            return;
        };
        let index = match action {
            "back" => i.saturating_sub(1),
            "locate" | "next" => i,
            _ => return,
        };
        let Some(step) = steps.get(index) else {
            self.guide.set(None);
            return;
        };
        let target = step["target"].as_str().unwrap_or_default();
        if action == "back" {
            if let Some(panel) = step["fromPanel"].as_str() {
                self.focus_or_open_dock_panel(Some("operate"), panel);
            } else if target.starts_with("toc:") {
                if let Some(page) = step["page"].as_str() {
                    self.navigate_page(Some("configure"), page);
                }
            } else if target.starts_with("page:")
                || (target == "settings" && self.developer_mode.get_untracked())
            {
                self.active_workspace.set("configure".into());
            } else if target.starts_with("sdo:") {
                self.focus_or_open_dock_panel(Some("operate"), "op::sdo");
            }
            self.guide.set(Some(index));
            return;
        }
        if target == "workspace:configure" {
            self.active_workspace.set("configure".into());
        } else if let Some(page) = step["page"].as_str() {
            self.navigate_page(Some("configure"), page);
        } else if let Some(panel) = step["panel"].as_str() {
            self.focus_or_open_dock_panel(Some("operate"), panel);
        }
        if action == "next" {
            self.guide.set(Some(i + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_window_offers_the_guide() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("seen");
        assert!(claim_first_run(&marker).unwrap());
        assert!(!claim_first_run(&marker).unwrap());
    }

    #[test]
    fn only_presses_on_the_requested_control_advance_the_guide() {
        use nsh_core::{
            ApproxTextEngine, Core, EventKind, EventPayload, MountItem, PressEvent, element::Root,
        };
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct TestGuideProps {}
        #[component]
        fn TestGuide(_props: TestGuideProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let doc = signal(Rc::new(
                json!({"guide":[{"target":"page:board"},{"target":"page:build"}]}),
            ));
            let guide = Guide::new(doc, signal(true));
            guide.set(Some(0));
            let step = guide.step;
            let mut col = view().flex().flex_col().w_full();
            for key in ["page:board", "page:build"] {
                let owner = guide.clone();
                col = col.child(
                    tab()
                        .relative()
                        .w(px(170.))
                        .h(px(29.))
                        .child(guide.marker(key).unwrap())
                        .on_press(move || owner.hit(key))
                        .child(text(key)),
                );
            }
            col.child(dynamic(move || {
                text(format!("step {:?}", step.get())).into_element()
            }))
        }
        let mut core = Core::new(ApproxTextEngine, Size::new(px(1020.), px(660.)));
        let root = Root::new::<TestGuide>(TestGuideProps::default);
        core.mount_root(&root);
        let initial = core.commit().unwrap();
        let mut controls = initial
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Create { id, .. } if core.listens(*id, EventKind::Press) => Some(*id),
                _ => None,
            })
            .collect::<Vec<_>>();
        controls.sort_by_key(|id| core.measure(*id).unwrap().page.y.0 as i32);
        assert_eq!(controls.len(), 2);
        for (which, expected) in [
            (1, None),
            (0, Some("step Some(1)")),
            (0, None),
            (1, Some("step Some(2)")),
        ] {
            assert!(core.component_event(
                controls[which],
                EventKind::Press,
                &EventPayload::Press(PressEvent::default())
            ));
            let batch = core.commit();
            let label = batch
                .iter()
                .flat_map(|b| b.items.iter())
                .find_map(|item| match item {
                    MountItem::Text { text, .. } if text.text.as_str().starts_with("step ") => {
                        Some(text.text.as_str())
                    }
                    _ => None,
                });
            assert_eq!(label, expected);
        }
    }

    #[test]
    fn sdo_step_targets_tab_and_connection_omits_sdo_and_reboot() {
        let doc: Value = serde_json::from_str(include_str!(
            "../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let steps = doc["guide"].as_array().unwrap();
        let step = steps.iter().find(|s| s["panel"] == "op::sdo").unwrap();
        assert_eq!(step["target"], "tab:op::sdo");
        assert!(step.get("fromPanel").is_none());
        let panel = doc["workspaces"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|ws| ws["panels"].as_array().into_iter().flatten())
            .find(|p| p["id"] == "op::connection")
            .unwrap();
        for transport in doc["topbar"]["transport"]["options"].as_array().unwrap() {
            let card = panel["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|card| card["when"]["eq"] == transport["value"])
                .unwrap();
            let actions = card["headerActions"].as_array().unwrap();
            assert!(
                !actions.iter().any(|button| {
                    button["onClick"]["action"] == "open_panel"
                        && button["onClick"]["panel"] == "op::sdo"
                }),
                "{transport}"
            );
            assert!(
                !actions
                    .iter()
                    .any(|button| button["onClick"]["method"] == "conn.reboot"),
                "{transport}"
            );
        }
    }

    #[test]
    fn guide_destinations_exist_and_help_can_replay_it() {
        let doc: Value = serde_json::from_str(include_str!(
            "../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let workspaces = doc["workspaces"].as_array().unwrap();
        let steps = doc["guide"].as_array().unwrap();
        assert!(!steps.is_empty());
        for step in steps {
            for field in ["title", "hint", "action", "target", "icon"] {
                assert!(!step[field].as_str().unwrap().trim().is_empty());
            }
            let (workspace, section, target) = match (step["page"].as_str(), step["panel"].as_str())
            {
                (Some(page), None) => ("configure", "pages", page),
                (None, Some(panel)) => ("operate", "panels", panel),
                _ => panic!("expected one destination for {step}"),
            };
            let ws = workspaces.iter().find(|ws| ws["id"] == workspace).unwrap();
            assert!(
                ws[section]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["id"] == target),
                "{step}"
            );
        }
        let menu = &doc["topbar"]["menus"];
        assert!(menu.as_array().unwrap().iter().any(|group| {
            group["title"] == "帮助"
                && group["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["onClick"] == json!({"action": "guide", "step": "start"}))
        }));
    }

    #[test]
    fn user_mode_guide_skips_configure_pages_and_keeps_runtime_steps() {
        let doc: Value = serde_json::from_str(include_str!(
            "../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let user_steps = active_steps(&doc, false);
        let dev_steps = active_steps(&doc, true);
        assert!(dev_steps.len() > user_steps.len());
        assert!(!user_steps.is_empty());
        assert!(
            user_steps
                .iter()
                .all(|s| s["target"] != "workspace:configure" && !s["page"].is_string())
        );
    }
}
