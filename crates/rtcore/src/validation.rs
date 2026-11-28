use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}
#[derive(Clone, Debug)]
pub struct Issue {
    pub section: Section,
    pub field: &'static str,
    pub severity: Severity,
    pub message: String,
}
pub fn validate(project: &Project) -> Vec<Issue> {
    if project.configuration.is_some() {
        return crate::configuration_validation::validate(project);
    }
    let mut result = Vec::new();
    let mut error = |condition: bool, section, field, message: &str| {
        if condition {
            result.push(Issue {
                section,
                field,
                severity: Severity::Error,
                message: message.into(),
            });
        }
    };
    let invalid = |v: f64| !v.is_finite() || v <= 0.0;
    error(
        project.schema_version != 1,
        Section::Overview,
        "schema_version",
        crate::tr!("validation.unsupported_schema"),
    );
    error(
        project.name.trim().is_empty(),
        Section::Overview,
        "name",
        crate::tr!("validation.project_name_required"),
    );
    let t = &project.target;
    error(
        t.mcu.trim().is_empty(),
        Section::Target,
        "target.mcu",
        crate::tr!("validation.target_mcu_required"),
    );
    error(
        invalid(t.hse_mhz) || invalid(t.core_mhz),
        Section::Target,
        "target.clock",
        crate::tr!("validation.clock_frequency"),
    );
    error(
        t.flash_kib == 0 || t.ram_kib == 0,
        Section::Target,
        "target.memory",
        crate::tr!("validation.memory_capacity"),
    );
    error(
        t.preset == BoardPreset::NeoH745
            && (t.mcu != "STM32H745IIK6" || t.hse_mhz != 25.0 || t.core_mhz != 400.0),
        Section::Target,
        "target.preset",
        crate::tr!("validation.neo_board_requirements"),
    );
    for address in [&t.cm7_address, &t.cm4_address] {
        error(
            u32::from_str_radix(address.trim_start_matches("0x"), 16).is_err(),
            Section::Target,
            "target.address",
            crate::tr!("validation.image_address_format"),
        );
    }
    error(
        t.cm7_address == t.cm4_address,
        Section::Target,
        "target.address",
        crate::tr!("validation.image_address_overlap"),
    );
    let m = &project.motor;
    error(
        m.name.trim().is_empty(),
        Section::Motor,
        "motor.name",
        crate::tr!("validation.motor_name_required"),
    );
    error(
        m.pole_pairs == 0 || m.pole_pairs > 128,
        Section::Motor,
        "motor.pole_pairs",
        crate::tr!("validation.pole_pair_range"),
    );
    for (v, f, msg) in [
        (
            m.resistance_ohm,
            "motor.resistance",
            crate::tr!("validation.phase_resistance_required"),
        ),
        (
            m.ld_mh,
            "motor.ld",
            crate::tr!("validation.inductance_d_required"),
        ),
        (
            m.lq_mh,
            "motor.lq",
            crate::tr!("validation.inductance_q_required"),
        ),
        (
            m.rated_current_a,
            "motor.rated_current",
            crate::tr!("validation.rated_current_required"),
        ),
        (
            m.peak_current_a,
            "motor.peak_current",
            crate::tr!("validation.peak_current_required"),
        ),
        (
            m.max_speed_rpm,
            "motor.max_speed",
            crate::tr!("validation.maximum_motor_speed_required"),
        ),
        (
            m.gear_ratio,
            "motor.gear_ratio",
            crate::tr!("validation.gear_ratio"),
        ),
    ] {
        error(invalid(v), Section::Motor, f, msg);
    }
    error(
        m.rated_current_a > m.peak_current_a,
        Section::Motor,
        "motor.rated_current",
        crate::tr!("validation.rated_exceeds_peak_current"),
    );
    let p = &project.power;
    error(
        p.pwm_hz < 1000 || p.pwm_hz > 100000,
        Section::Power,
        "power.pwm_hz",
        crate::tr!("validation.pwm_frequency_range"),
    );
    error(
        ![p.min_bus_v, p.nominal_bus_v, p.max_bus_v]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0)
            || !(p.min_bus_v < p.nominal_bus_v && p.nominal_bus_v < p.max_bus_v),
        Section::Power,
        "power.bus",
        crate::tr!("validation.bus_voltage_range"),
    );
    error(
        p.deadtime_ns == 0 || p.deadtime_ns as f64 >= 1e9 / p.pwm_hz.max(1) as f64 * 0.1,
        Section::Power,
        "power.deadtime",
        crate::tr!("validation.dead_time"),
    );
    error(
        !(8..=16).contains(&p.adc_bits)
            || invalid(p.adc_reference_v)
            || invalid(p.shunt_mohm)
            || invalid(p.amplifier_gain)
            || invalid(p.bus_divider),
        Section::Power,
        "power.adc",
        crate::tr!("validation.adc_scale"),
    );
    error(
        m.peak_current_a > p.adc_reference_v / (2.0 * p.shunt_mohm * 0.001 * p.amplifier_gain),
        Section::Power,
        "power.range",
        crate::tr!("validation.adc_current_range"),
    );
    let pins = p
        .pwm_pins
        .iter()
        .chain(p.current_pins.iter())
        .chain([&p.bus_pin, &p.gate_pin]);
    let mut seen = std::collections::HashSet::new();
    for pin in pins {
        error(
            pin.trim().is_empty() || !seen.insert(pin.trim().to_uppercase()),
            Section::Power,
            "power.pins",
            crate::tr!("validation.pin_conflict"),
        );
    }
    let f = &project.feedback;
    error(
        !(1..=32).contains(&f.bits) || f.timeout_us == 0 || !f.electrical_offset_rad.is_finite(),
        Section::Feedback,
        "feedback.encoder",
        crate::tr!("validation.encoder_parameters"),
    );
    error(
        f.domain == AngleDomain::OutputMechanical,
        Section::Feedback,
        "feedback.domain",
        crate::tr!("validation.commutation_angle_domain"),
    );
    if f.protocol == EncoderProtocol::Rs485 {
        error(
            f.baud == 0
                || f.frame_bytes == 0
                || u8::from_str_radix(f.request_hex.trim(), 16).is_err(),
            Section::Feedback,
            "feedback.protocol",
            crate::tr!("validation.rs485_parameters"),
        );
        for pin in [&f.tx_pin, &f.rx_pin, &f.de_pin] {
            error(
                pin.trim().is_empty() || !seen.insert(pin.trim().to_uppercase()),
                Section::Feedback,
                "feedback.pins",
                crate::tr!("validation.encoder_pin_conflict"),
            );
        }
    }
    error(
        f.output_enabled && !(1..=32).contains(&f.output_bits),
        Section::Feedback,
        "feedback.output_bits",
        crate::tr!("validation.output_encoder_bits"),
    );
    let c = &project.control;
    error(
        c.current_divider == 0 || c.speed_divider == 0,
        Section::Control,
        "control.divider",
        crate::tr!("validation.loop_dividers"),
    );
    error(
        invalid(c.current_kp) || invalid(c.current_ki),
        Section::Control,
        "control.current_pi",
        crate::tr!("validation.current_pi_gains"),
    );
    error(
        invalid(c.iq_limit_a) || c.iq_limit_a > m.peak_current_a,
        Section::Control,
        "control.iq_limit",
        crate::tr!("validation.current_q_limit"),
    );
    error(
        !c.duty_min.is_finite()
            || !c.duty_max.is_finite()
            || !(0.0 <= c.duty_min && c.duty_min < c.duty_max && c.duty_max <= 1.0),
        Section::Control,
        "control.duty",
        crate::tr!("validation.duty_range"),
    );
    if c.mode == ControlMode::Speed {
        error(
            f.domain != AngleDomain::MotorMechanical,
            Section::Feedback,
            "feedback.domain",
            crate::tr!("validation.pll_angle_domain"),
        );
        error(
            invalid(c.pll_hz) || c.pll_hz >= project.current_hz() / 2.0,
            Section::Control,
            "control.pll",
            crate::tr!("validation.pll_bandwidth"),
        );
        error(
            !c.speed_kp.is_finite()
                || c.speed_kp <= 0.0
                || !c.speed_ki.is_finite()
                || c.speed_ki < 0.0,
            Section::Control,
            "control.speed_pi",
            crate::tr!("validation.speed_pi_gains"),
        );
    }
    let s = &project.safety;
    error(
        invalid(s.overcurrent_a)
            || s.overcurrent_a < c.iq_limit_a
            || s.overcurrent_a > m.peak_current_a,
        Section::Safety,
        "safety.overcurrent",
        crate::tr!("validation.overcurrent_threshold"),
    );
    error(
        invalid(s.calibration_current_a) || s.calibration_current_a > c.iq_limit_a,
        Section::Safety,
        "safety.calibration_current",
        crate::tr!("validation.calibration_current"),
    );
    error(
        invalid(s.overspeed_rpm) || s.overspeed_rpm < m.max_speed_rpm,
        Section::Safety,
        "safety.overspeed",
        crate::tr!("validation.overspeed_threshold"),
    );
    error(
        s.command_timeout_ms == 0 || s.watchdog_ms == 0 || s.offset_duration_ms == 0,
        Section::Safety,
        "safety.timeout",
        crate::tr!("validation.safety_timeouts"),
    );
    let comm = &project.communication;
    error(
        comm.feedback_interval_ms == 0 || comm.feedback_interval_ms >= s.command_timeout_ms,
        Section::Communication,
        "communication.feedback",
        crate::tr!("validation.feedback_interval"),
    );
    error(
        !(1..=16).contains(&comm.trace_channels),
        Section::Communication,
        "communication.channels",
        crate::tr!("validation.capture_channel_range"),
    );
    error(
        comm.interface == CommandInterface::Ethercat
            && (comm.ethercat_cycle_us < 250 || comm.ethercat_cycle_us > 10000),
        Section::Communication,
        "communication.ethercat",
        crate::tr!("validation.ethercat_period"),
    );
    drop(error);
    let mut warning = |condition, section, field, message: &str| {
        if condition {
            result.push(Issue {
                section,
                field,
                severity: Severity::Warning,
                message: message.into(),
            });
        }
    };
    warning(
        project.example,
        Section::Overview,
        "example",
        crate::tr!("validation.example_parameters"),
    );
    warning(
        t.preset == BoardPreset::Custom,
        Section::Target,
        "target.preset",
        crate::tr!("validation.custom_board_adapter"),
    );
    warning(
        !s.hardware_trip,
        Section::Safety,
        "safety.hardware_trip",
        crate::tr!("validation.hardware_shutdown_missing"),
    );
    warning(
        project.build.compiler_path.trim().is_empty(),
        Section::Build,
        "build.compiler",
        crate::tr!("validation.compiler_path_missing"),
    );
    warning(
        project.build.sdk_root.trim().is_empty(),
        Section::Build,
        "build.sdk",
        crate::tr!("validation.stm32_sdk_missing"),
    );
    warning(
        comm.interface == CommandInterface::Ethercat && project.build.ssc_root.trim().is_empty(),
        Section::Build,
        "build.ssc",
        crate::tr!("validation.ssc_source_required"),
    );
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn errors(p: &Project) -> Vec<Issue> {
        validate(p)
            .into_iter()
            .filter(|i| i.severity == Severity::Error)
            .collect()
    }
    #[test]
    fn example_is_complete_but_not_hardware_verified() {
        let p = Project::example();
        assert!(errors(&p).is_empty());
        assert!(validate(&p).iter().any(|i| i.field == "example"));
    }
    #[test]
    fn new_project_requires_actual_motor_parameters() {
        assert!(errors(&Project::new_project()).len() >= 7);
    }
    #[test]
    fn electrical_angle_cannot_feed_mechanical_speed_pll() {
        let mut p = Project::example();
        p.feedback.domain = AngleDomain::Electrical;
        assert!(errors(&p).iter().any(|i| i.field == "feedback.domain"));
        p.control.mode = ControlMode::Current;
        assert!(!errors(&p).iter().any(|i| i.field == "feedback.domain"));
    }
    #[test]
    fn shared_pins_and_excess_current_are_rejected() {
        let mut p = Project::example();
        p.feedback.rx_pin = p.power.gate_pin.clone();
        p.control.iq_limit_a = p.motor.peak_current_a + 1.0;
        let e = errors(&p);
        assert!(e.iter().any(|i| i.field == "feedback.pins"));
        assert!(e.iter().any(|i| i.field == "control.iq_limit"));
    }
    #[test]
    fn nonfinite_values_fail_validation() {
        let mut p = Project::example();
        p.motor.resistance_ohm = f64::NAN;
        assert!(!errors(&p).is_empty());
    }
}
