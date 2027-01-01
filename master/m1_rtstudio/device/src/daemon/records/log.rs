#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LogSource {
    Rtlink,
    Connect,
    Device,
    Control,
    Gravity,
    SysId,
    Calibration,
    Sdo,
    Flash,
    Sound,
}

impl LogSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rtlink => "rtlink",
            Self::Connect => "connect",
            Self::Device => "device",
            Self::Control => "control",
            Self::Gravity => "gravity",
            Self::SysId => "sysid",
            Self::Calibration => "calibration",
            Self::Sdo => "sdo",
            Self::Flash => "flash",
            Self::Sound => "sound",
        }
    }

    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::Rtlink => "服务",
            Self::Connect => "连接",
            Self::Device => "设备",
            Self::Control => "控制",
            Self::Gravity => "重力",
            Self::SysId => "辨识",
            Self::Calibration => "校准",
            Self::Sdo => "参数",
            Self::Flash => "烧录",
            Self::Sound => "发声",
        }
    }

    pub fn from_action(action: &str) -> Self {
        match action {
            "device.connect"
            | "device.disconnect"
            | "device.discover"
            | "device.identify"
            | "device.configure"
            | "device.reboot"
            | "device.optimize_host" => Self::Connect,
            "device.enable" | "device.disable" | "device.toggle" | "device.clear_fault" => {
                Self::Control
            }
            "device.erase_backup" => Self::Flash,
            _ if action.starts_with("sound.")
                || action.starts_with("audio.")
                || action.starts_with("band.") =>
            {
                Self::Sound
            }
            _ if action.starts_with("gravity.") => Self::Gravity,
            _ if action.starts_with("sysid.") => Self::SysId,
            _ if action.starts_with("workflow.") || action.starts_with("calibration.") => {
                Self::Calibration
            }
            _ if action.starts_with("sdo.") => Self::Sdo,
            _ if action.starts_with("flash.") || action.starts_with("update.") => Self::Flash,
            _ if action.starts_with("pdo.")
                || action.starts_with("waveform.")
                || action.starts_with("trajectory.")
                || action.starts_with("control.") =>
            {
                Self::Control
            }
            _ if action.starts_with("device.")
                || action.starts_with("test.")
                || action.starts_with("diagnostics.") =>
            {
                Self::Device
            }
            _ => Self::Rtlink,
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::LogSource;

    #[test]
    fn actions_map_to_canonical_log_sources() {
        assert_eq!(LogSource::from_action("device.connect"), LogSource::Connect);
        assert_eq!(
            LogSource::from_action("device.disconnect"),
            LogSource::Connect
        );
        assert_eq!(
            LogSource::from_action("device.discover"),
            LogSource::Connect
        );
        assert_eq!(LogSource::from_action("device.reboot"), LogSource::Connect);
        assert_eq!(
            LogSource::from_action("device.optimize_host"),
            LogSource::Connect
        );
        assert_eq!(LogSource::from_action("device.enable"), LogSource::Control);
        assert_eq!(
            LogSource::from_action("device.clear_fault"),
            LogSource::Control
        );
        assert_eq!(LogSource::from_action("pdo.tune"), LogSource::Control);
        assert_eq!(
            LogSource::from_action("waveform.toggle"),
            LogSource::Control
        );
        assert_eq!(
            LogSource::from_action("gravity.start_id"),
            LogSource::Gravity
        );
        assert_eq!(LogSource::from_action("sysid.start"), LogSource::SysId);
        assert_eq!(
            LogSource::from_action("workflow.start"),
            LogSource::Calibration
        );
        assert_eq!(LogSource::from_action("sdo.write"), LogSource::Sdo);
        assert_eq!(LogSource::from_action("sdo.save"), LogSource::Sdo);
        assert_eq!(
            LogSource::from_action("device.erase_backup"),
            LogSource::Flash
        );
        assert_eq!(LogSource::from_action("update.transfer"), LogSource::Flash);
        assert_eq!(
            LogSource::from_action("sound.toggle_play"),
            LogSource::Sound
        );
        assert_eq!(LogSource::from_action("audio.load"), LogSource::Sound);
        assert_eq!(LogSource::from_action("band.toggle_play"), LogSource::Sound);
        assert_eq!(LogSource::from_action("device.action"), LogSource::Device);
        assert_eq!(
            LogSource::from_action("test.inject_fault"),
            LogSource::Device
        );
        assert_eq!(LogSource::from_action("daemon.info"), LogSource::Rtlink);
        for src in [
            LogSource::Rtlink,
            LogSource::Connect,
            LogSource::Device,
            LogSource::Control,
            LogSource::Gravity,
            LogSource::SysId,
            LogSource::Calibration,
            LogSource::Sdo,
            LogSource::Flash,
            LogSource::Sound,
        ] {
            assert!(!src.label_zh().is_empty());
        }
    }
}
