use super::*;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisGroupDef {
    pub title: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelProfileDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub axis_group: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub default_visible: bool,
    #[serde(default)]
    pub dashed: Option<bool>,
    #[serde(default)]
    pub hidden: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerProfileDef {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub edge: Option<String>,
    #[serde(default)]
    pub level: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetTabDef {
    pub id: String,
    pub title: String,
    pub kind: String,
    #[serde(default)]
    pub removable: bool,
    #[serde(default)]
    pub open_on_demand: bool,
    #[serde(default)]
    pub channels: Vec<String>,
    #[serde(default)]
    pub window_seconds: Option<f64>,
    #[serde(default)]
    pub scale_mode: Option<String>,
    #[serde(default)]
    pub trigger: Option<TriggerProfileDef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelParamDef {
    pub param_key: String,
    pub default: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelSeriesDef {
    pub id: String,
    pub label: String,
    pub color: String,
    pub style: String,
    #[serde(default)]
    pub dashed: bool,
    #[serde(default)]
    pub expr: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelProfileDef {
    pub id: String,
    pub tab_title: String,
    pub x_label: String,
    pub y_label: String,
    pub x_domain: [f64; 3],
    #[serde(default)]
    pub parameters: BTreeMap<String, ModelParamDef>,
    #[serde(default)]
    pub series: Vec<ModelSeriesDef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeCustomDef {
    #[serde(default)]
    pub channels: Vec<ChannelProfileDef>,
    #[serde(default)]
    pub preset_tabs: Vec<PresetTabDef>,
    #[serde(default)]
    pub models: Vec<ModelProfileDef>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeProfile {
    #[serde(default)]
    pub schema: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub axis_groups: BTreeMap<String, AxisGroupDef>,
    #[serde(default)]
    pub channels: Vec<ChannelProfileDef>,
    #[serde(default)]
    pub preset_tabs: Vec<PresetTabDef>,
    #[serde(default)]
    pub models: Vec<ModelProfileDef>,
    #[serde(default)]
    pub custom: ScopeCustomDef,
}

impl ScopeProfile {
    pub fn normalized(mut self) -> Self {
        for ch in &mut self.channels {
            if let Some(d) = rt_shared::contracts::classify_pdo_channel_dashed(
                &ch.id,
                ch.group.as_deref(),
                Some(&ch.label),
            ) {
                ch.dashed = Some(d);
            }
        }
        for ch in std::mem::take(&mut self.custom.channels) {
            if let Some(pos) = self.channels.iter().position(|c| c.id == ch.id) {
                self.channels[pos] = ch;
            } else {
                self.channels.push(ch);
            }
        }
        for tab in std::mem::take(&mut self.custom.preset_tabs) {
            if let Some(pos) = self.preset_tabs.iter().position(|t| t.id == tab.id) {
                self.preset_tabs[pos] = tab;
            } else {
                self.preset_tabs.push(tab);
            }
        }
        for model in std::mem::take(&mut self.custom.models) {
            if let Some(pos) = self.models.iter().position(|m| m.id == model.id) {
                self.models[pos] = model;
            } else {
                self.models.push(model);
            }
        }
        self
    }
}

#[derive(Clone, Debug)]
pub struct ResolvedChannelMeta {
    pub id: String,
    pub label: String,
    pub group: String,
    pub unit: String,
    pub color: String,
    pub axis_group: String,
    pub default_visible: bool,
    pub dashed: bool,
    pub hidden: bool,
}

#[derive(Clone, Debug)]
pub enum ScopeTabKind {
    LiveTimeDomain {
        channels: Vec<String>,
        removable: bool,
    },
    FftSpectrum {
        channels: Vec<String>,
        removable: bool,
    },
    ResultModel {
        x_label: String,
        y_label: String,
        committed: bool,
        series: Vec<StaticSeries>,
    },
}

#[derive(Clone, Debug)]
pub struct StaticSeries {
    pub id: String,
    pub label: String,
    pub color: String,
    pub style: String,
    pub dashed: bool,
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug)]
pub struct ScopeTab {
    pub id: String,
    pub title: String,
    pub kind: ScopeTabKind,
}
