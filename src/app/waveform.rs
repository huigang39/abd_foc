use abd_core::{ControlMode, waveform::Config};

pub(crate) struct Editor {
    pub selected: bool,
    pub settings_open: bool,
    pub speed: Config,
    pub current: Config,
    pub pd: Config,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            selected: false,
            settings_open: false,
            speed: Config::for_mode(ControlMode::Speed),
            current: Config::for_mode(ControlMode::Current),
            pd: Config::for_mode(ControlMode::Pd),
        }
    }
}

impl Editor {
    pub fn load() -> Self {
        let [speed, current, pd] = crate::store::load_command_waveforms();
        Self {
            selected: false,
            settings_open: false,
            speed,
            current,
            pd,
        }
    }
    pub fn save(&self) -> Result<(), String> {
        let mut valid = crate::store::load_command_waveforms();
        for (saved, draft) in valid.iter_mut().zip([&self.speed, &self.current, &self.pd]) {
            if draft.validate().is_ok() {
                *saved = draft.clone();
            }
        }
        crate::store::save_command_waveforms(&valid)
    }
    pub fn config_mut(&mut self, mode: ControlMode) -> &mut Config {
        match mode {
            mode if mode.speed_target() => &mut self.speed,
            mode if mode.effort_target() => &mut self.current,
            _ => &mut self.pd,
        }
    }
}
