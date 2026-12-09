#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SamplingStatus {
    pub hss: bool,
    pub requested_hz: u32,
    pub actual_hz: f64,
    pub frames: u64,
    pub long_intervals: u64,
    pub max_interval_us: u32,
    pub channels: usize,
    pub bytes: u64,
    pub display_dropped: u64,
    pub warning: Option<String>,
}
