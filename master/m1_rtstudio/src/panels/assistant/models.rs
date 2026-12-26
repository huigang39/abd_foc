use super::*;
use crate::ui::{
    cli_client::StudioPaths,
    theme::pal,
    widgets::{choice_bar_reactive, dropdown_select},
};
use serde::{Deserialize, Serialize};

pub(super) const TEXT_ONLY: &str = "当前模型不支持图片, 请切换到支持图片的模型";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    Codex,
    Antigravity,
}

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "antigravity" => Self::Antigravity,
            _ => Self::Codex,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Codex => 0,
            Self::Antigravity => 1,
        }
    }

    pub fn is_assistant(who: &str) -> bool {
        matches!(who, "Codex" | "Antigravity")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    name: String,
    title: String,
    default: bool,
    images: bool,
    default_effort: String,
    efforts: Vec<String>,
}
impl Model {
    pub fn parse(v: &Value) -> Option<Self> {
        if v["hidden"] == true {
            return None;
        }
        let name = v["model"].as_str().or_else(|| v["id"].as_str())?;
        let efforts: Vec<_> = v["supportedReasoningEfforts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["reasoningEffort"].as_str())
            .map(String::from)
            .collect();
        let default_effort = v["defaultReasoningEffort"]
            .as_str()
            .filter(|s| efforts.iter().any(|e| e == s))
            .map(String::from)
            .or_else(|| efforts.first().cloned())
            .unwrap_or_default();
        Some(Self {
            name: name.into(),
            title: v["displayName"].as_str().unwrap_or(name).into(),
            default: v["isDefault"] == true,
            images: v["inputModalities"]
                .as_array()
                .is_none_or(|kinds| kinds.iter().any(|kind| kind == "image")),
            efforts,
            default_effort,
        })
    }

    pub fn parse_acp_list(v: &Value) -> (Vec<Self>, String) {
        const EFFORTS: [&str; 9] = [
            "none",
            "minimal",
            "low",
            "medium",
            "high",
            "xhigh",
            "max",
            "ultra",
            "persistent",
        ];
        let current = v["models"]["currentModelId"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let mut list: Vec<Self> = Vec::new();
        for item in v["models"]["availableModels"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(full_id) = item["modelId"].as_str().or_else(|| item["id"].as_str()) else {
                continue;
            };
            let full_title = item["name"].as_str().unwrap_or(full_id);
            let is_current = !current.is_empty() && current == full_id;
            let split = full_id.rsplit_once('-').and_then(|(base, suffix)| {
                (!base.is_empty() && EFFORTS.contains(&suffix)).then_some((base, suffix))
            });
            if let Some((base_id, effort)) = split {
                let base_title = strip_effort_suffix(full_title);
                if let Some(existing) = list.iter_mut().find(|m| m.name == base_id) {
                    if !existing.efforts.iter().any(|e| e == effort) {
                        existing.efforts.push(effort.to_owned());
                    }
                    if is_current {
                        existing.default = true;
                        existing.default_effort = effort.to_owned();
                    }
                } else {
                    list.push(Self {
                        name: base_id.to_owned(),
                        title: base_title.to_owned(),
                        default: is_current,
                        images: true,
                        default_effort: if is_current {
                            effort.to_owned()
                        } else {
                            String::new()
                        },
                        efforts: vec![effort.to_owned()],
                    });
                }
            } else {
                list.push(Self {
                    name: full_id.to_owned(),
                    title: full_title.to_owned(),
                    default: is_current,
                    images: true,
                    default_effort: String::new(),
                    efforts: Vec::new(),
                });
            }
        }
        for m in &mut list {
            m.efforts.sort_by_key(|e| {
                EFFORTS
                    .iter()
                    .position(|k| *k == e.as_str())
                    .unwrap_or(EFFORTS.len())
            });
            if !m.efforts.is_empty() && m.default_effort.is_empty() {
                m.default_effort = ["high", "medium"]
                    .iter()
                    .find(|k| m.efforts.iter().any(|e| e == *k))
                    .map(|s| (*s).to_owned())
                    .or_else(|| m.efforts.first().cloned())
                    .unwrap_or_default();
            }
        }
        (list, current)
    }
}

fn strip_effort_suffix(title: &str) -> &str {
    let trimmed = title.trim_end();
    if let Some(open) = trimmed.rfind(" (")
        && trimmed.ends_with(')')
    {
        let inside = &trimmed[open + 2..trimmed.len() - 1];
        if matches!(
            inside.to_ascii_lowercase().as_str(),
            "none"
                | "minimal"
                | "low"
                | "medium"
                | "high"
                | "xhigh"
                | "extra high"
                | "extra"
                | "max"
                | "ultra"
                | "persistent"
        ) {
            return &trimmed[..open];
        }
    }
    trimmed
}
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    #[serde(default)]
    pub provider: Provider,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: String,
}
impl Choice {
    pub fn accepts_images(&self, list: &[Model]) -> bool {
        let selected = self.resolve(list);
        list.iter()
            .find(|m| m.name == selected.model)
            .is_none_or(|m| m.images)
    }

    fn path() -> PathBuf {
        StudioPaths::config_dir().join("assistant.json")
    }
    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
    pub fn resolve(&self, list: &[Model]) -> Self {
        let Some(m) = list
            .iter()
            .find(|m| m.name == self.model)
            .or_else(|| list.iter().find(|m| m.default))
            .or_else(|| list.first())
        else {
            return Self {
                provider: self.provider,
                model: String::new(),
                effort: String::new(),
            };
        };
        Self {
            provider: self.provider,
            model: m.name.clone(),
            effort: if m.name == self.model && m.efforts.contains(&self.effort) {
                self.effort.clone()
            } else {
                m.default_effort.clone()
            },
        }
    }
    pub(super) fn persist(&self, chat: Chat) {
        if std::fs::write(Self::path(), serde_json::to_vec(self).unwrap()).is_err() {
            chat.status.set("偏好设置仅本次生效".into());
        }
    }
    fn save(self, chat: Chat) {
        let chosen = self.resolve(&chat.models.get_untracked());
        chosen.persist(chat);
        chat.remember_choice(&chosen);
        chat.choice.set(chosen);
        if chat.status.get_untracked() == TEXT_ONLY {
            chat.status.set(String::new());
        }
    }
    pub fn turn(&self, thread: &str, input: Vec<Value>) -> Value {
        let mut params = json!({"threadId":thread,"input":input});
        if !self.model.is_empty() {
            params["model"] = json!(self.model)
        }
        if !self.effort.is_empty() {
            params["effort"] = json!(self.effort)
        }
        params
    }
}
fn title(e: &str) -> &str {
    match e {
        "none" => "None",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "Extra High",
        "max" => "Max",
        "ultra" => "Ultra",
        "persistent" => "Persistent",
        _ => e,
    }
}
pub(super) fn picker(chat: Chat) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(choice_bar_reactive(
            move || chat.choice.get().provider.id().to_owned(),
            &[("codex", "Codex"), ("antigravity", "Antigravity")],
            true,
            false,
            move |raw| chat.switch_provider(Provider::parse(&raw)),
        ))
        .child(dynamic(move || {
            let models = chat.models.get();
            let current = chat.choice.get().resolve(&models);
            let Some(m) = models.iter().find(|m| m.name == current.model) else {
                let placeholder = if chat.is_probing() {
                    "加载模型..."
                } else {
                    "暂无模型"
                };
                return view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_1p5()
                    .child(text("模型").text_xs().text_color(pal::TEXT_MUTED))
                    .child(
                        view()
                            .w(px(151.))
                            .child(crate::ui::widgets::readonly_dropdown(
                                &Value::Null,
                                &[],
                                placeholder,
                                151.,
                            )),
                    )
                    .into_element();
            };
            let names = models
                .iter()
                .map(|m| json!({"value":m.name,"label":m.title}))
                .collect::<Vec<_>>();
            let efforts = m
                .efforts
                .iter()
                .map(|e| json!({"value":e,"label":title(e)}))
                .collect::<Vec<_>>();
            let mut row = view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_1p5()
                .child(text("模型").text_xs().text_color(pal::TEXT_MUTED))
                .child(view().w(px(151.)).child(dropdown_select(
                    &json!(current.model),
                    &names,
                    "模型",
                    151.,
                    move |v| {
                        let mut next = chat.choice.get_untracked();
                        next.model = v.as_str().unwrap_or("").to_owned();
                        next.save(chat);
                    },
                )));
            if !efforts.is_empty() {
                row = row
                    .child(text("强度").text_xs().text_color(pal::TEXT_MUTED))
                    .child(view().w(px(124.)).child(dropdown_select(
                        &json!(current.effort),
                        &efforts,
                        "强度",
                        124.,
                        move |v| {
                            let mut next = chat.choice.get_untracked();
                            next.effort = v.as_str().unwrap_or("").to_owned();
                            next.save(chat);
                        },
                    )));
            }
            row.into_element()
        }))
        .into_element()
}

#[test]
fn model_specific_defaults_and_turn_overrides() {
    let list=[json!({"model":"a","isDefault":true,"supportedReasoningEfforts":[{"reasoningEffort":"high"}]}),
        json!({"model":"b","defaultReasoningEffort":"low","supportedReasoningEfforts":[{"reasoningEffort":"medium"},{"reasoningEffort":"low"}]}),
        json!({"model":"unavailable","hidden":true})].iter().filter_map(Model::parse).collect::<Vec<_>>();
    assert_eq!(list.len(), 2);
    let mut choice = Choice::default().resolve(&list);
    assert_eq!(choice.effort, "high");
    choice.model = "b".into();
    let params = choice.resolve(&list).turn("t", vec![]);
    assert_eq!(
        params,
        json!({"threadId":"t","input":[],"model":"b","effort":"low"})
    );
}

#[test]
fn antigravity_models_and_legacy_choice_default_to_codex() {
    let legacy: Choice = serde_json::from_str(r#"{"model":"gpt-5","effort":"high"}"#).unwrap();
    assert_eq!(legacy.provider, Provider::Codex);
    let (list, current) = Model::parse_acp_list(&json!({
        "models": {
            "currentModelId": "gemini-4-neon-high",
            "availableModels": [
                {"modelId": "gemini-4-neon-high", "name": "Gemini Neon (High)"},
                {"modelId": "gemini-4-neon-xhigh", "name": "Gemini Neon (XHigh)"},
                {"modelId": "gemini-4-neon-low", "name": "Gemini Neon (Low)"},
                {"modelId": "gemini-4-neon-medium", "name": "Gemini Neon (Medium)"},
                {"modelId": "gemini-pro-orchestrator-neon", "name": "Orchestrator (Neon)"}
            ]
        }
    }));
    assert_eq!(current, "gemini-4-neon-high");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "gemini-4-neon");
    assert_eq!(list[0].title, "Gemini Neon");
    assert_eq!(list[0].efforts, vec!["low", "medium", "high", "xhigh"]);
    assert_eq!(list[1].name, "gemini-pro-orchestrator-neon");
    assert!(list[1].efforts.is_empty());

    let choice = Choice {
        provider: Provider::Antigravity,
        ..Default::default()
    }
    .resolve(&list);
    assert_eq!(choice.provider, Provider::Antigravity);
    assert_eq!(choice.model, "gemini-4-neon");
    assert_eq!(choice.effort, "high");
    assert!(choice.accepts_images(&list));
}
