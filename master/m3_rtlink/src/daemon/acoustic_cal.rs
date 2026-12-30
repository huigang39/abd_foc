use super::mic_capture::MicCapture;
use rt_shared::sound::{
    AcousticCompFilter, AcousticProfile, AcousticSweepConfig, AcousticSweepGenerator,
    AcousticSweepPoint, AcousticTargetCurve, SOUND_PCM_SAMPLE_RATE_HZ, SoundAxisMode,
    analyze_step_capture, measure_noise_floor_rms, simulate_motor_acoustic_response,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STEP_EVAL_TAIL_MS: f64 = 95.0;
const SIM_NOISE_MS: u64 = 240;
const SIM_STEP_MS: u64 = 45;

pub enum AcousticTickOutcome {
    None,
    Progress,
    Finished(AcousticProfile),
    Failed(String),
}

pub struct AcousticCalHost {
    pub running: bool,
    pub phase: String,
    pub progress_pct: f64,
    pub current_hz: f64,
    pub current_step: usize,
    pub total_steps: usize,
    pub mic_level_pct: f64,
    pub device_id: String,
    pub device_label: String,
    pub config: AcousticSweepConfig,
    pub live_points: Vec<AcousticSweepPoint>,
    pub active_profile: Option<AcousticProfile>,
    pub comp_enabled: bool,
    pub saved_profiles: BTreeMap<String, AcousticProfile>,
    pub last_error: Option<String>,
    pub simulated: bool,
    pub motor_key: String,
    pub motor_label: String,
    pub auto_disable_drive: bool,
    pub revision: u64,
    mic: Option<MicCapture>,
    freqs: Vec<f64>,
    noise_rms: Option<Vec<f64>>,
    captured_pcm: Vec<f32>,
    step_marks: Vec<Option<usize>>,
    next_eval_step: usize,
    started_at: Option<Instant>,
    stream_ready_at: Option<Instant>,
    sim_last_step_at: Option<Instant>,
}

impl Default for AcousticCalHost {
    fn default() -> Self {
        Self::new()
    }
}

fn drop_mic_async(mic: Option<MicCapture>) {
    if let Some(cap) = mic {
        let _ = std::thread::Builder::new()
            .name("acoustic-mic-stop".into())
            .spawn(move || drop(cap));
    }
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn normalize_live_points(points: &mut [AcousticSweepPoint]) {
    if points.is_empty() {
        return;
    }
    let mut vals: Vec<f64> = points
        .iter()
        .filter(|p| p.snr_db >= 4.0)
        .map(|p| p.raw_dbfs)
        .collect();
    if vals.is_empty() {
        vals = points.iter().map(|p| p.raw_dbfs).collect();
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let ref_db = vals[vals.len() / 2];
    for p in points {
        p.rel_db = p.raw_dbfs - ref_db;
    }
}

impl AcousticCalHost {
    pub fn new() -> Self {
        Self {
            running: false,
            phase: "idle".into(),
            progress_pct: 0.0,
            current_hz: 0.0,
            current_step: 0,
            total_steps: 0,
            mic_level_pct: 0.0,
            device_id: String::new(),
            device_label: "默认麦克风".into(),
            config: AcousticSweepConfig::default(),
            live_points: Vec::new(),
            active_profile: None,
            comp_enabled: false,
            saved_profiles: BTreeMap::new(),
            last_error: None,
            simulated: false,
            motor_key: "default".into(),
            motor_label: "当前电机".into(),
            auto_disable_drive: false,
            revision: 1,
            mic: None,
            freqs: Vec::new(),
            noise_rms: None,
            captured_pcm: Vec::new(),
            step_marks: Vec::new(),
            next_eval_step: 0,
            started_at: None,
            stream_ready_at: None,
            sim_last_step_at: None,
        }
    }

    pub fn active_filter(&self) -> Option<AcousticCompFilter> {
        if !self.comp_enabled {
            return None;
        }
        self.active_profile
            .as_ref()
            .filter(|p| !p.filter.is_empty())
            .map(|p| p.filter.clone())
    }

    pub fn saved_filter_map(&self) -> BTreeMap<String, AcousticCompFilter> {
        if !self.comp_enabled {
            return BTreeMap::new();
        }
        self.saved_profiles
            .iter()
            .filter(|(_, p)| !p.filter.is_empty())
            .map(|(k, p)| (k.clone(), p.filter.clone()))
            .collect()
    }

    pub fn set_motor_identity(&mut self, motor_key: String, motor_label: String) -> bool {
        let key_changed = self.motor_key != motor_key || self.motor_label != motor_label;
        self.motor_key = motor_key;
        self.motor_label = motor_label;
        let matched = self
            .saved_profiles
            .get(&self.motor_key)
            .cloned()
            .or_else(|| {
                if self.active_profile.is_none() {
                    self.saved_profiles.values().next().cloned()
                } else {
                    None
                }
            });
        let mut changed = key_changed;
        if let Some(prof) = matched
            && self
                .active_profile
                .as_ref()
                .is_none_or(|cur| cur.motor_key != prof.motor_key)
        {
            self.active_profile = Some(prof);
            changed = true;
        }
        if changed {
            self.revision += 1;
        }
        changed
    }

    pub fn apply_params(&mut self, params: &Value, current_limit_a: f64) -> bool {
        let mut cfg = self.config;
        let mut recomp = false;
        let mut structural = false;
        if let Some(v) = params.get("startHz").and_then(Value::as_f64) {
            cfg.start_hz = v;
            structural = true;
        }
        if let Some(v) = params.get("endHz").and_then(Value::as_f64) {
            cfg.end_hz = v;
            structural = true;
        }
        if let Some(v) = params.get("points").and_then(Value::as_u64) {
            cfg.points = v as usize;
            structural = true;
        }
        if let Some(v) = params.get("stepMs").and_then(Value::as_u64) {
            cfg.step_ms = v as u32;
            structural = true;
        }
        if let Some(v) = params.get("amplitudeA").and_then(Value::as_f64) {
            cfg.amplitude_a = v.clamp(0.05, current_limit_a.max(0.05));
        }
        if let Some(ax) = params
            .get("torqueAxis")
            .and_then(Value::as_str)
            .and_then(SoundAxisMode::parse)
        {
            cfg.axis_mode = ax;
            structural = true;
        }
        if let Some(tc) = params
            .get("targetCurve")
            .and_then(Value::as_str)
            .and_then(AcousticTargetCurve::parse)
        {
            if cfg.target_curve != tc {
                recomp = true;
            }
            cfg.target_curve = tc;
            structural = true;
        }
        if let Some(v) = params.get("maxBoostDb").and_then(Value::as_f64) {
            if (cfg.max_boost_db - v).abs() > 1e-3 {
                recomp = true;
            }
            cfg.max_boost_db = v;
        }
        if let Some(v) = params.get("maxCutDb").and_then(Value::as_f64) {
            if (cfg.max_cut_db - v).abs() > 1e-3 {
                recomp = true;
            }
            cfg.max_cut_db = v;
        }
        if let Some(dev) = params.get("deviceId").and_then(Value::as_str) {
            self.device_id = dev.to_owned();
            structural = true;
        }
        self.config = cfg.clamped();
        self.config.amplitude_a = self
            .config
            .amplitude_a
            .clamp(0.05, current_limit_a.max(0.05));

        if recomp && let Some(profile) = self.active_profile.as_mut() {
            profile.recompute_compensation(
                self.config.target_curve,
                self.config.max_boost_db,
                self.config.max_cut_db,
            );
            let key = profile.motor_key.clone();
            self.saved_profiles.insert(key, profile.clone());
        }
        if structural || (recomp && self.active_profile.is_some()) || params["fast"] != true {
            self.revision += 1;
        }
        recomp
    }

    pub fn begin_run(
        &mut self,
        mic: Option<MicCapture>,
        simulated: bool,
        motor_key: String,
        motor_label: String,
        auto_disable_drive: bool,
    ) -> AcousticSweepGenerator {
        drop_mic_async(self.mic.take());
        self.config = self.config.clamped();
        let sweep_gen = AcousticSweepGenerator::new(SOUND_PCM_SAMPLE_RATE_HZ, self.config);
        self.freqs = sweep_gen.frequencies().to_vec();
        self.total_steps = self.freqs.len();
        self.current_step = 0;
        self.current_hz = 0.0;
        self.progress_pct = 0.0;
        self.mic_level_pct = 0.0;
        self.live_points.clear();
        self.noise_rms = None;
        self.captured_pcm.clear();
        self.step_marks = vec![None; self.total_steps];
        self.next_eval_step = 0;
        self.last_error = None;
        self.simulated = simulated;
        self.motor_key = motor_key;
        self.motor_label = motor_label;
        self.auto_disable_drive = auto_disable_drive;
        if let Some(cap) = mic {
            self.device_label = cap.active_label.clone();
            self.mic = Some(cap);
        } else if simulated {
            self.device_label = "虚拟声学模型".into();
        }
        let now = Instant::now();
        self.started_at = Some(now);
        self.stream_ready_at = None;
        self.sim_last_step_at = Some(now);
        self.phase = "noise_floor".into();
        self.running = true;
        self.revision += 1;
        sweep_gen
    }

    pub fn stop(&mut self) -> bool {
        let was_running = self.running;
        drop_mic_async(self.mic.take());
        self.running = false;
        self.current_hz = 0.0;
        self.mic_level_pct = 0.0;
        self.started_at = None;
        self.stream_ready_at = None;
        self.sim_last_step_at = None;
        if self.phase == "noise_floor" || self.phase == "sweeping" {
            self.phase = if self.active_profile.is_some() {
                "done".into()
            } else {
                "idle".into()
            };
        }
        self.revision += 1;
        was_running
    }

    pub fn select_profile(&mut self, motor_key: &str) -> bool {
        let Some(prof) = self.saved_profiles.get(motor_key).cloned() else {
            return false;
        };
        self.config.target_curve = prof.target_curve;
        self.config.max_boost_db = prof.max_boost_db;
        self.config.max_cut_db = prof.max_cut_db;
        self.active_profile = Some(prof);
        self.revision += 1;
        true
    }

    pub fn delete_profile(&mut self, motor_key: &str) -> bool {
        let removed = self.saved_profiles.remove(motor_key).is_some();
        if self
            .active_profile
            .as_ref()
            .is_some_and(|p| p.motor_key == motor_key)
        {
            self.active_profile = self.saved_profiles.get(&self.motor_key).cloned();
            if self.active_profile.is_none() {
                self.comp_enabled = false;
                self.phase = "idle".into();
            }
        }
        if removed {
            self.revision += 1;
        }
        removed
    }

    pub fn tick(&mut self, drive_enabled: bool) -> AcousticTickOutcome {
        if !self.running {
            return AcousticTickOutcome::None;
        }
        if self.simulated {
            return self.tick_simulated();
        }
        self.tick_hardware_capture(drive_enabled)
    }

    fn tick_simulated(&mut self) -> AcousticTickOutcome {
        let now = Instant::now();
        let fs = f64::from(SOUND_PCM_SAMPLE_RATE_HZ);
        if self.noise_rms.is_none() {
            let started = self.started_at.unwrap_or(now);
            let elapsed_ms = now.saturating_duration_since(started).as_millis() as u64;
            self.phase = "noise_floor".into();
            self.mic_level_pct = 8.0;
            self.progress_pct = ((elapsed_ms as f64 / SIM_NOISE_MS as f64) * 8.0).clamp(0.0, 8.0);
            if elapsed_ms < SIM_NOISE_MS {
                return AcousticTickOutcome::None;
            }
            let silence =
                simulate_motor_acoustic_response(0.0, self.config.amplitude_a, 5600, fs, 17);
            self.noise_rms = Some(measure_noise_floor_rms(&silence, fs, &self.freqs));
            self.phase = "sweeping".into();
            self.sim_last_step_at = Some(now);
            self.revision += 1;
            return AcousticTickOutcome::Progress;
        }

        if self
            .sim_last_step_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(SIM_STEP_MS))
        {
            return AcousticTickOutcome::None;
        }
        self.sim_last_step_at = Some(now);

        let idx = self.next_eval_step;
        if idx < self.freqs.len() {
            let hz = self.freqs[idx];
            let noise_rms = self
                .noise_rms
                .as_ref()
                .and_then(|v| v.get(idx).copied())
                .unwrap_or(1e-5);
            let cap = simulate_motor_acoustic_response(
                hz,
                self.config.amplitude_a,
                2200,
                fs,
                100 + idx as u64,
            );
            let pt = analyze_step_capture(&cap, fs, hz, noise_rms);
            self.live_points.push(pt);
            normalize_live_points(&mut self.live_points);
            self.current_step = idx + 1;
            self.current_hz = hz;
            self.next_eval_step = idx + 1;
            self.mic_level_pct = ((pt.raw_dbfs + 60.0) * 1.65).clamp(10.0, 96.0);
            self.progress_pct =
                8.0 + (self.next_eval_step as f64 / self.freqs.len().max(1) as f64) * 90.0;
            self.revision += 1;
            if self.next_eval_step < self.freqs.len() {
                return AcousticTickOutcome::Progress;
            }
        }

        self.finalize_profile()
    }

    fn tick_hardware_capture(&mut self, drive_enabled: bool) -> AcousticTickOutcome {
        let now = Instant::now();
        let Some(mic) = &self.mic else {
            return self.fail("麦克风采集未启动");
        };
        if let Some(err) = mic.shared.take_error() {
            return self.fail(err);
        }
        let prev_len = self.captured_pcm.len();
        mic.shared.drain_monitor_pcm(&mut self.captured_pcm);
        let added = &self.captured_pcm[prev_len..];
        if !added.is_empty() {
            let mut sum_sq = 0.0_f64;
            for &s in added {
                sum_sq += f64::from(s) * f64::from(s);
            }
            let rms = (sum_sq / added.len() as f64).sqrt();
            let db = 20.0 * rms.max(1e-5).log10();
            self.mic_level_pct = ((db + 64.0) * 1.6).clamp(0.0, 100.0);
        } else {
            self.mic_level_pct = f64::from(mic.shared.level_pct());
        }

        let started = self.started_at.unwrap_or(now);
        if self.captured_pcm.is_empty() && started.elapsed() > Duration::from_millis(1800) {
            return self.fail("未采集到麦克风信号, 请检查麦克风设备或系统权限");
        }
        if !drive_enabled {
            if started.elapsed() > Duration::from_millis(2500) {
                return self.fail("电机未能进入使能状态, 已中止声学辨识");
            }
            return AcousticTickOutcome::None;
        }

        let ready_at = *self.stream_ready_at.get_or_insert(now);
        let elapsed_ms = now.saturating_duration_since(ready_at).as_secs_f64() * 1000.0;
        let noise_ms = f64::from(self.config.noise_floor_ms);
        let step_ms = f64::from(self.config.step_ms);
        let stride_ms = f64::from(self.config.step_ms + self.config.guard_ms);
        let total_ms = noise_ms + (self.freqs.len() as f64) * stride_ms + STEP_EVAL_TAIL_MS;
        let fs = f64::from(SOUND_PCM_SAMPLE_RATE_HZ);

        if self.noise_rms.is_none() {
            self.phase = "noise_floor".into();
            self.progress_pct = (elapsed_ms / total_ms.max(1.0) * 100.0).clamp(0.0, 99.0);
            if elapsed_ms < noise_ms {
                return AcousticTickOutcome::None;
            }
            let rms = measure_noise_floor_rms(&self.captured_pcm, fs, &self.freqs);
            self.noise_rms = Some(rms);
            self.phase = "sweeping".into();
            if !self.step_marks.is_empty() {
                self.step_marks[0] = Some(self.captured_pcm.len());
            }
            self.revision += 1;
            return AcousticTickOutcome::Progress;
        }

        for k in 0..self.freqs.len() {
            if self.step_marks[k].is_none() && elapsed_ms >= noise_ms + (k as f64) * stride_ms {
                self.step_marks[k] = Some(self.captured_pcm.len());
            }
        }

        let play_idx = (((elapsed_ms - noise_ms).max(0.0) / stride_ms).floor() as usize)
            .min(self.freqs.len().saturating_sub(1));
        self.current_step = (play_idx + 1).min(self.freqs.len());
        self.current_hz = self.freqs.get(play_idx).copied().unwrap_or(0.0);
        self.progress_pct = (elapsed_ms / total_ms.max(1.0) * 100.0).clamp(0.0, 99.0);

        let mut progressed = false;
        while self.next_eval_step < self.freqs.len() {
            let k = self.next_eval_step;
            let eval_at_ms = noise_ms + (k as f64) * stride_ms + step_ms + STEP_EVAL_TAIL_MS;
            if elapsed_ms < eval_at_ms {
                break;
            }
            let start_idx = self.step_marks[k].unwrap_or(0).min(self.captured_pcm.len());
            let slice = &self.captured_pcm[start_idx..];
            let noise_rms = self
                .noise_rms
                .as_ref()
                .and_then(|v| v.get(k).copied())
                .unwrap_or(1e-5);
            let pt = analyze_step_capture(slice, fs, self.freqs[k], noise_rms);
            self.live_points.push(pt);
            normalize_live_points(&mut self.live_points);
            self.next_eval_step += 1;
            progressed = true;
        }

        if self.next_eval_step >= self.freqs.len() {
            return self.finalize_profile();
        }
        if progressed {
            self.revision += 1;
            AcousticTickOutcome::Progress
        } else {
            AcousticTickOutcome::None
        }
    }

    fn finalize_profile(&mut self) -> AcousticTickOutcome {
        drop_mic_async(self.mic.take());
        let profile = AcousticProfile::from_sweep(
            self.motor_key.clone(),
            self.motor_label.clone(),
            now_unix_ms(),
            SOUND_PCM_SAMPLE_RATE_HZ,
            self.config,
            self.live_points.clone(),
            self.simulated,
        );
        self.saved_profiles
            .insert(profile.motor_key.clone(), profile.clone());
        self.active_profile = Some(profile.clone());
        self.comp_enabled = profile.valid && !profile.filter.is_empty();
        self.running = false;
        self.phase = "done".into();
        self.progress_pct = 100.0;
        self.current_hz = 0.0;
        self.mic_level_pct = 0.0;
        self.started_at = None;
        self.stream_ready_at = None;
        self.sim_last_step_at = None;
        self.revision += 1;
        AcousticTickOutcome::Finished(profile)
    }

    fn fail(&mut self, msg: impl Into<String>) -> AcousticTickOutcome {
        let msg = msg.into();
        drop_mic_async(self.mic.take());
        self.running = false;
        self.phase = "error".into();
        self.current_hz = 0.0;
        self.mic_level_pct = 0.0;
        self.last_error = Some(msg.clone());
        self.started_at = None;
        self.stream_ready_at = None;
        self.sim_last_step_at = None;
        self.revision += 1;
        AcousticTickOutcome::Failed(msg)
    }

    pub fn fingerprint(&self) -> u64 {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.revision.hash(&mut h);
        self.running.hash(&mut h);
        self.phase.hash(&mut h);
        self.comp_enabled.hash(&mut h);
        self.live_points.len().hash(&mut h);
        self.saved_profiles.len().hash(&mut h);
        self.device_id.hash(&mut h);
        self.motor_key.hash(&mut h);
        if let Some(p) = &self.active_profile {
            p.fingerprint().hash(&mut h);
        }
        h.finish()
    }

    pub fn to_fast_json(&self) -> Value {
        json!({
            "running": self.running,
            "phase": self.phase,
            "progressPct": (self.progress_pct * 10.0).round() / 10.0,
            "currentHz": (self.current_hz * 10.0).round() / 10.0,
            "currentStep": self.current_step,
            "totalSteps": self.total_steps,
            "micLevelPct": (self.mic_level_pct * 10.0).round() / 10.0,
            "compEnabled": self.comp_enabled,
            "hasProfile": self.active_profile.is_some(),
            "liveCount": self.live_points.len(),
            "amplitudeA": self.config.amplitude_a,
            "maxBoostDb": self.config.max_boost_db,
            "maxCutDb": self.config.max_cut_db,
            "error": self.last_error,
        })
    }

    pub fn to_full_json(&self) -> Value {
        let saved: Vec<Value> = self
            .saved_profiles
            .values()
            .map(|p| {
                json!({
                    "motorKey": p.motor_key,
                    "motorLabel": p.motor_label,
                    "calibratedAtMs": p.calibrated_at_ms,
                    "targetCurve": p.target_curve.as_str(),
                    "flatnessBeforeDb": (p.flatness_before_db * 100.0).round() / 100.0,
                    "flatnessAfterDb": (p.flatness_after_db * 100.0).round() / 100.0,
                    "avgSnrDb": (p.avg_snr_db * 10.0).round() / 10.0,
                    "bandCount": p.filter.bands.len(),
                    "simulated": p.simulated,
                    "valid": p.valid,
                })
            })
            .collect();
        json!({
            "running": self.running,
            "phase": self.phase,
            "progressPct": (self.progress_pct * 10.0).round() / 10.0,
            "currentHz": (self.current_hz * 10.0).round() / 10.0,
            "currentStep": self.current_step,
            "totalSteps": self.total_steps,
            "micLevelPct": (self.mic_level_pct * 10.0).round() / 10.0,
            "deviceId": self.device_id,
            "deviceLabel": self.device_label,
            "compEnabled": self.comp_enabled,
            "hasProfile": self.active_profile.is_some(),
            "simulated": self.simulated,
            "motorKey": self.motor_key,
            "motorLabel": self.motor_label,
            "amplitudeA": self.config.amplitude_a,
            "maxBoostDb": self.config.max_boost_db,
            "maxCutDb": self.config.max_cut_db,
            "config": self.config,
            "livePoints": self.live_points,
            "profile": self.active_profile,
            "savedProfiles": saved,
            "error": self.last_error,
        })
    }
}

impl super::RtlinkDaemonState {
    pub(super) fn current_acoustic_motor_identity(&self) -> (String, String) {
        if let Some(uid) = self.active_mcu_uid.as_deref().filter(|s| !s.is_empty()) {
            let key = format!("uid:{uid}");
            let short_uid = if uid.len() > 8 {
                &uid[uid.len() - 8..]
            } else {
                uid
            };
            let label = match self
                .active_device_label
                .as_deref()
                .filter(|s| !s.is_empty())
            {
                Some(lbl) => format!("{lbl} ({short_uid})"),
                None => format!("{} ({short_uid})", self.profile.name),
            };
            return (key, label);
        }
        if self.transport == "virtual" {
            return ("virtual:motor".into(), "虚拟电机".into());
        }
        let model = self.device_model_key();
        (format!("model:{model}"), self.profile.name.clone())
    }

    pub(super) fn sync_acoustic_comp_to_audio(&mut self) {
        let active = self.acoustic.active_filter();
        self.audio.set_acoustic_comp(active.clone());
        let per_key = self.acoustic.saved_filter_map();
        self.ensemble.set_acoustic_comp(active.as_ref(), &per_key);
    }

    pub(super) fn sync_active_acoustic_profile(&mut self) {
        let (key, label) = self.current_acoustic_motor_identity();
        self.acoustic.set_motor_identity(key, label);
        self.sync_acoustic_comp_to_audio();
    }

    #[allow(clippy::type_complexity)]
    pub(super) fn prepare_acoustic_start(
        &mut self,
        params: &Value,
    ) -> Result<(String, bool, bool, String, String, bool), String> {
        if !self.connected {
            return Err("尚未连接设备, 无法执行声学辨识".into());
        }
        if self.gravity_running()
            || self.sysid_running()
            || self.waveform_running
            || self.manual_ramp.running
            || self.trajectory.running
            || self.feedback_calibrating()
            || self.running_calibration().is_some()
        {
            return Err("请先停止正在执行的控制或校准流程".into());
        }
        let simulated = self.transport == "virtual";
        if !simulated && !self.supports_pcm_audio() {
            return Err("当前固件或连接方式不支持扫频激励, 请使用 J-Link / ABD-FOC EtherCAT / CAN-FD 并烧录最新固件".into());
        }
        let limit_a = self.midi_current_limit_a();
        self.acoustic.apply_params(params, limit_a);
        self.midi.stop();
        self.midi.live_all_off();
        self.band.stop();
        self.audio.stop();
        let (motor_key, motor_label) = self.current_acoustic_motor_identity();
        let auto_disable = !self.is_drive_enabled()
            && self.rxpdo_values.get("controlword").and_then(super::as_f64) != Some(15.0);
        let need_devices = !simulated && self.audio.live_devices.is_empty();
        Ok((
            self.acoustic.device_id.clone(),
            need_devices,
            simulated,
            motor_key,
            motor_label,
            auto_disable,
        ))
    }

    pub(super) fn begin_acoustic_run(
        &mut self,
        mic: Option<MicCapture>,
        simulated: bool,
        motor_key: String,
        motor_label: String,
        auto_disable: bool,
    ) -> Result<(), String> {
        if let Err(e) = self.auto_enable_drive_safely() {
            drop_mic_async(mic);
            return Err(e);
        }
        let sweep_gen =
            self.acoustic
                .begin_run(mic, simulated, motor_key, motor_label, auto_disable);
        if !simulated {
            self.audio.start_sweep(
                sweep_gen,
                self.acoustic.config.amplitude_a,
                self.acoustic.config.axis_mode,
            );
        }
        let mode_str = if simulated {
            "虚拟模型"
        } else {
            "实测麦克风"
        };
        self.push_log(
            "info",
            super::records::log::LogSource::Sound,
            format!(
                "开始声学辨识 ({mode_str} · {:.0}~{:.0} Hz · {} 点 · {:.2} A)",
                self.acoustic.config.start_hz,
                self.acoustic.config.end_hz,
                self.acoustic.config.points,
                self.acoustic.config.amplitude_a
            ),
        );
        Ok(())
    }

    pub(super) fn stop_acoustic_cal(&mut self, restore_drive: bool) {
        let was_running = self.acoustic.stop();
        self.audio.stop_sweep();
        if restore_drive && was_running && self.acoustic.auto_disable_drive {
            self.acoustic.auto_disable_drive = false;
            self.auto_disable_drive_if_pending();
        } else if !was_running {
            self.acoustic.auto_disable_drive = false;
        }
    }

    pub(super) fn tick_acoustic_cal(&mut self) {
        if !self.acoustic.running {
            return;
        }
        if !self.connected {
            self.stop_acoustic_cal(false);
            self.revision += 1;
            return;
        }
        match self.acoustic.tick(self.is_drive_enabled()) {
            AcousticTickOutcome::None => {}
            AcousticTickOutcome::Progress => {
                self.revision += 1;
            }
            AcousticTickOutcome::Finished(profile) => {
                self.audio.stop_sweep();
                if self.acoustic.auto_disable_drive {
                    self.acoustic.auto_disable_drive = false;
                    self.auto_disable_drive_if_pending();
                }
                self.sync_acoustic_comp_to_audio();
                self.record_acoustic_prefs(false);
                self.push_log(
                    "info",
                    super::records::log::LogSource::Sound,
                    format!(
                        "声学辨识完成: 平直度 ±{:.1} → ±{:.1} dB · 共振峰 {} 个 · {} 段补偿{}",
                        profile.flatness_before_db,
                        profile.flatness_after_db,
                        profile.resonances.len(),
                        profile.filter.bands.len(),
                        if self.acoustic.comp_enabled {
                            " (已启用声学补偿)"
                        } else {
                            ""
                        }
                    ),
                );
                self.revision += 1;
            }
            AcousticTickOutcome::Failed(err) => {
                self.audio.stop_sweep();
                if self.acoustic.auto_disable_drive {
                    self.acoustic.auto_disable_drive = false;
                    self.auto_disable_drive_if_pending();
                }
                self.push_log(
                    "warn",
                    super::records::log::LogSource::Sound,
                    format!("声学辨识失败: {err}"),
                );
                self.revision += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{RtlinkDaemonState, execute_state_action};
    use super::*;

    #[test]
    fn virtual_acoustic_sweep_completes_refits_and_toggles_comp() {
        let mut state = RtlinkDaemonState::new(None, None);
        state.transport = "virtual".into();
        state.connected = true;
        state.rxpdo_values.insert("controlword".into(), json!(15));
        state
            .txpdo_values
            .insert("statusword".into(), f64::from(0x0027));

        let start = execute_state_action(
            &mut state,
            "acoustic.start",
            &json!({
                "points": 16,
                "amplitudeA": 0.4,
                "targetCurve": "flat",
                "maxBoostDb": 7.0,
                "maxCutDb": 14.0
            }),
        )
        .unwrap();
        assert_eq!(start["sound"]["acoustic"]["running"], true);
        assert_eq!(start["sound"]["acoustic"]["simulated"], true);

        let mut steps = 0usize;
        while state.acoustic.running && steps < 40 {
            if state.acoustic.noise_rms.is_none() {
                state.acoustic.started_at = Some(Instant::now() - Duration::from_secs(1));
            }
            state.acoustic.sim_last_step_at = Some(Instant::now() - Duration::from_secs(1));
            state.tick_acoustic_cal();
            steps += 1;
        }
        assert!(!state.acoustic.running, "sweep must finish");
        let prof = state
            .acoustic
            .active_profile
            .as_ref()
            .expect("profile must be generated");
        assert!(prof.valid);
        assert_eq!(prof.points.len(), 16);
        assert!(prof.flatness_after_db < prof.flatness_before_db * 0.6);
        assert!(state.acoustic.comp_enabled);
        assert!(state.acoustic.active_filter().is_some());

        let toggle_off = execute_state_action(
            &mut state,
            "acoustic.toggle_comp",
            &json!({"enabled": false}),
        )
        .unwrap();
        assert_eq!(toggle_off["sound"]["acoustic"]["compEnabled"], false);
        assert!(state.acoustic.active_filter().is_none());

        execute_state_action(
            &mut state,
            "acoustic.set_params",
            &json!({"targetCurve": "vocal", "maxBoostDb": 5.0}),
        )
        .unwrap();
        assert_eq!(
            state.acoustic.active_profile.as_ref().unwrap().target_curve,
            AcousticTargetCurve::Vocal
        );

        let key = state.acoustic.motor_key.clone();
        execute_state_action(
            &mut state,
            "acoustic.delete_profile",
            &json!({"motorKey": key}),
        )
        .unwrap();
        assert!(state.acoustic.active_profile.is_none());
    }

    #[test]
    fn audio_stream_pulls_sweep_over_pdo_and_prefs_persist_per_motor() {
        let cfg = AcousticSweepConfig {
            points: 16,
            step_ms: 80,
            guard_ms: 20,
            noise_floor_ms: 160,
            amplitude_a: 0.4,
            ..AcousticSweepConfig::default()
        };
        let mut host = super::super::audio_stream::AudioStreamHost::default();
        host.start_sweep(
            AcousticSweepGenerator::new(SOUND_PCM_SAMPLE_RATE_HZ, cfg),
            cfg.amplitude_a,
            cfg.axis_mode,
        );
        assert!(host.is_sweep_active());
        assert!(host.has_pdo_stream_work());

        let mut now = Instant::now();
        let mut active_packets = 0usize;
        let mut stop_seen = false;
        for _ in 0..3000 {
            now += Duration::from_millis(1);
            if let Some(pkt) =
                host.pull_pcm_pdo_packet(now, true, 1.0, SoundAxisMode::Q, false, 5.0)
            {
                let hdr = pkt[6];
                let active_bit = (hdr >> 5) & 1;
                if active_bit == 1 {
                    active_packets += 1;
                } else {
                    stop_seen = true;
                    break;
                }
            }
        }
        assert!(
            active_packets > 200,
            "expected sweep packets, got {active_packets}"
        );
        assert!(stop_seen, "expected clean stop packet at sweep end");

        let tmp =
            std::env::temp_dir().join(format!("rtlink_acoustic_prefs_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        {
            let mut s1 = RtlinkDaemonState::initialize_with_prefs(None, None, Some(tmp.clone()));
            s1.transport = "virtual".into();
            s1.connected = true;
            s1.active_mcu_uid = Some("UID-NEO-001".into());
            s1.active_device_label = Some("NEO-1".into());
            s1.sync_active_acoustic_profile();
            s1.rxpdo_values.insert("controlword".into(), json!(15));
            s1.txpdo_values
                .insert("statusword".into(), f64::from(0x0027));
            execute_state_action(&mut s1, "acoustic.start", &json!({"points": 16})).unwrap();
            for _ in 0..40 {
                if !s1.acoustic.running {
                    break;
                }
                if s1.acoustic.noise_rms.is_none() {
                    s1.acoustic.started_at = Some(Instant::now() - Duration::from_secs(1));
                }
                s1.acoustic.sim_last_step_at = Some(Instant::now() - Duration::from_secs(1));
                s1.tick_acoustic_cal();
            }
            assert!(!s1.acoustic.running);
            assert!(s1.acoustic.comp_enabled);
            s1.flush_prefs();
        }
        {
            let mut s2 = RtlinkDaemonState::initialize_with_prefs(None, None, Some(tmp.clone()));
            s2.active_mcu_uid = Some("UID-NEO-001".into());
            s2.active_device_label = Some("NEO-1".into());
            s2.sync_active_acoustic_profile();
            assert!(s2.acoustic.comp_enabled);
            let prof = s2
                .acoustic
                .active_profile
                .as_ref()
                .expect("saved profile must reload by mcu uid");
            assert_eq!(prof.motor_key, "uid:UID-NEO-001");
            assert!(s2.acoustic.active_filter().is_some());
        }
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn fast_and_full_acoustic_snapshots_preserve_exact_slider_parameters() {
        let mut state = RtlinkDaemonState::new(None, None);
        let fast_reply = execute_state_action(
            &mut state,
            "acoustic.set_params",
            &json!({
                "amplitudeA": 0.7491,
                "maxBoostDb": 7.542,
                "maxCutDb": 14.128,
                "fast": true
            }),
        )
        .unwrap();
        let fast_ac = &fast_reply["sound"]["acoustic"];
        let full_state = state.build_full_state();
        let full_ac = &full_state["sound"]["acoustic"];
        for (key, expected) in [
            ("amplitudeA", 0.7491),
            ("maxBoostDb", 7.542),
            ("maxCutDb", 14.128),
        ] {
            assert_eq!(fast_ac[key].as_f64(), Some(expected), "fast {key}");
            assert_eq!(full_ac[key].as_f64(), Some(expected), "full {key}");
            assert_eq!(
                full_ac["config"][key].as_f64(),
                Some(expected),
                "full config {key}"
            );
        }
    }
}
