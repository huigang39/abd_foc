mod csv;
mod live;
mod readers;
pub(crate) mod table;
mod time;

use crate::controls::ControlLink;
pub(crate) use live::HubState;
pub(crate) use readers::Sources;
use serde_json::Value;

pub(crate) struct LiveConfig {
    pub sources: Sources,
    pub rate_hz: Option<f64>,
    pub window_s: f64,
    pub max_points: usize,
    pub title: String,
    pub panels: Vec<Vec<String>>,
    pub controls: Vec<Value>,
    pub link: ControlLink,
}
