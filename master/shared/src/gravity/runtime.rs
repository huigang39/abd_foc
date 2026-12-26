use super::{
    FULL_TURN_BINS, GravityCompRunner, GravityIdMode, GravityIdRunner, GravityModel, IdStepOutcome,
};
use serde_json::{Value, json};

enum Task {
    Idle,
    Identifying(Box<GravityIdRunner>),
    Compensating(GravityCompRunner),
}

pub enum GravityStep {
    Command { target: f64, waypoint_changed: bool },
    Completed(GravityModel),
}

pub struct GravityRuntime {
    pub mode: GravityIdMode,
    pub reference_rad: Option<f64>,
    pub swing_deg: f64,
    pub ramp_velocity_rad_s: f64,
    pub hold_s: f64,
    pub damping: f64,
    pub max_effort: f64,
    pub manual_sin: f64,
    pub manual_cos: f64,
    pub model: Option<GravityModel>,
    pub pending_model: Option<GravityModel>,
    task: Task,
    pub current_effort: f64,
}

impl Default for GravityRuntime {
    fn default() -> Self {
        Self {
            mode: GravityIdMode::FullTurn,
            reference_rad: None,
            swing_deg: 45.0,
            ramp_velocity_rad_s: 0.25,
            hold_s: 1.2,
            damping: 0.15,
            max_effort: 10.0,
            manual_sin: 0.0,
            manual_cos: 0.0,
            model: None,
            pending_model: None,
            task: Task::Idle,
            current_effort: 0.0,
        }
    }
}

impl GravityRuntime {
    pub fn running(&self) -> bool {
        !matches!(self.task, Task::Idle)
    }

    pub fn identifying(&self) -> bool {
        matches!(self.task, Task::Identifying(_))
    }

    pub fn compensating(&self) -> bool {
        matches!(self.task, Task::Compensating(_))
    }

    pub fn stop(&mut self) {
        self.task = Task::Idle;
        self.current_effort = 0.0;
    }

    pub fn set_params(&mut self, params: &Value) {
        if let Some(mode) = params
            .get("idMode")
            .and_then(Value::as_str)
            .and_then(GravityIdMode::parse)
        {
            self.mode = mode;
        }
        if let Some(v) = params.get("swingDeg").and_then(crate::json_number) {
            self.swing_deg = v.clamp(10.0, 150.0);
        }
        if let Some(v) = params.get("rampVelocityRadS").and_then(crate::json_number) {
            self.ramp_velocity_rad_s = v.clamp(0.05, 1.5);
        }
        if let Some(v) = params.get("holdSeconds").and_then(crate::json_number) {
            self.hold_s = v.clamp(0.5, 5.0);
        }
        if let Some(v) = params.get("damping").and_then(crate::json_number) {
            self.damping = v.clamp(0.0, 20.0);
        }
        if let Some(v) = params.get("maxEffort").and_then(crate::json_number) {
            self.max_effort = v.clamp(0.1, 300.0);
        }
        if let Some(v) = params.get("sinCoeff").and_then(crate::json_number) {
            self.manual_sin = v.clamp(-300.0, 300.0);
        }
        if let Some(v) = params.get("cosCoeff").and_then(crate::json_number) {
            self.manual_cos = v.clamp(-300.0, 300.0);
        }
    }

    pub fn prepare(
        &self,
        reference: Option<f64>,
        position: f64,
    ) -> Result<GravityIdRunner, String> {
        let mut runner = match self.mode {
            GravityIdMode::FullTurn => {
                GravityIdRunner::full_turn(reference.unwrap_or(position), self.ramp_velocity_rad_s)
            }
            GravityIdMode::Swing => GravityIdRunner::new(
                reference.unwrap_or(position),
                self.swing_deg,
                self.ramp_velocity_rad_s,
                self.hold_s,
            ),
        };
        runner.start_at(position)?;
        Ok(runner)
    }

    pub fn start_identification(&mut self, runner: GravityIdRunner) {
        if runner.mode() == GravityIdMode::Swing || self.reference_rad.is_none() {
            self.reference_rad = Some(runner.center_rad);
        }
        self.pending_model = None;
        self.task = Task::Identifying(Box::new(runner));
    }

    pub fn start_compensation(&mut self, initial_effort: f64) {
        self.task = Task::Compensating(GravityCompRunner::new(initial_effort, self.max_effort));
    }

    pub fn confirm(&mut self) -> Result<GravityModel, String> {
        let model = self
            .pending_model
            .take()
            .ok_or("当前没有待确认的重力辨识模型")?;
        self.model = Some(model);
        self.manual_sin = model.sin_coeff;
        self.manual_cos = model.cos_coeff;
        Ok(model)
    }

    pub fn step(
        &mut self,
        dt: f64,
        position: f64,
        velocity: f64,
        feedback: Option<f64>,
    ) -> Result<GravityStep, String> {
        if let Task::Identifying(runner) = &mut self.task {
            let previous = runner.waypoint_index();
            return match runner.step(dt, Some(position), velocity, feedback) {
                IdStepOutcome::Running(target) => Ok(GravityStep::Command {
                    target,
                    waypoint_changed: runner.waypoint_index() != previous,
                }),
                IdStepOutcome::Completed(model) => {
                    self.stop();
                    self.pending_model = Some(model);
                    Ok(GravityStep::Completed(model))
                }
                IdStepOutcome::Failed(reason) => Err(reason),
            };
        }
        let model = self.active_model().ok_or("缺少有效的重力模型")?;
        let Task::Compensating(runner) = &mut self.task else {
            return Err("缺少补偿任务".into());
        };
        let target = runner.step(
            dt,
            model,
            self.damping,
            self.max_effort,
            Some(position),
            velocity,
        )?;
        self.current_effort = target;
        Ok(GravityStep::Command {
            target,
            waypoint_changed: false,
        })
    }

    pub fn active_model(&self) -> Option<GravityModel> {
        let candidate = GravityModel {
            sin_coeff: self.manual_sin,
            cos_coeff: self.manual_cos,
            bias: self.model.map_or(0.0, |m| m.bias),
            fit_rms: self.model.map_or(0.0, |m| m.fit_rms),
            sample_count: self.model.map_or(0, |m| m.sample_count),
        };
        if candidate.is_valid() {
            Some(candidate)
        } else {
            self.model.filter(|m| m.is_valid())
        }
    }

    pub fn to_json(&self, effort_unit: &str) -> Value {
        let phase = match self.task {
            Task::Identifying(_) => "identifying",
            Task::Compensating(_) => "compensating",
            Task::Idle if self.pending_model.is_some() => "pending_confirm",
            Task::Idle => "idle",
        };
        let (id_mode, progress_pct, wp, total_wp, swept_deg) =
            if let Task::Identifying(r) = &self.task {
                let wp = match r.mode() {
                    GravityIdMode::FullTurn => r.waypoint_index().min(r.total_waypoints()),
                    GravityIdMode::Swing => (r.waypoint_index() + 1).min(r.total_waypoints()),
                };
                (
                    r.mode(),
                    r.progress_pct(),
                    wp,
                    r.total_waypoints(),
                    r.swept_deg(),
                )
            } else {
                let total = match self.mode {
                    GravityIdMode::FullTurn => FULL_TURN_BINS,
                    GravityIdMode::Swing => 13,
                };
                (self.mode, 0, 0, total, 0.0)
            };
        let active = self.active_model();
        let shown_model = if self.running() {
            active
        } else {
            self.pending_model.or(active)
        };
        json!({
            "phase": phase,
            "idMode": id_mode.as_str(),
            "hasReference": self.reference_rad.is_some(),
            "referenceRad": self.reference_rad,
            "zeroAngleRad": shown_model.map(GravityModel::zero_angle_rad),
            "swingDeg": self.swing_deg,
            "rampVelocityRadS": self.ramp_velocity_rad_s,
            "holdSeconds": self.hold_s,
            "progressPct": progress_pct,
            "sweptDeg": swept_deg,
            "waypoint": wp,
            "totalWaypoints": total_wp,
            "hasModel": active.is_some(),
            "sinCoeff": self.manual_sin,
            "cosCoeff": self.manual_cos,
            "damping": self.damping,
            "maxEffort": self.max_effort,
            "currentEffort": self.current_effort,
            "effortUnit": effort_unit,
            "amplitude": shown_model.map(GravityModel::amplitude),
            "fitRms": shown_model.filter(|m| m.sample_count > 0).map(|m| m.fit_rms),
            "sampleCount": shown_model.map(|m| m.sample_count)
        })
    }
}
