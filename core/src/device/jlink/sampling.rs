use super::{
    ffi::{HssBlock, Jlink},
    hss::Stream,
};
use crate::{MemoryVariable, Sample, SamplingStatus, ScalarType, VariableReading};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

struct Field {
    name: String,
    variable: Option<Arc<MemoryVariable>>,
    address: u32,
    scalar: ScalarType,
    offset: usize,
}

pub(super) struct Plan {
    fields: Vec<Field>,
    pub(super) blocks: Vec<HssBlock>,
    pub(super) size: usize,
}

impl Plan {
    pub(super) fn new(
        base: u32,
        mailbox_size: usize,
        channels: &[String],
        variables: &[Arc<MemoryVariable>],
    ) -> Result<Self, String> {
        let mut fields = Vec::new();
        for name in channels {
            let (offset, scalar) = match name.as_str() {
                "output_rpm" => (152, ScalarType::F32),
                "iq_a" => (156, ScalarType::F32),
                "bus_v" => (168, ScalarType::F32),
                "motor_position_rad" => (140, ScalarType::F32),
                "output_position_rad" => (148, ScalarType::F32),
                "electromagnetic_torque_nm" => (160, ScalarType::F32),
                "load_torque_nm" => (164, ScalarType::F32),
                "inverter_temperature_c" => (172, ScalarType::F32),
                "motor_temperature_c" => (176, ScalarType::F32),
                "mcu_command_speed_rpm" => (240, ScalarType::F32),
                "mcu_command_iq_a" => (244, ScalarType::F32),
                "mcu_command_mode" => (250, ScalarType::I8),
                "mcu_command_controlword" => (248, ScalarType::U16),
                "mcu_command_sequence" => (228, ScalarType::U32),
                "mcu_command_live" => (236, ScalarType::U32),
                _ => continue,
            };
            if offset as usize + scalar.size() > mailbox_size {
                continue;
            }
            fields.push(Field {
                name: name.clone(),
                variable: None,
                address: base + offset,
                scalar,
                offset: 0,
            });
        }
        if fields.iter().any(|f| {
            matches!(
                f.name.as_str(),
                "motor_position_rad"
                    | "output_position_rad"
                    | "electromagnetic_torque_nm"
                    | "load_torque_nm"
                    | "inverter_temperature_c"
                    | "motor_temperature_c"
            )
        }) {
            fields.push(Field {
                name: "valid".into(),
                variable: None,
                address: base + 124,
                scalar: ScalarType::U32,
                offset: 0,
            });
        }
        for variable in variables {
            let address = variable.address;
            if address == 0 || address.checked_add(variable.scalar.size() as u32).is_none() {
                return Err(format!("HSS 变量 {} 的地址无效", variable.name));
            }
            fields.push(Field {
                name: String::new(),
                variable: Some(variable.clone()),
                address,
                scalar: variable.scalar,
                offset: 0,
            });
        }
        fields.sort_by_key(|field| field.address);
        let mut blocks = Vec::new();
        let mut size = 0;
        let mut first = 0;
        while first < fields.len() {
            let start = fields[first].address & !3;
            let mut end = fields[first]
                .address
                .checked_add(fields[first].scalar.size() as u32 + 3)
                .ok_or("HSS 地址溢出")?
                & !3;
            let mut last = first + 1;
            while last < fields.len() && fields[last].address & !3 <= end {
                let limit = fields[last]
                    .address
                    .checked_add(fields[last].scalar.size() as u32 + 3)
                    .ok_or("HSS 地址溢出")?
                    & !3;
                if limit - start > 256 {
                    break;
                }
                end = end.max(limit);
                last += 1;
            }
            blocks.push(HssBlock::new(start, end - start)?);
            for field in &mut fields[first..last] {
                field.offset = size + (field.address - start) as usize;
            }
            size += (end - start) as usize;
            first = last;
        }
        if fields.is_empty() {
            return Err("请先在示波器中选择采样通道".into());
        }
        Ok(Self {
            fields,
            blocks,
            size,
        })
    }

    pub(super) fn decode(&self, at: Instant, bytes: &[u8]) -> Sample {
        let mut sample = Sample {
            captured_at: Some(at),
            iq_a: f64::NAN,
            speed_rpm: f64::NAN,
            target_rpm: f64::NAN,
            bus_v: f64::NAN,
            motor_position_rad: f64::NAN,
            output_position_rad: f64::NAN,
            ..Sample::default()
        };
        let mut readings = Vec::new();
        let mut valid = 0u8;
        for field in &self.fields {
            let value = field
                .scalar
                .decode(
                    &bytes[field.offset..],
                    field.variable.as_ref().is_none_or(|v| v.little_endian),
                )
                .unwrap_or(f64::NAN);
            if let Some(variable) = &field.variable {
                readings.push(VariableReading {
                    variable: variable.clone(),
                    value,
                });
                continue;
            }
            let optional = value.is_finite().then_some(value);
            match field.name.as_str() {
                "valid" => valid = (value as u32 >> 24) as u8,
                "output_rpm" => sample.speed_rpm = value / super::RPM_TO_RAD,
                "iq_a" => sample.iq_a = value,
                "bus_v" => sample.bus_v = value,
                "motor_position_rad" => sample.motor_position_rad = value,
                "output_position_rad" => {
                    sample.position_rad = optional;
                    sample.output_position_rad = value;
                }
                "electromagnetic_torque_nm" => sample.electromagnetic_torque_nm = optional,
                "load_torque_nm" => sample.load_torque_nm = optional,
                "inverter_temperature_c" => sample.inverter_temperature_c = optional,
                "motor_temperature_c" => sample.motor_temperature_c = optional,
                "mcu_command_speed_rpm" => {
                    sample.command_speed_rpm = optional.map(|v| v / super::RPM_TO_RAD);
                    sample.target_rpm = value / super::RPM_TO_RAD;
                }
                "mcu_command_iq_a" => sample.command_iq_a = optional,
                "mcu_command_mode" => sample.command_mode = optional.map(|v| v as i8),
                "mcu_command_controlword" => {
                    sample.command_controlword = optional.map(|v| v as u16)
                }
                "mcu_command_sequence" => sample.command_sequence = optional.map(|v| v as u32),
                "mcu_command_live" => sample.command_live = optional.map(|v| v as u32 & 2 != 0),
                _ => {}
            }
        }
        if valid & 1 == 0 && self.fields.iter().any(|f| f.name == "motor_position_rad") {
            sample.motor_position_rad = f64::NAN;
        }
        if valid & 2 == 0 {
            sample.position_rad = None;
            sample.output_position_rad = f64::NAN;
        }
        if valid & 4 == 0 {
            sample.load_torque_nm = None;
        }
        if valid & 128 == 0 {
            sample.electromagnetic_torque_nm = None;
        }
        if valid & 32 == 0 {
            sample.inverter_temperature_c = None;
        }
        if valid & 64 == 0 {
            sample.motor_temperature_c = None;
        }
        sample.variables = readings.into();
        sample
    }

    fn complete(&self, sample: &mut Sample, feedback: &Sample) {
        let selected = |name: &str| self.fields.iter().any(|field| field.name == name);
        if !selected("output_rpm") {
            sample.speed_rpm = feedback.speed_rpm;
        }
        if !selected("iq_a") {
            sample.iq_a = feedback.iq_a;
        }
        if !selected("bus_v") {
            sample.bus_v = feedback.bus_v;
        }
        if !selected("output_position_rad") {
            sample.position_rad = feedback.position_rad;
            sample.output_position_rad = feedback.output_position_rad;
        }
        if !selected("electromagnetic_torque_nm") {
            sample.electromagnetic_torque_nm = feedback.electromagnetic_torque_nm;
        }
        if !selected("load_torque_nm") {
            sample.load_torque_nm = feedback.load_torque_nm;
        }
        if !selected("inverter_temperature_c") {
            sample.inverter_temperature_c = feedback.inverter_temperature_c;
        }
        if !selected("motor_temperature_c") {
            sample.motor_temperature_c = feedback.motor_temperature_c;
        }
        if !selected("mcu_command_speed_rpm") {
            sample.command_speed_rpm = feedback.command_speed_rpm;
            sample.target_rpm = feedback.target_rpm;
        }
        if !selected("mcu_command_iq_a") {
            sample.command_iq_a = feedback.command_iq_a;
        }
        if !selected("mcu_command_mode") {
            sample.command_mode = feedback.command_mode;
        }
        if !selected("mcu_command_controlword") {
            sample.command_controlword = feedback.command_controlword;
        }
        if !selected("mcu_command_sequence") {
            sample.command_sequence = feedback.command_sequence;
        }
        if !selected("mcu_command_live") {
            sample.command_live = feedback.command_live;
        }
        sample.command_position_rad = feedback.command_position_rad;
        sample.command_torque_nm = feedback.command_torque_nm;
        if !selected("motor_position_rad") {
            sample.motor_position_rad = feedback.motor_position_rad;
        }
        sample.temperature_protection = feedback.temperature_protection;
        sample.temperature_warnings = feedback.temperature_warnings;
        sample.device_sequence = feedback.device_sequence;
        sample.device_time_us = feedback.device_time_us;
    }
}

pub(super) struct Sampler {
    pub high_speed: Option<bool>,
    pub hz: u32,
    pub status: SamplingStatus,
    pub channels: Vec<String>,
    pub variables: Vec<Arc<MemoryVariable>>,
    pub dirty: bool,
    plan: Option<Plan>,
    stream: Option<Stream>,
    samples: Vec<Sample>,
    attempt_at: Option<Instant>,
    received_at: Option<Instant>,
    latest_variables: Arc<[VariableReading]>,
    pending_feedback: Option<Sample>,
}

impl Default for Sampler {
    fn default() -> Self {
        Self {
            high_speed: None,
            hz: crate::DEFAULT_SAMPLE_RATE_HZ,
            status: SamplingStatus::default(),
            channels: ["iq_a", "output_rpm", "bus_v"].map(str::to_owned).to_vec(),
            variables: Vec::new(),
            dirty: true,
            plan: None,
            stream: None,
            samples: Vec::new(),
            attempt_at: None,
            received_at: None,
            latest_variables: Arc::default(),
            pending_feedback: None,
        }
    }
}

impl Sampler {
    pub fn active(&self) -> bool {
        self.stream.is_some()
    }

    pub fn stop(&mut self, link: &mut Jlink) {
        if let Err(error) = link.hss_stop() {
            self.status.warning = Some(error);
        }
        self.stream = None;
        self.plan = None;
        self.latest_variables = Arc::default();
        self.pending_feedback = None;
        self.status.hss = false;
    }

    pub fn service(&mut self, link: &mut Jlink, base: u32, mailbox_size: usize) {
        if self.dirty {
            if self
                .attempt_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(200))
            {
                return;
            }
            self.stop(link);
            self.dirty = false;
            self.status = SamplingStatus {
                requested_hz: self.hz,
                ..Default::default()
            };
            if !self.high_speed.unwrap_or(self.hz > 1000) {
                return;
            }
            self.attempt_at = Some(Instant::now());
            let result = (|| {
                let plan = Plan::new(base, mailbox_size, &self.channels, &self.variables)?;
                let started = Instant::now();
                let (active_hz, period) = super::tuning::descend(
                    &super::tuning::rate_ladder(self.hz),
                    |hz| link.hss_start(&plan.blocks, hz),
                )?;
                self.status.active_hz = active_hz;
                self.stream = Some(Stream::new(plan.size, period, started)?);
                self.status.hss = true;
                self.status.channels = plan
                    .fields
                    .iter()
                    .filter(|field| field.name != "valid")
                    .count();
                self.plan = Some(plan);
                self.received_at = Some(started);
                Ok::<_, String>(())
            })();
            if let Err(error) = result {
                self.stop(link);
                self.status.warning = Some(format!("{error} 当前改用 DMR(内存直读)"));
            }
        }
        let (Some(stream), Some(plan)) = (&mut self.stream, &self.plan) else {
            return;
        };
        let before = stream.clock.frames;
        let started = Instant::now();
        let result = loop {
            let result = stream.read(
                |bytes| link.hss_read(bytes),
                |at, bytes| {
                    self.samples.push(plan.decode(at, bytes));
                    Ok(())
                },
            );
            if !matches!(result, Ok(true)) || started.elapsed() >= Duration::from_millis(2) {
                break result;
            }
        };
        self.status.frames = stream.clock.frames;
        self.status.actual_hz = stream.clock.actual_hz();
        self.status.long_intervals = stream.clock.long_intervals;
        self.status.max_interval_us = stream.clock.max_interval_us;
        self.status.bytes = stream.received_bytes;
        if stream.clock.frames > self.status.active_hz as u64 {
            self.status.warning = (self.status.actual_hz < f64::from(self.status.active_hz) * 0.9).then(|| format!(
                "目标 {} Hz, 探针实际约 {:.0} Hz. 可减少通道, 或在连接稳定的前提下提高 SWD 速度",
                self.status.active_hz, self.status.actual_hz
            ));
        }
        if let Some(sample) = self.samples.last() {
            self.latest_variables = sample.variables.clone();
        }
        if stream.clock.frames > before {
            self.received_at = Some(Instant::now());
        }
        let error = result.err().or_else(|| {
            self.received_at
                .filter(|at| at.elapsed() > Duration::from_secs(1))
                .map(|_| "HSS 超过 1 秒没有新数据".to_owned())
        });
        if let Some(error) = error {
            self.stop(link);
            self.status.warning = Some(format!("{error} 当前改用 DMR(内存直读)"));
        }
    }

    pub fn capture_feedback(&mut self, feedback: &Sample) {
        if self.active() {
            self.pending_feedback = Some(feedback.clone());
        }
    }

    pub fn take(&mut self) -> Option<Vec<Sample>> {
        if let (Some(plan), Some(sample)) = (&self.plan, self.samples.last_mut())
            && let Some(feedback) = self.pending_feedback.take()
        {
            plan.complete(sample, &feedback);
        }
        (self.active() || !self.samples.is_empty()).then(|| std::mem::take(&mut self.samples))
    }

    pub fn latest_variables(&self) -> Arc<[VariableReading]> {
        self.latest_variables.clone()
    }
}
