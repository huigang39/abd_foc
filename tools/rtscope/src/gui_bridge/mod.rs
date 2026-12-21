mod batch;
mod host;
mod session;
mod widgets;

pub use host::GuiBridgeHost;
use rt_shared::gui::GuiChannelSpec;
use serde::{Deserialize, Serialize};
use serde_json::Value;
pub(crate) use session::run_gui;
pub use widgets::{GuiControlOption, GuiControlSpec, GuiControlWidgetKind, value_to_short_text};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiWriteAck {
    pub seq: u64,
    pub key: String,
    pub ok: bool,
    #[serde(default)]
    pub value: Option<Value>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiLogEntry {
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub enum GuiBridgeEvent {
    SessionOpened {
        source: String,
        channels: Vec<GuiChannelSpec>,
        panels: Vec<Vec<String>>,
        controls: Vec<GuiControlSpec>,
        window_seconds: Option<f64>,
        focus_operate: bool,
    },
    SessionClosed,
    RowsBatch {
        columns: Vec<String>,
        rows: Vec<Vec<f64>>,
    },
    ControlsUpdated(Vec<GuiControlSpec>),
    ControlValues(serde_json::Map<String, Value>),
    WriteAck(GuiWriteAck),
    Log(GuiLogEntry),
    Fault(Option<String>),
    Warning(Option<String>),
}

#[cfg(test)]
mod tests;
