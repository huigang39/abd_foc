use super::calibration_faults;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_ranges_match_the_standalone_firmware_and_units() {
        let source = include_str!("../../../../slave/s4_application/fault/detection_limits.h");
        let mut defines = HashSet::new();
        let mut keys = HashSet::new();
        for f in FIELDS {
            assert!(keys.insert(f.key), "duplicate field {}", f.key);
            f.validate(&json!(f.default)).unwrap();
            assert!(f.validate(&json!(f.max + 1.)).is_err());
            assert!(f.validate(&Value::Null).is_err());
            if let Define(name, fmt) = f.binding {
                assert!(defines.insert(name));
                let prefix = format!("#define {name} ");
                let value = source
                    .lines()
                    .find_map(|line| line.strip_prefix(&prefix))
                    .unwrap();
                let parse = |s: &str| s.trim_end_matches(['f', 'u']).parse::<f64>().unwrap();
                assert_eq!(parse(value), parse(&literal(fmt, f.default)), "{}", f.key);
            }
        }
        assert_eq!(
            defines.len() + 1,
            source.lines().filter(|s| s.starts_with("#define ")).count()
        );
    }

    #[test]
    fn optional_overrides_cannot_be_applied_to_another_fault_or_silently_ignored() {
        let mut p = json!({"design":{"faults":[{"id":"p","detection":{"kind":"phase_loss"}}]}});
        let original = p.clone();
        assert!(edit(&mut p, "p", "encoderBothS", &json!(120.)).is_err());
        assert!(edit(&mut p, "p", "phaseMinSamples", &json!(12.7)).is_err());
        assert!(edit(&mut p, "p", "phaseMaxWindowMs", &json!(123.4567)).is_err());
        edit(&mut p, "p", "phaseMinSamples", &json!(40.)).unwrap();
        let limits = Overrides::read(&p).unwrap();
        assert!(limits.render("#define WRONG 7").is_err());
        assert_eq!(
            limits.render("#define PHASE_MIN_SAMPLES 32u").unwrap(),
            "#define PHASE_MIN_SAMPLES 40u\n"
        );
        edit(&mut p, "p", "phaseMinSamples", &json!(32.)).unwrap();
        assert_eq!(p, original);
    }

    #[test]
    fn every_fault_limit_field_has_a_unique_sdo_catalog_entry() {
        let mut seen = HashSet::new();
        for f in FIELDS {
            let id = sdo_id_for_field(f.kind, f.key)
                .unwrap_or_else(|| panic!("missing sdo.json entry for {}.{}", f.kind, f.key));
            assert!(seen.insert(id), "duplicate sdo id 0x{id:04X} for {}", f.key);
        }
        assert_eq!(seen.len(), FIELDS.len());
    }
}

pub const HEADER: &str = "s4_application/fault/detection_limits.h";

#[derive(Clone, Copy)]
enum Format {
    Seconds,
    Millis,
    Count,
    Float,
    Double,
    Squared,
}
#[derive(Clone, Copy)]
enum Binding {
    Module,
    Policy,
    Config(&'static str),
    Define(&'static str, Format),
}
use Binding::*;
use Format::*;

struct Field {
    kind: &'static str,
    key: &'static str,
    label: &'static str,
    unit: &'static str,
    default: f64,
    min: f64,
    max: f64,
    binding: Binding,
}

macro_rules! field {
    ($kind:literal, $key:literal, $label:literal, $unit:literal, $default:literal, $min:literal, $max:literal, $binding:expr) => {
        Field {
            kind: $kind,
            key: $key,
            label: $label,
            unit: $unit,
            default: $default,
            min: $min,
            max: $max,
            binding: $binding,
        }
    };
}

#[rustfmt::skip]
const FIELDS: &[Field] = &[
    field!("phase_loss", "phaseMinWindowMs", "最短检测窗口", "ms", 10.0, 1.0, 100.0, Define("PHASE_MIN_WINDOW_US", Millis)),
    field!("phase_loss", "phaseMaxWindowMs", "最长检测窗口", "ms", 10000.0, 100.0, 10000.0, Define("PHASE_MAX_WINDOW_US", Millis)),
    field!("phase_loss", "phaseMinSamples", "最少采样点数", "点", 32.0, 8.0, 4096.0, Define("PHASE_MIN_SAMPLES", Count)),
    field!("phase_loss", "phaseTurns", "最少电周期数", "圈", 1.0, 1.0, 8.0, Define("PHASE_TURNS", Count)),
    field!("phase_loss", "phaseCurrentRms", "其余相电流下限", "A", 0.5, 0.01, 50.0, Define("PHASE_CURRENT_RMS_SQUARED", Squared)),
    field!("phase_loss", "phaseEnergyRatio", "缺相能量比上限", "", 0.09, 0.001, 0.5, Define("PHASE_ENERGY_RATIO", Double)),
    field!("phase_loss", "phaseEnergyFloor", "有效能量下限", "A²", 0.0025, 0.000001, 10.0, Define("PHASE_ENERGY_FLOOR", Double)),
    field!("phase_loss", "phaseCoverage", "角度覆盖率下限", "", 0.95, 0.5, 1.0, Define("PHASE_COVERAGE", Double)),
    field!("phase_current_offset", "adcOffsetTolerancePercent", "零偏容差", "%", 2.5, 0.0, 49.0, Module),
    field!("adc", "adcRailPercent", "ADC 量程边界", "%", 0.2, 0.001, 10.0, Policy),
    field!("timing", "controlIrqIntervalLimitPercent", "FOC 中断最大间隔", "%", 150.0, 100.0, 200.0, Module),
    field!("timing", "focMaxOverruns", "FOC 最大超时次数", "次", 3.0, 1.0, 100.0, Config("/foc_max_overruns")),
    field!("calibration_6201", "sensorLockMs", "运行锁定保持", "ms", 100.0, 50.0, 3000.0, Config("/sensorless/lock_us")),
    field!("calibration_6201", "sensorTimeoutMs", "启动锁定超时", "ms", 10000.0, 1000.0, 30000.0, Config("/sensorless/timeout_us")),
    field!("calibration_6201", "sensorAngleRad", "锁定相角偏差", "rad", 1.2, 0.01, 1.57, Define("SENSOR_ANGLE_RAD", Float)),
    field!("calibration_6201", "sensorVelocityRatio", "锁定转速偏差比", "", 0.2, 0.01, 0.5, Define("SENSOR_VELOCITY_RATIO", Float)),
    field!("calibration_6201", "sensorVelocityFloor", "锁定转速容差下限", "rad/s", 10.0, 0.1, 50.0, Define("SENSOR_VELOCITY_FLOOR", Float)),
    field!("calibration_6201", "encoderLockS", "校准锁定等待下限", "s", 5.0, 0.1, 60.0, Define("ENCODER_LOCK_S", Float)),
    field!("calibration_6201", "encoderLockRad", "校准相角偏差", "rad", 1.4, 0.01, 1.57, Define("ENCODER_LOCK_RAD", Float)),
    field!("calibration_6201", "encoderLockRatio", "校准转速偏差比", "", 0.1, 0.01, 0.5, Define("ENCODER_LOCK_RATIO", Float)),
    field!("calibration_6202", "sensorLostMs", "运行失锁持续时间", "ms", 10.0, 1.0, 100.0, Define("SENSOR_LOST_US", Millis)),
    field!("calibration_6202", "encoderOvervelocityFactor", "校准转速上限倍数", "倍", 2.0, 1.01, 2.0, Define("ENCODER_OVERVELOCITY_FACTOR", Float)),
    field!("calibration_6205", "hfiContrast", "极性对比度下限", "", 0.02, 0.02, 0.5, Config("/sensorless/hfi/polarity_contrast")),
    field!("calibration_6205", "hfiSignal", "解调信号下限", "A", 0.003, 0.0001, 1.0, Config("/sensorless/hfi/signal_floor_a")),
    field!("calibration_6205", "hfiLockMs", "注入锁定保持", "ms", 100.0, 50.0, 1000.0, Config("/sensorless/hfi/lock_us")),
    field!("calibration_6205", "hfiTimeoutMs", "注入锁定超时", "ms", 3000.0, 1000.0, 10000.0, Config("/sensorless/hfi/timeout_us")),
    field!("calibration_ff01", "encoderQueryMs", "查询应答超时", "ms", 1000.0, 1.0, 5000.0, Define("ENCODER_QUERY_US", Millis)),
    field!("calibration_ff02", "encoderTxMs", "发送超时", "ms", 100.0, 1.0, 1000.0, Define("ENCODER_TX_US", Millis)),
    field!("calibration_ff06", "encoderSingleS", "单轴流程超时", "s", 180.0, 6.0, 1800.0, Define("ENCODER_SINGLE_US", Seconds)),
    field!("calibration_ff06", "encoderBothS", "双轴流程超时", "s", 360.0, 6.0, 1800.0, Define("ENCODER_BOTH_US", Seconds)),
    field!("calibration_travel", "angleMinTravel", "最小电角度行程", "rad", 0.000001, 0.000001, 3.0, Define("ANGLE_MIN_TRAVEL", Float)),
    field!("calibration_angle", "calibrationRepeatDeg", "同向偏差上限", "°", 30.0, 0.1, 90.0, Policy),
    field!("calibration_angle", "calibrationReverseDeg", "正反向偏差上限", "°", 90.0, 0.1, 180.0, Policy),
    field!("calibration_output", "outputMinTravel", "最小输出轴行程", "rad", 0.000001, 0.000001, 0.1, Define("OUTPUT_MIN_TRAVEL", Float)),
    field!("calibration_output", "calibrationOutputMinRatio", "输出轴行程下限比", "", 0.25, 0.001, 1.0, Policy),
    field!("calibration_output", "calibrationOutputMaxRatio", "输出轴行程上限比", "", 4.0, 1.0, 10.0, Policy),
    field!("calibration_coherence", "calibrationCoherence", "测量一致性下限", "", 0.5, 0.1, 1.0, Policy),
    field!("calibration_ff26", "angleWaitMs", "反馈无效持续时间", "ms", 5.0, 0.1, 100.0, Define("ANGLE_WAIT_US", Millis)),
    field!("calibration_ff41", "frictionReadyMs", "启动准备超时", "ms", 2000.0, 10.0, 10000.0, Define("FRICTION_READY_US", Millis)),
    field!("calibration_ff41", "frictionIdleVelocity", "启动速度上限", "rad/s", 0.02, 0.0001, 0.02, Define("FRICTION_IDLE_VELOCITY", Float)),
    field!("calibration_ff41", "frictionIdleCurrent", "启动电流限幅", "A", 0.1, 0.001, 0.1, Define("FRICTION_IDLE_CURRENT", Float)),
    field!("calibration_ff42", "frictionTimeS", "单温点辨识超时", "s", 600.0, 10.0, 2000.0, Config("/friction_identification/timeout_us")),
    field!("calibration_ff42", "frictionStepMs", "任务间隔上限", "ms", 20.0, 1.0, 20.0, Define("FRICTION_STEP_US", Millis)),
    field!("calibration_ff42", "frictionReleaseMs", "归零降流超时", "ms", 2000.0, 10.0, 10000.0, Define("FRICTION_RELEASE_US", Millis)),
    field!("calibration_ff42", "frictionIdleMs", "停稳等待超时", "ms", 25000.0, 500.0, 120000.0, Define("FRICTION_IDLE_US", Millis)),
    field!("calibration_ff43", "frictionVelocityFactor", "速度上限倍数", "倍", 1.5, 1.0, 1.5, Define("FRICTION_VELOCITY_FACTOR", Float)),
    field!("calibration_ff43", "frictionVelocityMargin", "速度附加裕量", "rad/s", 0.02, 0.0, 0.02, Define("FRICTION_VELOCITY_MARGIN", Float)),
    field!("calibration_ff43", "frictionStallMs", "预热堵转持续时间", "ms", 1500.0, 100.0, 1500.0, Define("FRICTION_STALL_US", Millis)),
    field!("calibration_ff43", "frictionStallVelocity", "预热堵转速度", "rad/s", 0.08, 0.01, 0.2, Define("FRICTION_STALL_VELOCITY", Float)),
    field!("calibration_ff43", "frictionTopupMax", "补充预热速度上限", "rad/s", 0.77, 0.1, 0.77, Define("FRICTION_TOPUP_MAX", Float)),
    field!("calibration_ff44", "frictionFeedbackMs", "位置反馈最大间隔", "ms", 20.0, 1.0, 20.0, Define("FRICTION_FEEDBACK_US", Millis)),
    field!("calibration_ff45", "frictionSettleMs", "稳定保持时间", "ms", 1500.0, 100.0, 10000.0, Config("/friction_identification/settle_us")),
    field!("calibration_ff45", "frictionSampleMs", "采样时长", "ms", 2000.0, 500.0, 10000.0, Config("/friction_identification/sample_us")),
    field!("calibration_ff45", "frictionMinSamples", "最少采样点数", "点", 50.0, 10.0, 10000.0, Define("FRICTION_MIN_SAMPLES", Count)),
    field!("calibration_ff45", "frictionVelocityTolerance", "稳态速度偏差比", "", 0.25, 0.001, 0.5, Define("FRICTION_VELOCITY_TOLERANCE", Float)),
    field!("calibration_ff45", "frictionDeviationFactor", "电流波动残差倍数", "倍", 2.0, 0.1, 5.0, Define("FRICTION_DEVIATION_FACTOR", Float)),
    field!("calibration_ff45", "frictionAdjustS", "稳定等待下限", "s", 30.0, 1.0, 120.0, Define("FRICTION_ADJUST_US", Seconds)),
    field!("calibration_ff46", "frictionPeakFactor", "峰值残差倍数", "倍", 3.0, 1.0, 10.0, Define("FRICTION_PEAK_FACTOR", Float)),
    field!("calibration_ff47", "frictionResidualA", "拟合残差上限", "A", 0.15, 0.0001, 5.0, Config("/friction_identification/residual_a")),
    field!("calibration_ff48", "frictionRampS", "单次静摩擦启动超时", "s", 12.0, 1.0, 12.0, Define("FRICTION_RAMP_US", Seconds)),
    field!("calibration_ff48", "frictionStartRad", "静摩擦启动位移阈值", "rad", 0.001, 0.00001, 0.01, Define("FRICTION_START_RAD", Double)),
    field!("calibration_ff48", "frictionStartVelocity", "静摩擦启动速度阈值", "rad/s", 0.002, 0.0001, 0.02, Define("FRICTION_START_VELOCITY", Float)),
    field!("calibration_ff49", "frictionSpread", "静摩擦启动电流偏差比", "", 0.25, 0.001, 1.0, Define("FRICTION_SPREAD", Float)),
    field!("calibration_ff49", "frictionSpreadFactor", "静摩擦启动电流残差倍数", "倍", 2.0, 0.1, 5.0, Define("FRICTION_SPREAD_FACTOR", Float)),
    field!("calibration_ff4a", "frictionHeatS", "预热总超时", "s", 1800.0, 30.0, 1800.0, Define("FRICTION_HEAT_US", Seconds)),
    field!("calibration_ff4a", "frictionOverC", "预热超调上限", "°C", 8.0, 0.5, 8.0, Define("FRICTION_OVER_C", Float)),
    field!("calibration_ff4d", "frictionSoakS", "温度稳定超时", "s", 60.0, 21.0, 600.0, Define("FRICTION_SOAK_US", Seconds)),
    field!("calibration_ff4d", "frictionSoakMinS", "最短温度稳定时间", "s", 20.0, 1.0, 300.0, Define("FRICTION_SOAK_MIN_US", Seconds)),
    field!("calibration_ff4d", "frictionStableS", "稳定持续时间", "s", 5.0, 1.0, 60.0, Define("FRICTION_STABLE_US", Seconds)),
    field!("calibration_ff4d", "frictionSoakRate", "温升速率容差", "°C/s", 0.02, 0.001, 0.2, Define("FRICTION_SOAK_RATE", Float)),
    field!("calibration_ff4e", "frictionBandC", "温点允许偏差 (±)", "°C", 10.0, 1.0, 10.0, Define("FRICTION_BAND_C", Float)),
    field!("calibration_ff61", "harmonicReducerTorqueRippleReadyMs", "启动准备超时", "ms", 2000.0, 10.0, 10000.0, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_READY_US", Millis)),
    field!("calibration_ff61", "harmonicReducerTorqueRippleDataMs", "数据时差上限", "ms", 5.0, 0.1, 5.0, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_DATA_US", Millis)),
    field!("calibration_ff62", "harmonicReducerTorqueRippleStepMs", "采样间隔上限", "ms", 20.0, 1.0, 20.0, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_US", Millis)),
    field!("calibration_ff63", "harmonicReducerTorqueRippleTimeS", "扫描超时", "s", 1800.0, 1.0, 1999.0, Config("/harmonic_reducer_torque_ripple_identification/timeout_us")),
    field!("calibration_ff63", "harmonicReducerTorqueRippleSettleMs", "稳定保持时间", "ms", 1500.0, 100.0, 10000.0, Config("/harmonic_reducer_torque_ripple_identification/settle_us")),
    field!("calibration_ff63", "harmonicReducerTorqueRippleMeanRatio", "平均速度偏差比", "", 0.1, 0.001, 0.5, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_MEAN_RATIO", Float)),
    field!("calibration_ff63", "harmonicReducerTorqueRippleVelocityRatio", "瞬时速度偏差比", "", 0.35, 0.001, 0.5, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_VELOCITY_RATIO", Float)),
    field!("calibration_ff64", "harmonicReducerTorqueRippleMaxFactor", "速度上限倍数", "倍", 2.5, 1.0, 2.5, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_MAX_FACTOR", Float)),
    field!("calibration_ff64", "harmonicReducerTorqueRippleMinLimit", "速度阈值下限", "rad/s", 0.2, 0.01, 0.2, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_MIN_LIMIT", Float)),
    field!("calibration_ff65", "harmonicReducerTorqueRippleBinSamples", "每格最少采样点数", "点", 3.0, 1.0, 100.0, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_BIN_SAMPLES", Count)),
    field!("calibration_ff65", "harmonicReducerTorqueRippleStepTurns", "最高阶采样跨度", "周", 0.45, 0.01, 0.45, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_STEP_TURNS", Double)),
    field!("calibration_ff66", "harmonicReducerTorqueRippleResidualNm", "拟合残差上限", "N·m", 0.3, 0.0001, 10.0, Config("/harmonic_reducer_torque_ripple_identification/residual_nm")),
    field!("calibration_ff66", "harmonicReducerTorqueRippleAmplitude", "幅值占力矩限幅比", "", 1.0, 0.001, 1.0, Define("HARMONIC_REDUCER_TORQUE_RIPPLE_AMPLITUDE", Double)),
    field!("calibration_ff81", "zeroVelocity", "停稳速度上限", "rad/s", 0.1, 0.000001, 0.1, Config("/torque/zero/max_velocity_rad_s")),
    field!("calibration_ff81", "zeroVelocityPeak", "瞬时速度倍数", "倍", 10.0, 1.0, 10.0, Define("ZERO_VELOCITY_PEAK", Float)),
    field!("calibration_ff83", "zeroTimeoutS", "校准超时", "s", 600.0, 1.0, 2000.0, Config("/torque/zero/timeout_us")),
    field!("calibration_ff83", "zeroStepMs", "任务间隔上限", "ms", 20.0, 1.0, 20.0, Define("ZERO_STEP_US", Millis)),
    field!("calibration_ff83", "zeroSettleMs", "停稳保持时间", "ms", 5000.0, 100.0, 60000.0, Config("/torque/zero/settle_us")),
    field!("calibration_ff84", "zeroTolerance", "回位容差", "rad", 0.005, 0.000001, 0.024, Config("/torque/zero/position_tolerance_rad")),
    field!("calibration_ff85", "zeroFrameMs", "力矩反馈超时", "ms", 20.0, 1.0, 20.0, Define("ZERO_FRAME_US", Millis)),
    field!("calibration_ff86", "zeroStd", "标准差上限", "N·m", 0.02, 0.000001, 1.0, Config("/torque/zero/max_std_nm")),
    field!("calibration_ff87", "zeroDrift", "漂移斜率上限", "N·m/s", 0.02, 0.000001, 1.0, Config("/torque/zero/max_drift_nm")),
    field!("calibration_ff88", "zeroGap", "正反向差值上限", "N·m", 0.1, 0.000001, 10.0, Config("/torque/zero/pair_gap_nm")),
    field!("calibration_ff89", "zeroRepeat", "零点极差上限", "N·m", 0.02, 0.000001, 1.0, Config("/torque/zero/repeat_nm")),
    field!("calibration_ff89", "zeroDirection", "同向极差上限", "N·m", 0.04, 0.000001, 1.0, Config("/torque/zero/direction_repeat_nm")),
    field!("calibration_ff8a", "zeroCurrent", "零电流判定上限", "A", 0.05, 0.0001, 0.05, Config("/torque/zero/sample_current_a")),
    field!("calibration_ff8a", "zeroCurrentPeak", "瞬时电流倍数", "倍", 3.0, 1.0, 3.0, Define("ZERO_CURRENT_PEAK", Float)),
    field!("calibration_ff8b", "zeroRecoil", "回弹修正占差值比", "", 0.5, 0.01, 0.5, Define("ZERO_RECOIL", Float)),
];

fn reaction_sensor(project: &Value) -> bool {
    let model = project["instances"]["hw-drivers"]["parameters"]["torqueSensorModel"]
        .as_str()
        .unwrap_or("");
    matches!(
        model.trim_start_matches("MC_TOR_SENSOR_"),
        "KW" | "LD" | "SMH"
    ) || crate::config::catalog::external_device("torque", model)
        .is_some_and(|d| d["reactionTorque"] == true)
}

fn sample_s(project: &Value) -> f64 {
    let samples = project["instances"]["app-sdo"]["parameters"]["zeroSamples"]
        .as_f64()
        .unwrap_or(100.);
    let hz = crate::schedule::background_frequency_hz(project, "control")
        .unwrap_or(1000.)
        .min(1e6 / f64::from(crate::torque_sensor::SAMPLE_PERIOD_US));
    (samples / hz.max(1.)).max(2.)
}

impl Field {
    fn initial(&self, project: &Value) -> f64 {
        match self.key {
            "zeroVelocity" => {
                0.1 / crate::actuator::selected(project)["reducer"]["ratio"]
                    .as_f64()
                    .unwrap_or(1.)
                    .max(1.)
            }
            "zeroGap" if reaction_sensor(project) => 1.2,
            "zeroRepeat" if reaction_sensor(project) => 0.04,
            "zeroDirection" if reaction_sensor(project) => 0.08,
            "zeroTimeoutS" => {
                let (budget, minimum) = if reaction_sensor(project) {
                    (480., 600.)
                } else {
                    (240., 300.)
                };
                (6. * (5. + sample_s(project)) + budget)
                    .max(minimum)
                    .min(2000.)
            }
            _ => self.default,
        }
    }

    fn source<'a>(&self, project: &'a Value, detection: &'a Value) -> &'a Value {
        match self.binding {
            Module => &project["instances"]["app-fault"]["parameters"][self.key],
            Policy => &project["firmwarePolicy"][self.key],
            _ => &detection[self.key],
        }
    }

    fn visible(&self, project: &Value) -> bool {
        if matches!(self.kind, "calibration_6201" | "calibration_6202") {
            if self.key.starts_with("encoder") {
                return calibration_faults::procedure_enabled(project, "motor_encoder_nonlinear")
                    && crate::generator::foc_flux::calibration_selected(project)
                        .is_ok_and(|v| v != 0);
            }
            return crate::sensorless::selection(project) != "none";
        }
        true
    }

    fn validate(&self, value: &Value) -> Result<f64, String> {
        let n = value
            .as_f64()
            .filter(|n| n.is_finite() && (self.min..=self.max).contains(n))
            .ok_or_else(|| {
                if self.unit.is_empty() {
                    format!("{}应在 {} 至 {} 之间", self.label, self.min, self.max)
                } else {
                    format!(
                        "{}应在 {} 至 {} {} 之间",
                        self.label, self.min, self.max, self.unit
                    )
                }
            })?;
        if matches!(self.unit, "点" | "圈" | "次") {
            if n.fract() != 0. {
                return Err(format!("{}应为整数", self.label));
            }
        } else if matches!(self.unit, "ms" | "s") && !matches!(self.binding, Define(_, Float)) {
            let us = n * if self.unit == "ms" { 1e3 } else { 1e6 };
            if (us.round() - us).abs() > 1e-6 {
                return Err(format!("{}必须精确到整微秒", self.label));
            }
        }
        Ok(n)
    }

    fn config_value(&self, n: f64) -> Value {
        match self.unit {
            "s" => json!((n * 1e6).round() as u32),
            "ms" => json!((n * 1e3).round() as u32),
            "次" => json!(n.round() as u32),
            _ => json!(n),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum SdoEncoding {
    Float,
    Double,
    Integer,
    Milliseconds,
    Seconds,
    Squared,
    Degrees,
}

pub(crate) struct FaultLimitSdo {
    pub sdo_id: u16,
    pub c_path: String,
    pub group: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub min: f64,
    pub max: f64,
    pub encoding: SdoEncoding,
    pub requires_reboot: bool,
}

fn sdo_id_for_field(kind: &str, key: &str) -> Option<u16> {
    static BY_FIELD: std::sync::OnceLock<std::collections::HashMap<String, u16>> =
        std::sync::OnceLock::new();
    let map = BY_FIELD.get_or_init(|| {
        crate::profiles::sdo::catalog()
            .iter()
            .filter_map(|(&id, entry)| Some((entry.field.clone()?, id)))
            .collect()
    });
    map.get(&format!("{kind}.{key}")).copied()
}

fn is_harmonic_reducer_torque_ripple_kind(kind: &str) -> bool {
    matches!(
        kind,
        "calibration_ff61"
            | "calibration_ff62"
            | "calibration_ff63"
            | "calibration_ff64"
            | "calibration_ff65"
            | "calibration_ff66"
    )
}

fn is_zero_kind(kind: &str) -> bool {
    matches!(
        kind,
        "calibration_ff81"
            | "calibration_ff82"
            | "calibration_ff83"
            | "calibration_ff84"
            | "calibration_ff85"
            | "calibration_ff86"
            | "calibration_ff87"
            | "calibration_ff88"
            | "calibration_ff89"
            | "calibration_ff8a"
            | "calibration_ff8b"
    )
}

fn define_field_name(define: &str) -> String {
    define.to_ascii_lowercase()
}

fn fault_limit_group(kind: &str) -> &'static str {
    match kind {
        "phase_loss" => "缺相保护",
        "phase_current_offset" => "零偏保护",
        "adc" => "ADC 采样",
        "timing" => "时序保护",
        "calibration_6201" | "calibration_6202" | "calibration_6205" => "无感控制",
        "calibration_ff01" | "calibration_ff02" | "calibration_ff06" => "编码器校准",
        "calibration_travel"
        | "calibration_angle"
        | "calibration_output"
        | "calibration_coherence"
        | "calibration_ff26" => "电角度零位校准",
        k if k.starts_with("calibration_ff4") => "摩擦与齿槽辨识",
        k if is_harmonic_reducer_torque_ripple_kind(k) => "谐波减速机力矩倍频辨识",
        k if is_zero_kind(k) => "力矩传感器零位校准",
        _ => "故障保护",
    }
}

pub(crate) fn detection_limits_config(project: &Value) -> Result<Value, String> {
    let mut map = serde_json::Map::new();
    let mut overrides = BTreeMap::new();
    for rule in crate::configuration::items(&project["design"]["faults"]) {
        let d = &rule["detection"];
        let kind = d["kind"].as_str().unwrap_or("");
        if !calibration_faults::applicable(project, kind) {
            continue;
        }
        for f in FIELDS
            .iter()
            .filter(|f| f.kind == kind && f.visible(project))
        {
            if let Some(v) = d.get(f.key) {
                overrides.insert(f.key, f.validate(v)?);
            }
        }
    }
    for f in FIELDS {
        if let Define(name, fmt) = f.binding {
            let n = overrides
                .get(f.key)
                .copied()
                .unwrap_or_else(|| f.initial(project));
            let val = match fmt {
                Seconds => json!((n * 1e6).round() as u32),
                Millis => json!((n * 1e3).round() as u32),
                Count => json!(n as u32),
                Float | Double => json!(n),
                Squared => json!(n * n),
            };
            map.insert(define_field_name(name), val);
        }
    }
    Ok(Value::Object(map))
}

pub(crate) fn sdo_entries(config: &Value) -> Vec<FaultLimitSdo> {
    let mut out = Vec::new();
    let flags = config["fault_enabled_mask"].as_u64().unwrap_or(0);
    let has_mask = |kind: &str| {
        crate::firmware_policy::fault_mask(kind).is_some_and(|m| flags & u64::from(m) != 0)
    };
    let sensorless = config["sensorless"]["source"].as_u64().unwrap_or(0) != 0;
    let obs_cal = config["encoder_calibration_enabled"] == true
        && config["encoder_calibration_observer"].as_u64().unwrap_or(0) != 0;
    let enc_cal = config["encoder_calibration_enabled"] == true;
    let elec_cal = config["calibration_enabled"] == true;
    let fric_cal = config["friction_identification_enabled"] == true;
    let harmonic_reducer_torque_ripple_cal =
        config["harmonic_reducer_torque_ripple_identification_enabled"] == true;
    let zero_cal = config["torque"]["zero_enabled"] == true;
    let phase_loss = config["phase_loss_enabled"] == true && has_mask("phase_loss");
    for f in FIELDS {
        if matches!(
            f.key,
            "adcOffsetTolerancePercent" | "adcRailPercent" | "controlIrqIntervalLimitPercent"
        ) {
            continue;
        }
        let Some(sdo_id) = sdo_id_for_field(f.kind, f.key) else {
            continue;
        };
        let active = match f.kind {
            "phase_loss" => phase_loss,
            "timing" => has_mask("timing"),
            "calibration_6201" | "calibration_6202" => {
                if f.key.starts_with("encoder") {
                    obs_cal
                } else {
                    sensorless
                }
            }
            "calibration_6205" => sensorless,
            "calibration_ff01" | "calibration_ff02" | "calibration_ff06" => enc_cal,
            "calibration_travel"
            | "calibration_angle"
            | "calibration_output"
            | "calibration_coherence"
            | "calibration_ff26" => elec_cal,
            k if k.starts_with("calibration_ff4") => fric_cal,
            k if is_harmonic_reducer_torque_ripple_kind(k) => harmonic_reducer_torque_ripple_cal,
            k if is_zero_kind(k) => zero_cal,
            _ => false,
        };
        if !active {
            continue;
        }
        let (c_path, encoding, requires_reboot) = match f.binding {
            Define(name, fmt) => {
                let enc = match fmt {
                    Seconds => SdoEncoding::Seconds,
                    Millis => SdoEncoding::Milliseconds,
                    Count => SdoEncoding::Integer,
                    Float => SdoEncoding::Float,
                    Double => SdoEncoding::Double,
                    Squared => SdoEncoding::Squared,
                };
                let reboot = matches!(
                    f.kind,
                    "calibration_ff01" | "calibration_ff02" | "calibration_ff06"
                );
                (
                    format!("detection_limits.{}", define_field_name(name)),
                    enc,
                    reboot,
                )
            }
            Config(ptr) => {
                let path = ptr.trim_start_matches('/').replace('/', ".");
                let enc = match f.unit {
                    "s" => SdoEncoding::Seconds,
                    "ms" => SdoEncoding::Milliseconds,
                    "次" => SdoEncoding::Integer,
                    _ => SdoEncoding::Float,
                };
                (path, enc, f.kind == "timing")
            }
            Policy => match f.key {
                "calibrationRepeatDeg" => (
                    "calibration.repeat_tolerance_rad".into(),
                    SdoEncoding::Degrees,
                    false,
                ),
                "calibrationReverseDeg" => (
                    "calibration.reverse_tolerance_rad".into(),
                    SdoEncoding::Degrees,
                    false,
                ),
                "calibrationOutputMinRatio" => (
                    "calibration.output_min_ratio".into(),
                    SdoEncoding::Float,
                    false,
                ),
                "calibrationOutputMaxRatio" => (
                    "calibration.output_max_ratio".into(),
                    SdoEncoding::Float,
                    false,
                ),
                "calibrationCoherence" => (
                    "calibration.coherence_min".into(),
                    SdoEncoding::Float,
                    false,
                ),
                _ => continue,
            },
            Module => continue,
        };
        out.push(FaultLimitSdo {
            sdo_id,
            c_path,
            group: fault_limit_group(f.kind),
            label: f.label,
            unit: f.unit,
            min: f.min,
            max: f.max,
            encoding,
            requires_reboot,
        });
    }
    out
}

pub fn cards(project: &Value, rule: &Value) -> Vec<Value> {
    let d = &rule["detection"];
    FIELDS.iter().filter(|f|d["kind"]==f.kind&&f.visible(project))
      .map(|f|{
         let current=f.source(project,d).as_f64().unwrap_or_else(||f.initial(project));
         json!({"key":f.key,"label":f.label,"unit":f.unit,"type":"number","min":f.min,"max":f.max,
            "value":current,"faultId":rule["id"],"op":"set_fault_detection"})
      }).collect()
}

pub fn optional_keys(d: &Value) -> impl Iterator<Item = &'static str> + '_ {
    FIELDS
        .iter()
        .filter(move |f| {
            matches!(f.binding, Define(..) | Config(_))
                && d["kind"] == f.kind
                && d.get(f.key).is_some()
        })
        .map(|f| f.key)
}

pub fn edit(project: &mut Value, id: &str, key: &str, value: &Value) -> Result<(), String> {
    let index = crate::configuration::items(&project["design"]["faults"])
        .iter()
        .position(|r| r["id"] == id)
        .ok_or("找不到对应故障")?;
    let d = &project["design"]["faults"][index]["detection"];
    let Some(f) = FIELDS.iter().find(|f| d["kind"] == f.kind && f.key == key) else {
        let known = crate::configuration::items(&crate::configuration::catalog()["faults"])
            .iter()
            .any(|p| {
                p["id"] == d["kind"]
                    && crate::configuration::items(&p["fields"])
                        .iter()
                        .any(|v| v["key"] == key)
            });
        if !known {
            return Err("当前故障没有该检测参数".into());
        }
        project["design"]["faults"][index]["detection"][key] = value.clone();
        return Ok(());
    };
    if !f.visible(project) || !calibration_faults::applicable(project, f.kind) {
        return Err("当前工程未启用此检测路径".into());
    }
    let n = f.validate(value)?;
    match f.binding {
        Module => project["instances"]["app-fault"]["parameters"][key] = json!(n),
        Policy => project["firmwarePolicy"][key] = json!(n),
        _ => {
            let reset = n == f.initial(project);
            let detection = &mut project["design"]["faults"][index]["detection"];
            if reset {
                detection.as_object_mut().unwrap().remove(key);
            } else {
                detection[key] = json!(n);
            }
        }
    }
    Ok(())
}

fn literal(format: Format, n: f64) -> String {
    match format {
        Seconds => format!("{}u", (n * 1e6).round() as u32),
        Millis => format!("{}u", (n * 1e3).round() as u32),
        Count => format!("{}u", n as u32),
        Float => format!("{:?}f", n as f32),
        Double => format!("{n:?}"),
        Squared => format!("{:?}", n * n),
    }
}

#[derive(Default)]
pub struct Overrides {
    defines: BTreeMap<&'static str, String>,
    config: BTreeMap<&'static str, Value>,
}
impl Overrides {
    pub fn read(project: &Value) -> Result<Self, String> {
        let mut result = Self::default();
        let mut values = BTreeMap::new();
        for rule in crate::configuration::items(&project["design"]["faults"]) {
            let d = &rule["detection"];
            let kind = d["kind"].as_str().unwrap_or("");
            if !calibration_faults::applicable(project, kind) {
                continue;
            }
            for f in FIELDS
                .iter()
                .filter(|f| f.kind == kind && f.visible(project))
            {
                let Some(v) = d.get(f.key) else { continue };
                let n = f.validate(v)?;
                values.insert(f.key, n);
                match f.binding {
                    Config(ptr) => {
                        result.config.insert(ptr, f.config_value(n));
                    }
                    Define(name, fmt) => {
                        result.defines.insert(name, literal(fmt, n));
                    }
                    Module | Policy => return Err(format!("{}存在重复配置", f.label)),
                }
            }
        }
        if !values.is_empty() {
            let get = |key: &str| {
                values.get(key).copied().unwrap_or_else(|| {
                    FIELDS
                        .iter()
                        .find(|f| f.key == key)
                        .unwrap()
                        .initial(project)
                })
            };
            if get("phaseMaxWindowMs") <= get("phaseMinWindowMs") {
                return Err("电机缺相最长检测窗口必须大于最短检测窗口".into());
            }
            if get("encoderBothS") < get("encoderSingleS") {
                return Err("编码器双轴流程超时不能短于单轴".into());
            }
            if get("sensorLockMs") >= get("sensorTimeoutMs")
                || get("hfiLockMs") >= get("hfiTimeoutMs")
            {
                return Err("无感控制锁定时间必须小于对应的超时".into());
            }
            if 36. * (get("frictionSettleMs") + get("frictionSampleMs"))
                + 8. * (get("frictionSettleMs") + 1000. * get("frictionRampS"))
                >= 1000. * get("frictionTimeS")
            {
                return Err("摩擦辨识超时必须长于 36 段采样和 8 次起动所需时间".into());
            }
            if get("frictionSoakS") <= get("frictionSoakMinS").max(get("frictionStableS")) {
                return Err("均热超时必须长于最短均热时间和稳定持续时间".into());
            }
            if get("harmonicReducerTorqueRippleTimeS") * 1000.
                <= 2. * get("harmonicReducerTorqueRippleSettleMs")
            {
                return Err("正反向扫描超时必须长于两次稳定保持时间".into());
            }
            if calibration_faults::procedure_enabled(project, "torque_zero")
                && get("zeroTimeoutS") <= 6. * (get("zeroSettleMs") * 0.001 + sample_s(project))
            {
                return Err("校准超时必须长于三组正反向停稳和采样的总时长".into());
            }
            if calibration_faults::procedure_enabled(project, "friction")
                && let Ok(hz) = crate::schedule::background_frequency_hz(project, "calibration")
                && get("frictionMinSamples") > (get("frictionSampleMs") * hz * 0.001).ceil() + 1.
            {
                return Err("摩擦辨识的采样时长和校准频率不足以取得最少采样点数".into());
            }
        }
        Ok(result)
    }

    pub fn apply(&self, config: &mut Value) -> Result<(), String> {
        for (pointer, value) in &self.config {
            *config
                .pointer_mut(pointer)
                .ok_or_else(|| format!("固件缺少对应检测参数 {pointer}"))? = value.clone();
        }
        Ok(())
    }

    pub fn requires_header(&self) -> bool {
        !self.defines.is_empty()
    }

    pub fn render(&self, source: &str) -> Result<String, String> {
        if self.defines.is_empty() {
            return Ok(source.to_owned());
        }
        let mut pending = self.defines.clone();
        let mut output = String::new();
        for line in source.lines() {
            if let Some(name) = line
                .strip_prefix("#define ")
                .and_then(|rest| rest.split_whitespace().next())
                && let Some(value) = pending.remove(name)
            {
                output.push_str(&format!("#define {name} {value}\n"));
            } else {
                output.push_str(line);
                output.push('\n');
            }
        }
        if !pending.is_empty() {
            return Err("固件源码库缺少自定义故障阈值定义, 请更新源码库".into());
        }
        Ok(output)
    }
}
