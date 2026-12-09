use crate::{EventLevel, Sample};
use serde_json::Value;
use std::time::SystemTime;

#[derive(Clone, Debug)]
pub struct SessionEvent {
    pub timestamp: SystemTime,
    pub kind: String,
    pub level: EventLevel,
    pub message: String,
    pub data: Value,
}

impl SessionEvent {
    pub fn new(kind: &str, level: EventLevel, message: impl Into<String>, data: Value) -> Self {
        Self {
            timestamp: SystemTime::now(),
            kind: kind.into(),
            level,
            message: crate::diagnostics::ascii_punctuation(&message.into()),
            data,
        }
    }
}

pub trait SessionSink: Send + Sync + 'static {
    fn event(&self, event: SessionEvent);
    fn sample(&self, sample: Sample);
}
