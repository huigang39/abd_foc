#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEntry {
    pub time_s: f64,
    pub date: String,
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

pub(in crate::daemon) fn format_local_wall_clock() -> (String, String) {
    let now = chrono::Local::now();
    (
        now.format("%Y-%m-%d").to_string(),
        now.format("%H:%M:%S%.3f").to_string(),
    )
}
