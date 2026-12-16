use serde_json::Value;

#[derive(Clone, Debug)]
pub struct PwmTimingLabels {
    pub isr_name: String,
    pub isr_track_title: String,
    pub isr_track_subtitle: String,
    pub u_fund_label: String,
    pub stages: [(String, String); 4],
}

impl Default for PwmTimingLabels {
    fn default() -> Self {
        Self {
            isr_name: "电流环".into(),
            isr_track_title: "电流环 ISR".into(),
            isr_track_subtitle: "FOC 计算流水".into(),
            u_fund_label: "U 相基波 (SVPWM)".into(),
            stages: [
                ("编码器/变换".into(), "变换".into()),
                ("d/q 电流 PI".into(), "PI".into()),
                ("SVPWM 调制".into(), "SVPWM".into()),
                ("CCR 装载 ↗".into(), "装载↗".into()),
            ],
        }
    }
}

impl PwmTimingLabels {
    pub(super) fn from_block(block: &Value) -> Self {
        let mut labels = PwmTimingLabels::default();
        if let Some(s) = block["isrName"].as_str().filter(|s| !s.is_empty()) {
            labels.isr_name = s.to_owned();
        }
        if let Some(s) = block["isrTrackTitle"].as_str().filter(|s| !s.is_empty()) {
            labels.isr_track_title = s.to_owned();
        }
        if let Some(s) = block["isrTrackSubtitle"].as_str().filter(|s| !s.is_empty()) {
            labels.isr_track_subtitle = s.to_owned();
        }
        if let Some(s) = block["uFundLabel"].as_str().filter(|s| !s.is_empty()) {
            labels.u_fund_label = s.to_owned();
        }
        if let Some(arr) = block["stages"].as_array() {
            for (i, item) in arr.iter().take(4).enumerate() {
                if let Some(full) = item["title"].as_str().filter(|s| !s.is_empty()) {
                    let short = item["short"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(full);
                    labels.stages[i] = (full.to_owned(), short.to_owned());
                }
            }
        }
        labels
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn timing_labels_support_custom_interrupts_and_partial_stage_names() {
        let labels = PwmTimingLabels::from_block(
            &json!({"isrName":"ADC-IRQ","isrTrackTitle":"采样中断","isrTrackSubtitle":"滤波","uFundLabel":"U", "stages":[{"title":"采样"},{"title":"估算","short":"估"},{"title":""}]}),
        );
        assert_eq!(labels.isr_name, "ADC-IRQ");
        assert_eq!(labels.isr_track_title, "采样中断");
        assert_eq!(labels.isr_track_subtitle, "滤波");
        assert_eq!(labels.u_fund_label, "U");
        assert_eq!(labels.stages[0], ("采样".into(), "采样".into()));
        assert_eq!(labels.stages[1], ("估算".into(), "估".into()));
        assert_eq!(labels.stages[2..], PwmTimingLabels::default().stages[2..]);
    }
}
