use super::*;
use rtstudio_ui::{cli_client::ToolPathsConfig, theme::pal, widgets::dropdown_select};
use serde::{Deserialize, Serialize};

pub(super) const TEXT_ONLY: &str = "当前模型不支持图片，请切换到支持图片的模型";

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
}
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Choice {
    pub model: String,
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
        ToolPathsConfig::config_dir().join("assistant.json")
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
            return Self::default();
        };
        Self {
            model: m.name.clone(),
            effort: if m.name == self.model && m.efforts.contains(&self.effort) {
                self.effort.clone()
            } else {
                m.default_effort.clone()
            },
        }
    }
    fn save(self, chat: Chat) {
        let chosen = self.resolve(&chat.models.get_untracked());
        if std::fs::write(Self::path(), serde_json::to_vec(&chosen).unwrap()).is_err() {
            chat.status.set("偏好设置仅本次生效".into());
        }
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
    dynamic(move || {
        let models = chat.models.get();
        let current = chat.choice.get().resolve(&models);
        let Some(m) = models.iter().find(|m| m.name == current.model) else {
            return view().into_element();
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
                .child(text("思考强度").text_xs().text_color(pal::TEXT_MUTED))
                .child(view().w(px(124.)).child(dropdown_select(
                    &json!(current.effort),
                    &efforts,
                    "思考强度",
                    124.,
                    move |v| {
                        let mut next = chat.choice.get_untracked();
                        next.effort = v.as_str().unwrap_or("").to_owned();
                        next.save(chat);
                    },
                )));
        }
        row.into_element()
    })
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
