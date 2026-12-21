#include "calibration.h"
#include "host.h"
#include "sdo_fixture.h"

static void check_calibration_setpoints(void) {
    for (unsigned kind = 0; kind <= 6; ++kind) {
        const bool zero = kind == 6;
        DriveState motor = {
            .config = project_config,
            .aligned = true,
            .encoder_direction = 1,
            .calibrating = !zero,
            .calibration_kind = kind,
            .calibration_id_a = .22f,
            .calibration_iq_a = .33f,
            .held_iq_a = 1.7f,
            .command = {.valid = true, .calibrate = !zero, .calibration_kind = kind}};
        motor.config.angle_source = ANGLE_ENCODER;
        motor.sample.output.offset_ready = true;
        motor.friction_identification.active = kind == 4;
        motor.torque_ripple_identification.active = kind == 5;
        motor.torque.zero.active = motor.torque.zero.driving = zero;
        motor.torque.zero_current_a = .44f;
        for (unsigned closed = 0; closed < 2; ++closed) {
            motor.config.torque.controller.enabled = closed != 0;
            motor.torque.controller.measured_nm = closed ? 2.f : -2.f;
            DriveSetpoint ref;
            drive_state_setpoint(&motor, &ref);
            assert(ref.enabled && ref.friction_calibration == (kind == 4));
            assert(ref.id_a == (kind <= 3 ? .22f : 0.f));
            assert(ref.iq_a == (zero ? .44f : kind ? .33f : 0.f));
        }
    }
}

static float
test_voltage(CurrentLoopState loop, DriveFrame frame, DriveSetpoint ref, uint32_t jitter_us) {
    loop.config.current_divider = 1;
    ref.current.feedforward = true;
    for (unsigned i = 0; i <= 8; ++i) {
        frame.now_us += loop.config.sample_period_us;
        frame.motor_sample_us = frame.now_us - (i ? 0 : jitter_us);
        frame.motor_angle_rad = ref.electrical_speed_rad_s / ref.pole_pairs * frame.now_us * 1e-6f;
        current_loop_step(&loop, &frame, &ref);
        assert(loop.sample.output.gate_enabled);
    }
    const float *u = loop.sample.output.duty;
    return frame.bus_v * hypotf((2 * u[0] - u[1] - u[2]) / 3, (u[1] - u[2]) / sqrtf(3));
}

static void replay_encoder_jitter(CurrentLoopState loop, DriveFrame frame, DriveSetpoint ref) {
    const unsigned age[] = {50, 50,  50,  100, 100, 50,  100, 100, 50, 100, 100,
                            50, 50,  50,  50,  50,  50,  50,  50,  50, 50,  50,
                            50, 100, 100, 50,  50,  100, 100, 50,  50, 50};
    const float motor[] = {
        .008437f,  6.280069f, 6.268517f, 6.268517f, 6.257012f, 6.245363f, 6.245363f, 6.219813f,
        6.209746f, 6.209746f, 6.184627f, 6.174417f, 6.149585f, 6.137266f, 6.129356f, 6.119433f,
        6.109750f, 6.100546f, 6.089425f, 6.078112f, 6.066511f, 6.054766f, 6.042590f, 6.042590f,
        6.030222f, 6.005774f, 6.005774f, 6.005774f, 5.993023f, 5.974568f, 5.945230f, 5.933821f};
    loop.config.current_divider = 1;
    loop.config.sample_period_us = 50;
    ref.encoder_direction = -1;
    ref.pole_pairs = 10;
    ref.electrical_speed_rad_s = 2313;
    ref.electrical_offset_rad = -1.63167f;
    float previous = 0, peak = 0;
    for (unsigned j = 0; j < sizeof(age) / sizeof(age[0]); ++j) {
        frame.now_us = 1000 + 50 * j;
        frame.motor_sample_us = frame.now_us - age[j];
        frame.motor_angle_rad = motor[j];
        current_loop_step(&loop, &frame, &ref);
        assert(loop.sample.output.gate_enabled && !loop.sample.friction_overcurrent);
        const float angle = loop.sample.angle_rad;
        if (j)
            peak = fmaxf(peak, fabsf(remainderf(angle - previous - 2313 * 50e-6f, 6.2831853f)));
        previous = angle;
    }
    printf("Peak electrical angle step error %.6f rad\n", peak);
    assert(peak < .007f);
}

static void check_friction_trip(void) {
    DriveState motor = {.config = project_config,
                        .aligned = true,
                        .encoder_direction = 1,
                        .calibrating = true,
                        .calibration_kind = 4,
                        .was_calibrate = true,
                        .command = {.valid = true, .calibrate = true, .calibration_kind = 4}};
    motor.config.friction_identification.current_a = 2;
    motor.config.current.current_limit_a = 3;
    motor.friction_identification.active = true;
    motor.sample.output.offset_ready = true;
    motor.torque.motor_speed = -1000.f / motor.config.pole_pairs;
    DriveSetpoint ref;
    drive_state_setpoint(&motor, &ref);
    assert(ref.enabled && ref.friction_calibration && ref.current.current_limit_a == 2);
    assert(fabsf(ref.electrical_speed_rad_s + 1000) < .001f);
    CurrentLoopState loop;
    assert(current_loop_init(&loop, &project_current_config));
    loop.config.current_divider = 2;
    loop.capture_requested = ref.capture_offset;
    loop.offset_count = loop.config.offset_samples;
    DriveFrame frame = {.bus_v = 48,
                        .motor_valid = true,
                        .output_valid = true,
                        .inverter_temperature_valid = true,
                        .motor_temperature_valid = true};
    for (int i = 0; i < 3; ++i)
        loop.offset[i] = frame.phase_adc[i] = .5f;
    replay_encoder_jitter(loop, frame, ref);
    if (ref.current.flux_wb > 0 && ref.current.flux_wb < .02f) {
        const unsigned jitter = loop.config.sample_period_us / 4;
        const float nominal = test_voltage(loop, frame, ref, 0);
        const float filtered = test_voltage(loop, frame, ref, jitter);
        DriveSetpoint normal = ref;
        normal.friction_calibration = false;
        const float raw = test_voltage(loop, frame, normal, jitter);
        printf("FF speed jitter test (V) nominal %.5f raw %.5f filtered %.5f\n",
               nominal,
               raw,
               filtered);
        assert(nominal > 0 && fabsf(filtered - nominal) < nominal * .001f);
        assert(fabsf(raw - nominal) > nominal * .02f);
    }
    ref.electrical_speed_rad_s = 0;
    for (int sample = 0; sample < 6; ++sample) {
        frame.now_us += loop.config.sample_period_us;
        frame.motor_sample_us = frame.now_us;
        float peak = sample == 2 ? 1.9f : 0;
        frame.phase_adc[1] = .5f + peak / loop.config.adc_current_scale_a[1];
        frame.phase_adc[2] = .5f - peak / loop.config.adc_current_scale_a[2];
        current_loop_step(&loop, &frame, &ref);
        assert(loop.sample.friction_overcurrent == (sample >= 2));
        if (sample >= 1)
            assert(loop.sample.output.gate_enabled == (sample == 1));
    }
    assert(loop.friction.count == 3);
    assert(loop.friction.peak_squared_a > 4 && loop.friction.peak_squared_a < 5);
    assert(loop.friction.samples[2].now_us == 3 * loop.config.sample_period_us);
    assert(loop.friction.samples[2].beta_a > 2);
    drive_state_capture(&motor, &loop.sample);
    friction_calibration_step(&motor, 1000);
    assert(motor.calibration_error == 0x52 && !motor.calibrating);
    assert(motor.previous_output.error_code == 0xff43);
    assert(!(motor.previous_output.calibration_progress >> 24));
    HostMailbox reply = {.version = 4u};
    HostState host = {.parameter_sequence = 4, .parameter_status = 2};
    host_feedback(&host, &reply, &motor.sample.frame, &motor.config, &motor.previous_output);
    assert(reply.feedback.error_code == 0xff43 && reply.feedback.parameter_status == 2);
    assert(reply.feedback.parameter_sequence == 4 && (reply.command_echo.features & 3) == 3);
    assert((reply.feedback.calibration_progress >> 16) == 0x5f);
    assert(host_feedback_checksum(&reply) == reply.reserved_out);
    reply.feedback.error_code ^= 1;
    assert(host_feedback_checksum(&reply) != reply.reserved_out);
    static Parameters log;
    log.fault_store.available = true;
    parameter_log_capture(&log, &motor, 1);
    parameter_log_capture(&log, &motor, 2);
    assert(log.backup_log_count == 1 && log.backup_log_queue[0].error_code == 0xff43);
    motor.previous_output.error_code = 0;
    parameter_log_capture(&log, &motor, 3);
    assert(log.backup_log_count == 2 && log.backup_log_queue[1].error_code == 0);
    assert(!motor.friction_identification.completed && !motor.calibration_iq_a);
    drive_state_setpoint(&motor, &ref);
    assert(!ref.friction_calibration && ref.current.current_limit_a == 3);
    frame.motor_sample_us = frame.now_us += loop.config.sample_period_us;
    current_loop_step(&loop, &frame, &ref);
    assert(!loop.sample.friction_overcurrent);
}

static float read_sdo(uint16_t index) {
    for (unsigned i = 0; i < params.count; ++i) {
        if (params.definitions[i].index != index)
            continue;
        assert(request(PARAMETER_DESCRIBE, i, 0, true) == PARAMETER_OK);
        assert(box.response[7] == index && box.response[9] == PARAMETER_FLOAT32);
        assert(box.response[8] == 0 && !(box.response[10] & 16));
        if (index < 0x4000)
            assert(box.response[10] & PARAMETER_DISABLED);
        assert(request_ext(PARAMETER_DESCRIBE, i, 0, true, 0x3156494Cu) == PARAMETER_OK);
        assert((box.response[10] & 16) &&
               parameter_float_value(box.response[8]) ==
                   parameter_config_value(&drive.config, params.definitions[i].id));
        return parameter_float_value(box.response[11]);
    }
    assert(!"missing SDO");
    return NAN;
}

static bool read_sdo_bool(uint16_t index) {
    for (unsigned i = 0; i < params.count; ++i) {
        if (params.definitions[i].index != index)
            continue;
        assert(request(PARAMETER_DESCRIBE, i, 0, true) == PARAMETER_OK);
        assert(box.response[7] == index && box.response[9] == PARAMETER_BOOLEAN);
        assert(box.response[8] == 0 && !(box.response[10] & 16));
        assert(request_ext(PARAMETER_DESCRIBE, i, 0, true, 0x3156494Cu) == PARAMETER_OK);
        assert((box.response[10] & 16) &&
               (float)box.response[8] ==
                   parameter_config_value(&drive.config, params.definitions[i].id));
        return box.response[11] != 0u;
    }
    assert(!"missing boolean SDO");
    return false;
}

static void check_thermal_calibration(void) {
    if (!project_config.friction_identification_enabled)
        return;
    assert(read_sdo(0x9350) == 0 && read_sdo(0x9360) == .18f);
    DriveState test = {
        .config = project_config,
        .aligned = true,
        .calibrating = true,
        .calibration_kind = 4,
        .calibration_id_a = 1.5f,
        .calibration_iq_a = .35f,
        .command = {.valid = true, .calibrate = true, .calibration_kind = 4, .friction_points = 4}};
    test.sample.output.offset_ready = true;
    test.friction_identification.active = true;
    test.thermal.requested = 4;
    test.thermal.phase = FT_WARM;
    test.thermal.heater.vector_limit = 2;
    DriveSetpoint ref;
    drive_state_setpoint(&test, &ref);
    assert(ref.enabled && ref.id_a == 1.5f && ref.iq_a == .35f && ref.friction_calibration);
    test.thermal.phase = FT_MEASURE;
    drive_state_setpoint(&test, &ref);
    assert(ref.enabled && !ref.id_a);
    test.thermal.phase = FT_RELEASE;
    drive_state_setpoint(&test, &ref);
    assert(!ref.enabled && !ref.id_a && !ref.iq_a);
    test.command.calibrate = false;
    friction_calibration_step(&test, 1000);
    assert(!test.calibrating && !test.calibration_id_a && !test.calibration_iq_a);
    drive.friction_table.mask = FT_ALL;
    drive.friction_identification.completed = true;
    drive.friction_identification.sample_count = drive.friction_identification.plateau = 36;
    drive.thermal.finished = FT_ALL;
    for (unsigned i = 0; i < 4; ++i) {
        drive.friction_table.point[i][FT_MEAN_C] = friction_target(i);
        drive.thermal.reports[i].fit.sigma0_a_rad = 300 + i;
        drive.thermal.reports[i].speed[24] = i + .5f;
    }
    drive.thermal.candidate = drive.friction_table;
    assert(request(PARAMETER_INFO, 0, 0, true) == PARAMETER_OK);
    assert(box.response[9] == 0x3154460fu && parameter_float_value(box.response[26]) == 60);
    for (unsigned i = 0; i < 4; ++i) {
        assert(request(PARAMETER_FRICTION, 3 * i + 2, 0, true) == PARAMETER_OK);
        assert(box.response[15] == 24 && parameter_float_value(box.response[16]) == i + .5f);
        assert(parameter_float_value(box.response[41]) == 300 + i);
        assert(box.response[49] == (0x54f00000u | (i << 16) | (2000 + 2000 * i)));
    }
    assert(request(PARAMETER_FRICTION, 12, 0, true) != PARAMETER_OK);
    boot(1);
}

static void check_reverted_edits(void) {
    const float poles = read_sdo(0x1170);
    const float ratio = read_sdo(0x1310);
    const float inertia = read_sdo(0x1150);
    const float speed = read_sdo(0x9220);
    assert(!(box.response[6] & 4u));
    assert(request(PARAMETER_WRITE, 0x1170, poles + 1, true) == PARAMETER_OK);
    assert(box.response[6] & 4u);
    assert(request(PARAMETER_WRITE, 0x1310, ratio * .98f, true) == PARAMETER_OK);
    assert(request(PARAMETER_WRITE, 0x1170, poles, true) == PARAMETER_OK);
    assert(box.response[6] & 4u);
    assert(request(PARAMETER_WRITE, 0x1310, ratio, true) == PARAMETER_OK);
    assert(!(box.response[6] & 4u));
    assert(read_sdo(0x1150) == inertia && read_sdo(0x9220) == speed);
    const float adjacent = nextafterf(inertia, INFINITY);
    assert(request(PARAMETER_WRITE, 0x1150, adjacent, true) == PARAMETER_OK);
    assert((box.response[6] & 4u) && read_sdo(0x1150) == adjacent);
    assert(request(PARAMETER_WRITE, 0x1150, inertia, true) == PARAMETER_OK);
    assert(!(box.response[6] & 4u));
    assert(request(PARAMETER_WRITE, 0x1170, poles, true) == PARAMETER_OK);
    assert(!(box.response[6] & 4u));
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(request(PARAMETER_TUNE, 0x4240, 1.25f, false) == PARAMETER_OK);
        assert(!(box.response[6] & 4u));
        drive.config.torque.controller.kt = .6f;
        drive.config.torque.controller.limit_nm = 7.5f;
        assert(request(PARAMETER_INFO, 0, 0, true) == PARAMETER_OK);
        assert(!(box.response[6] & 4u));
    }
    boot(1);
}

int main(void) {
    check_calibration_setpoints();
    check_friction_trip();
    memset(memory, 0xff, sizeof(memory));
    boot(1);
    check_reverted_edits();
    check_thermal_calibration();
    const uint16_t indices[] = {0x1170, 0x1180, 0x1190, 0x11A0, 0x1310, 0x1320, 0x1330};
    const float values[] = {project_config.pole_pairs + 1,
                            project_config.actuator_rated_current_a * .9f,
                            project_config.motor_rated_speed_rpm * .95f,
                            project_config.motor_max_speed_rpm * 1.02f,
                            project_config.ratio * .98f,
                            project_config.rated_output_torque_nm * .9f,
                            project_config.max_output_torque_nm * 1.1f};
    const float sweep = parameter_config_value(&drive.config, 0x5002);
    const float inertia = parameter_config_value(&drive.config, 0x7002);
    const uint32_t context = params.backup_context;
    for (unsigned i = 0; i < params.count; ++i) {
        uint16_t index = params.definitions[i].index;
        assert(index != 0x1260 && index != 0x5110 && !(index >= 0x8310 && index <= 0x8370));
    }
    assert(request(PARAMETER_WRITE, 0x1260, 100, true) == PARAMETER_INVALID);
    if (project_config.torque.sensor_enabled && project_config.torque.zero.output_step_rad > 0) {
        assert(request(PARAMETER_WRITE, 0x1250, 100, true) == PARAMETER_READONLY);
        assert(request(PARAMETER_WRITE, 0x1270, .01f, true) == PARAMETER_OK);
        assert(read_sdo(0x1270) == .01f);
    }
    const float keep_kt = parameter_config_value(&project_config, 0x6001);
    const float keep_limit = parameter_config_value(&project_config, 0x6008);
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(!read_sdo_bool(0x42C0) && !drive.config.torque.controller.enabled);
        assert(request(PARAMETER_TUNE, 0x4220, .75f, false) == PARAMETER_OK);
        assert(read_sdo(0x4220) == keep_kt &&
               parameter_config_value(&drive.config, 0x6001) == .75f);
        assert(request(PARAMETER_TUNE, 0x4250, 9.5f, false) == PARAMETER_OK);
        assert(read_sdo(0x4250) == keep_limit &&
               parameter_config_value(&drive.config, 0x6008) == 9.5f);
        drive.config.torque.controller.kt = .6f;
        drive.config.torque.controller.limit_nm = 7.5f;
        assert(request(PARAMETER_INFO, 0, 0, true) == PARAMETER_OK);
        assert(read_sdo(0x4220) == keep_kt && parameter_config_value(&drive.config, 0x6001) == .6f);
        assert(read_sdo(0x4250) == keep_limit &&
               parameter_config_value(&drive.config, 0x6008) == 7.5f);
        const float gain = read_sdo(0x4240);
        assert(request(PARAMETER_TUNE, 0x1170, 11, true) == PARAMETER_READONLY);
        assert(request(PARAMETER_TUNE, 0x4240, 1.25f, false) == PARAMETER_OK);
        assert(read_sdo(0x4240) == gain && parameter_config_value(&drive.config, 0x6003) == 1.25f);
        assert(request(PARAMETER_WRITE, 0x4240, 1.5f, false) == PARAMETER_OK);
        assert(read_sdo(0x4240) == 1.5f && parameter_config_value(&drive.config, 0x6003) == 1.5f);
        assert(request(PARAMETER_WRITE, 0x4250, 14.0f, false) == PARAMETER_OK);
        assert(read_sdo(0x4250) == 14.0f && parameter_config_value(&drive.config, 0x6008) == 14.0f);
    }
    assert(request(PARAMETER_WRITE, 0x2130, .005f, true) == PARAMETER_OK);
    const float scale = 1.f / (.005f * project_config.board_amp_gain);
    assert(fabsf(read_sdo(0x2150) - scale) < .001f);
    assert(request(PARAMETER_WRITE, 0x2170, 25.f, true) == PARAMETER_OK);
    assert(request(PARAMETER_WRITE, 0x2180, project_config.board_peak_current_a + 1, true) ==
           PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x2220, 18.5f, true) == PARAMETER_OK);
    if (project_config.fault_enabled_mask & FAULT_COMMAND) {
        assert(request(PARAMETER_WRITE, 0xD810, 150.f, true) == PARAMETER_OK);
        assert(drive.config.command_timeout_us == 150000);
    }
    if (project_config.fault_enabled_mask & FAULT_ENCODER_TIMEOUT) {
        assert(request(PARAMETER_WRITE, 0xD910, 3.f, true) == PARAMETER_OK);
        assert(drive.config.motor_fresh_timeout_us == 3000);
    }
    if (project_config.fault_enabled_mask & FAULT_TORQUE_TIMEOUT) {
        assert(request(PARAMETER_WRITE, 0xDB10, 6.f, true) == PARAMETER_OK);
        assert(drive.config.torque_fresh_us == 6000);
    }
    drive.aligned = drive.output_direction_ready = true;
    params.completed_calibrations = 7;
    assert(request(PARAMETER_WRITE, 0x1170, 2.5f, true) == PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1310, 0, true) == PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1180, project_config.actuator_peak_current_a + 1, true) ==
           PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1190, project_config.motor_max_speed_rpm + 1, true) ==
           PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1320, project_config.max_output_torque_nm + 1, true) ==
           PARAMETER_INVALID);
    assert(drive.aligned && params.backup_context == context);
    if (project_config.sensorless.source && project_config.flux_observer_enabled &&
        project_config.sliding_mode_observer_enabled) {
        const float target_observer = project_config.sensorless.source == 1u ? 2.0f : 1.0f;
        assert(request(PARAMETER_WRITE, 0x6110, 0.0f, true) == PARAMETER_INVALID);
        assert(request(PARAMETER_WRITE, 0x6110, 3.0f, true) == PARAMETER_INVALID);
        assert(request(PARAMETER_WRITE, 0x6110, target_observer, false) == PARAMETER_BUSY);
        assert(request(PARAMETER_WRITE, 0x6110, target_observer, true) == PARAMETER_OK);
        assert(read_sdo(0x6110) == target_observer);
        assert(drive.config.sensorless.source == (uint32_t)target_observer);
    }
    if (project_config.motor_ntc_model) {
        assert(request(PARAMETER_WRITE, 0x11B0, 5, true) == PARAMETER_INVALID);
        assert(request(PARAMETER_WRITE, 0x11B0, 3, false) == PARAMETER_BUSY);
        assert(request(PARAMETER_WRITE, 0x11B0, 3, true) == PARAMETER_OK);
    }
    if (project_config.encoder_baud) {
        assert(request(PARAMETER_WRITE, 0x1410, 123456, true) == PARAMETER_INVALID);
        assert(request(PARAMETER_WRITE, 0x1410, 2500000, true) == PARAMETER_OK);
    }
    if (project_config.torque_sensor_model) {
        assert(request(PARAMETER_WRITE, 0x1290, 6100000, true) == PARAMETER_INVALID);
        assert(request(PARAMETER_WRITE, 0x1290, 460800, true) == PARAMETER_OK);
        assert(request(PARAMETER_WRITE, 0x1280, 4, true) == PARAMETER_INVALID);
        assert(request(PARAMETER_WRITE, 0x1280, 2, true) == PARAMETER_OK);
        TorqueSensorState sensor;
        TorqueSensorConfig cfg = torque_sensor_uart_config.sensor;
        for (unsigned id = 1; id <= 3; ++id) {
            cfg.model = (TorqueSensorModel)id;
            assert(torque_sensor_init(&sensor, &cfg, 0));
            assert(sensor.driver->model == cfg.model && sensor.driver->start_size > 0);
        }
        cfg.model = TORQUE_SENSOR_XH;
        assert(!torque_sensor_init(&sensor, &cfg, 0));
    }
    for (unsigned i = 0; i < 7; ++i) {
        assert(request(PARAMETER_WRITE, indices[i], values[i], false) == PARAMETER_BUSY);
        assert(request(PARAMETER_WRITE, indices[i], values[i], true) == PARAMETER_OK);
        assert(read_sdo(indices[i]) == values[i]);
    }
    assert(drive.aligned && drive.output_direction_ready && params.completed_calibrations == 7);
    assert(params.backup_context == context &&
           drive.config.pole_pairs == project_config.pole_pairs);
    assert(drive.config.ratio == project_config.ratio &&
           drive.config.board_shunt_ohm == project_config.board_shunt_ohm);
    assert(drive.config.actuator_rated_current_a == values[1]);
    assert(drive.config.max_output_torque_nm == values[6]);
    assert(request(PARAMETER_SAVE, 0, 0, true) == PARAMETER_OK);
    assert(params.backup_context == context && drive.config.ratio == project_config.ratio);
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(parameter_config_value(&drive.config, 0x6003) == 1.5f);
        assert(parameter_config_value(&drive.config, 0x6008) == 14.0f);
    }
    boot(2);
    assert(params.backup_context != context);
    assert(drive.config.pole_pairs == values[0] && drive.config.ratio == values[4]);
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(parameter_config_value(&drive.config, 0x6003) == 1.5f);
        assert(parameter_config_value(&drive.config, 0x6008) == 14.0f);
        assert(parameter_config_value(&drive.config, 0x6001) == keep_kt);
    }
    if (project_config.fault_enabled_mask & FAULT_COMMAND)
        assert(drive.config.command_timeout_us == 150000);
    if (project_config.fault_enabled_mask & FAULT_ENCODER_TIMEOUT)
        assert(drive.config.motor_fresh_timeout_us == 3000);
    if (project_config.fault_enabled_mask & FAULT_TORQUE_TIMEOUT)
        assert(drive.config.torque_fresh_us == 6000);
    assert(drive.config.board_bus_scale == 18.5f);
    assert(drive.config.offset_samples == 500 &&
           fabsf(drive.config.adc_current_scale_a[0] - 3.3f * scale) < .001f);
    assert(fabsf(parameter_config_value(&drive.config, 0x7002) - inertia) < 1e-9f);
    assert(fabsf(parameter_config_value(&drive.config, 0x5002) - sweep) < 1e-5f);
    assert(fabsf(drive.config.speed.speed_limit_rad_s - values[3] / values[4] * .10471975512f) <
           1e-4f);
    for (unsigned i = 0; i < 7; ++i)
        assert(read_sdo(indices[i]) == values[i]);
    if (project_config.sensorless.source && project_config.flux_observer_enabled &&
        project_config.sliding_mode_observer_enabled) {
        const float target_observer = project_config.sensorless.source == 1u ? 2.0f : 1.0f;
        assert(read_sdo(0x6110) == target_observer);
        assert(drive.config.sensorless.source == (uint32_t)target_observer);
    }
    if (project_config.motor_ntc_model)
        assert(read_sdo(0x11B0) == 3);
    if (project_config.encoder_baud)
        assert(read_sdo(0x1410) == 2500000);
    if (project_config.torque_sensor_model) {
        assert(read_sdo(0x1280) == TORQUE_SENSOR_SMH);
        assert(read_sdo(0x1290) == 460800);
    }
    DriveSetpoint ref;
    drive_state_setpoint(&drive, &ref);
    ref.parameter_revision = params.revision;
    CurrentLoopState loop;
    assert(current_loop_init(&loop, &project_current_config));
    current_loop_step(&loop, &(DriveFrame){0}, &ref);
    assert(loop.config.pole_pairs == values[0]);
    assert(request(PARAMETER_DEFAULTS, 0, 0, true) == PARAMETER_OK);
    assert(read_sdo(0x1170) == project_config.pole_pairs &&
           read_sdo(0x1310) == project_config.ratio);
    assert(drive.config.pole_pairs == values[0] && drive.config.ratio == values[4]);
    assert(drive.config.actuator_rated_current_a == project_config.actuator_rated_current_a);
    assert(request(PARAMETER_RESTORE, 0, 0, true) == PARAMETER_OK);
    assert(read_sdo(0x1170) == values[0] && read_sdo(0x1310) == values[4]);
    assert(drive.config.actuator_rated_current_a == values[1]);
    printf("PASS actuator SDO (%u device entries)\n", (unsigned)params.count);
    return 0;
}
