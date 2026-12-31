#include "calibration.h"
#include "float16.h"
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
        motor.harmonic_reducer_torque_ripple_identification.active = kind == 5;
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
        frame.motor_angle_rad =
            ref.electrical_velocity_rad_s / ref.pole_pairs * frame.now_us * 1e-6f;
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
    ref.electrical_velocity_rad_s = 2313;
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
    motor.torque.motor_velocity = -1000.f / motor.config.pole_pairs;
    DriveSetpoint ref;
    drive_state_setpoint(&motor, &ref);
    assert(ref.enabled && ref.friction_calibration && ref.current.current_limit_a == 2);
    assert(fabsf(ref.electrical_velocity_rad_s + 1000) < .001f);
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
    if (project_config.board_hardware_profile == 0u)
        replay_encoder_jitter(loop, frame, ref);
    if (ref.current.flux_wb > 0 && ref.current.flux_wb < .02f) {
        const unsigned jitter = loop.config.sample_period_us / 4;
        const float nominal = test_voltage(loop, frame, ref, 0);
        const float filtered = test_voltage(loop, frame, ref, jitter);
        DriveSetpoint normal = ref;
        normal.friction_calibration = false;
        const float raw = test_voltage(loop, frame, normal, jitter);
        printf("FF velocity jitter test (V) nominal %.5f raw %.5f filtered %.5f\n",
               nominal,
               raw,
               filtered);
        assert(nominal > 0 && fabsf(filtered - nominal) < nominal * .001f);
        assert(fabsf(raw - nominal) > nominal * .02f);
    }
    ref.electrical_velocity_rad_s = 0;
    {
        CurrentLoopState soft_loop = loop;
        DriveFrame soft_frame = frame;
        const unsigned persist_steps = 2000u / soft_loop.config.sample_period_us;
        for (unsigned step = 0; step < persist_steps; ++step) {
            soft_frame.now_us += soft_loop.config.sample_period_us;
            soft_frame.motor_sample_us = soft_frame.now_us;
            const float p = 2.4f;
            soft_frame.phase_adc[1] = .5f + p / soft_loop.config.adc_current_scale_a[1];
            soft_frame.phase_adc[2] = .5f - p / soft_loop.config.adc_current_scale_a[2];
            current_loop_step(&soft_loop, &soft_frame, &ref);
            assert(soft_loop.sample.friction_overcurrent == (step + 1 == persist_steps));
        }
    }
    for (int sample = 0; sample < 6; ++sample) {
        frame.now_us += loop.config.sample_period_us;
        frame.motor_sample_us = frame.now_us;
        float peak = sample == 1 ? 1.9f : (sample == 2 ? 3.6f : 0);
        frame.phase_adc[1] = .5f + peak / loop.config.adc_current_scale_a[1];
        frame.phase_adc[2] = .5f - peak / loop.config.adc_current_scale_a[2];
        current_loop_step(&loop, &frame, &ref);
        assert(loop.sample.friction_overcurrent == (sample >= 2));
        if (sample >= 1)
            assert(loop.sample.output.gate_enabled == (sample == 1));
    }
    drive_state_capture(&motor, &loop.sample);
    friction_calibration_step(&motor, 1000);
    assert(motor.calibration_error == CAL_REASON_FRICTION_LIMIT && !motor.calibrating);
    assert(motor.previous_output.error_code == 0xff43);
    assert(!(motor.previous_output.calibration_progress >> 24));
    HostMailbox reply = {.version = HOST_MAILBOX_VERSION};
    HostState host = {.tuning_sequence = 4, .tuning_status = 2};
    host_feedback(&host, &reply, &motor.sample.frame, &motor.config, &motor.previous_output);
    assert(reply.feedback.error_code == 0xff43 && reply.feedback.tuning_status == 2);
    assert(reply.feedback.tuning_sequence == 4 && (reply.command_echo.features & 3) == 3);
    assert((reply.command_echo.features & HOST_FEATURE_INPUT_POWER) != 0u);
    assert((reply.command_echo.flags >> 16) == 0u);
    assert((reply.feedback.calibration_progress >> 16) == 0x5f);
    assert(host_feedback_checksum(&reply) == reply.reserved_out);
    reply.feedback.error_code ^= 1;
    assert(host_feedback_checksum(&reply) != reply.reserved_out);
    {
        DriveOutput live_out = motor.previous_output;
        live_out.gate_enabled = true;
        live_out.short_circuit = false;
        live_out.input_power_w = 15.25f;
        HostState owned_host = {
            .owner = 0x52544C4Bu,
            .command_commit = 2u,
            .command_session = 0x52544C4Bu,
            .statusword = 0x27u,
        };
        host_feedback(&owned_host, &reply, &motor.sample.frame, &motor.config, &live_out);
        assert((reply.command_echo.flags & 0xffu) == 3u);
        assert(fabsf(float16_decode((uint16_t)(reply.command_echo.flags >> 16)) - 15.25f) < 1e-3f);
        assert(host_feedback_checksum(&reply) == reply.reserved_out);
    }
    static SdoService log;
    log.log_store.available = true;
    sdo_log_capture(&log, &motor, 1);
    sdo_log_capture(&log, &motor, 2);
    assert(log.backup_log_count == 1 && log.backup_log_queue[0].error_code == 0xff43);
    motor.previous_output.error_code = 0;
    sdo_log_capture(&log, &motor, 3);
    assert(log.backup_log_count == 2 && log.backup_log_queue[1].error_code == 0);
    assert(!motor.friction_identification.completed && !motor.calibration_iq_a);
    drive_state_setpoint(&motor, &ref);
    assert(!ref.friction_calibration && ref.current.current_limit_a == 3);
    frame.motor_sample_us = frame.now_us += loop.config.sample_period_us;
    current_loop_step(&loop, &frame, &ref);
    assert(!loop.sample.friction_overcurrent);
}

static float read_sdo(uint16_t index) {
    for (unsigned i = 0; i < sdo.count; ++i) {
        if (sdo.definitions[i].id != index)
            continue;
        assert(request(SDO_OP_DESCRIBE, i, 0, true) == SDO_OK);
        const uint32_t expected_type =
            (index == 0x1501u || index == 0x1601u) ? SDO_TYPE_CURVE : SDO_TYPE_FLOAT32;
        assert(box.response[7] == index && box.response[9] == expected_type);
        assert(box.response[8] == 0 && !(box.response[10] & 16));
        if (index < 0x3000)
            assert(box.response[10] & SDO_FLAG_DISABLED);
        assert(request_ext(SDO_OP_DESCRIBE, i, 0, true, 0x3156494Cu) == SDO_OK);
        assert((box.response[10] & 16) &&
               sdo_float_value(box.response[8]) ==
                   sdo_config_value(&drive.config, sdo.definitions[i].id));
        return sdo_float_value(box.response[11]);
    }
    assert(!"missing SDO");
    return NAN;
}

static bool read_sdo_bool(uint16_t index) {
    for (unsigned i = 0; i < sdo.count; ++i) {
        if (sdo.definitions[i].id != index)
            continue;
        assert(request(SDO_OP_DESCRIBE, i, 0, true) == SDO_OK);
        assert(box.response[7] == index && box.response[9] == SDO_TYPE_BOOLEAN);
        assert(box.response[8] == 0 && !(box.response[10] & 16));
        assert(request_ext(SDO_OP_DESCRIBE, i, 0, true, 0x3156494Cu) == SDO_OK);
        assert((box.response[10] & 16) &&
               (float)box.response[8] == sdo_config_value(&drive.config, sdo.definitions[i].id));
        return box.response[11] != 0u;
    }
    assert(!"missing boolean SDO");
    return false;
}

static void check_thermal_calibration(void) {
    if (!project_config.friction_identification_enabled)
        return;
    assert(read_sdo(0x9304) == 0 && read_sdo(0x9303) == .2f);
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
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        drive.friction_table.point[i][FT_MEAN_C] = friction_target(i);
        drive.thermal.reports[i].fit.sigma0_a_rad = 300 + i;
        drive.thermal.reports[i].velocity[24] = i + .5f;
    }
    drive.thermal.candidate = drive.friction_table;
    assert(request(SDO_OP_INFO, 0, 0, true) == SDO_OK);
    assert(box.response[9] == 0x31544607u && sdo_float_value(box.response[26]) == 70);
    for (unsigned i = 0; i < FT_POINTS; ++i) {
        assert(request(SDO_OP_FRICTION, 3 * i + 2, 0, true) == SDO_OK);
        assert(box.response[15] == 24 && sdo_float_value(box.response[16]) == i + .5f);
        assert(sdo_float_value(box.response[41]) == 300 + i);
        assert(box.response[49] == (0x54700000u | (i << 16) | (3000 + 2000 * i)));
    }
    assert(request(SDO_OP_FRICTION, 9, 0, true) != SDO_OK);
    boot(1);
}

static uint32_t table_req(uint32_t subop,
                          uint32_t id,
                          uint32_t arg5,
                          uint32_t arg6,
                          const uint8_t *payload,
                          uint32_t payload_len,
                          bool disabled) {
    if (payload && payload_len) {
        memset((void *)box.reserved, 0, sizeof(box.reserved));
        memcpy((void *)box.reserved, payload, payload_len);
    }
    const uint32_t sequence = ++request_sequence;
    uint32_t words[16] = {sequence, 7, SDO_OP_TABLE, subop, id, arg5, arg6, sdo.revision, sdo.boot};
    words[15] = checksum_crc32(words, 60);
    memcpy(box.request, words, sizeof(words));
    for (unsigned i = 0; i < 4000 && box.response[0] != sequence; ++i)
        sdo_service(&sdo, &drive, &project_config, &box, 1, 7, sdo.revision, true, disabled);
    assert(box.response[0] == sequence);
    return box.response[1];
}

static uint32_t write_table_blob(uint32_t id, const uint8_t *blob, uint32_t len, bool disabled) {
    for (uint32_t off = 0u; off < len; off += 176u) {
        const uint32_t chunk = len - off > 176u ? 176u : len - off;
        const uint32_t st = table_req(SDO_TABLE_OP_STAGE,
                                      id,
                                      off | (chunk << 16),
                                      checksum_crc32(blob + off, chunk),
                                      blob + off,
                                      chunk,
                                      disabled);
        if (st != SDO_OK)
            return st;
    }
    return table_req(SDO_TABLE_OP_COMMIT, id, len, checksum_crc32(blob, len), NULL, 0u, disabled);
}

static void check_curve_tables(void) {
    assert(read_sdo(0x1501) == (float)project_config.torque_calibration.count);
    assert(read_sdo(0x1601) == (float)project_config.stall_curve.count);
    assert(request(SDO_OP_WRITE, 0x1501, 2.0f, true) == SDO_INVALID);
    assert(request(SDO_OP_WRITE, 0x1601, 2.0f, true) == SDO_INVALID);
    TorqueCalibration tq = {.count = 32u};
    StallCurve st = {.count = 32u};
    for (uint32_t i = 0u; i < 32u; ++i) {
        tq.current_a[i] = (float)i * 0.5f;
        tq.torque_nm[i] = (float)i * 1.25f;
        st.current_a[i] = 2.0f + (float)i * 1.0f;
        st.duration_s[i] = 64.0f - (float)i * 1.5f;
    }
    uint8_t tq_blob[SDO_TABLE_MAX_BYTES];
    uint8_t st_blob[SDO_TABLE_MAX_BYTES];
    const uint32_t tq_len = sdo_torque_table_encode(&tq, tq_blob);
    const uint32_t st_len = sdo_stall_table_encode(&st, st_blob);
    assert(tq_len == 4u + 32u * 8u && st_len == 4u + 32u * 8u);
    assert(write_table_blob(0x1501, tq_blob, tq_len, false) == SDO_BUSY);
    assert(write_table_blob(0x1501, tq_blob, tq_len, true) == SDO_OK);
    assert(write_table_blob(0x1601, st_blob, st_len, true) == SDO_OK);
    assert(drive.config.torque_calibration.count == 32u);
    assert(drive.config.stall_curve.count == 32u);
    assert(read_sdo(0x1501) == 32.0f && read_sdo(0x1601) == 32.0f);
    assert(box.response[6] & 4u);
    assert(table_req(SDO_TABLE_OP_READ, 0x1501, 0u, 0u, NULL, 0u, true) == SDO_OK);
    assert(box.response[9] == 32u && box.response[10] == 0u && box.response[11] == 16u);
    assert(sdo_float_value(box.response[12 + 2 * 15]) == 7.5f &&
           sdo_float_value(box.response[13 + 2 * 15]) == 18.75f);
    assert(table_req(SDO_TABLE_OP_READ, 0x1501, 1u, 0u, NULL, 0u, true) == SDO_OK);
    assert(box.response[9] == 32u && box.response[10] == 16u && box.response[11] == 16u);
    assert(sdo_float_value(box.response[12 + 2 * 15]) == 15.5f &&
           sdo_float_value(box.response[13 + 2 * 15]) == 38.75f);
    assert(table_req(SDO_TABLE_OP_READ, 0x1601, 1u, 0u, NULL, 0u, true) == SDO_OK);
    assert(box.response[9] == 32u && box.response[11] == 16u);
    assert(sdo_float_value(box.response[12 + 2 * 15]) == 33.0f &&
           sdo_float_value(box.response[13 + 2 * 15]) == 17.5f);
    StallCurve bad = {.count = 2u, .current_a = {10.0f, 5.0f}, .duration_s = {20.0f, 10.0f}};
    uint8_t bad_blob[SDO_TABLE_MAX_BYTES];
    const uint32_t bad_len = sdo_stall_table_encode(&bad, bad_blob);
    assert(write_table_blob(0x1601, bad_blob, bad_len, true) == SDO_INVALID);
    assert(request(SDO_OP_SAVE, 0, 0, true) == SDO_OK);
    boot(2);
    assert(drive.config.torque_calibration.count == 32u);
    assert(drive.config.stall_curve.count == 32u);
    assert(drive.config.torque_calibration.torque_nm[31] == 38.75f);
    assert(drive.config.stall_curve.duration_s[31] == 17.5f);
    assert(request(SDO_OP_DEFAULTS, 0, 0, true) == SDO_OK);
    assert(drive.config.torque_calibration.count == project_config.torque_calibration.count);
    assert(drive.config.stall_curve.count == project_config.stall_curve.count);
    assert(request(SDO_OP_RESTORE, 0, 0, true) == SDO_OK);
    assert(drive.config.torque_calibration.count == 32u);
    assert(drive.config.stall_curve.count == 32u);
    memset(memory, 0xff, sizeof(memory));
    boot(1);
}

static void check_reverted_edits(void) {
    const float poles = read_sdo(0x1101);
    const float ratio = read_sdo(0x1201);
    const float velocity = read_sdo(0x9202);
    const float inertia = read_sdo(0x1106);
    assert(!(box.response[6] & 4u));
    assert(request(SDO_OP_WRITE, 0x1101, poles + 1, true) == SDO_OK);
    assert(box.response[6] & 4u);
    assert(request(SDO_OP_WRITE, 0x1201, ratio * .98f, true) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x1101, poles, true) == SDO_OK);
    assert(box.response[6] & 4u);
    assert(request(SDO_OP_WRITE, 0x1201, ratio, true) == SDO_OK);
    assert(!(box.response[6] & 4u));
    assert(read_sdo(0x9202) == velocity);
    assert(read_sdo(0x1106) == inertia);
    const float adjacent = inertia > 0.0f ? nextafterf(inertia, INFINITY) : 0.0001f;
    assert(request(SDO_OP_WRITE, 0x1106, adjacent, true) == SDO_OK);
    assert((box.response[6] & 4u) && read_sdo(0x1106) == adjacent);
    assert(request(SDO_OP_WRITE, 0x1106, inertia, true) == SDO_OK);
    assert(!(box.response[6] & 4u));
    assert(request(SDO_OP_WRITE, 0x1101, poles, true) == SDO_OK);
    assert(!(box.response[6] & 4u));
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(request(SDO_OP_TUNE, 0x4205, 1.25f, false) == SDO_OK);
        assert(!(box.response[6] & 4u));
        drive.config.torque.controller.kt = .6f;
        drive.config.torque.controller.limit_nm = 7.5f;
        assert(request(SDO_OP_INFO, 0, 0, true) == SDO_OK);
        assert(!(box.response[6] & 4u));
    }
    boot(1);
}

int main(void) {
    check_calibration_setpoints();
    check_friction_trip();
    memset(memory, 0xff, sizeof(memory));
    boot(1);
    check_curve_tables();
    check_reverted_edits();
    check_thermal_calibration();
    const uint16_t indices[] = {0x1101, 0x1107, 0x1109, 0x110A, 0x1201, 0x1202, 0x1203};
    const float values[] = {project_config.pole_pairs + 1,
                            project_config.actuator_rated_current_a * .9f,
                            project_config.motor_rated_velocity_rpm * .95f,
                            project_config.motor_max_velocity_rpm * 1.02f,
                            project_config.ratio * .98f,
                            project_config.rated_output_torque_nm * .9f,
                            project_config.max_output_torque_nm * 1.1f};
    const float sweep = sdo_config_value(&drive.config, 0x9202);
    const float inertia = sdo_config_value(&drive.config, 0x1106);
    const uint32_t context = sdo.backup_context;
    for (unsigned i = 0; i < sdo.count; ++i) {
        uint16_t index = sdo.definitions[i].id;
        assert(index != 0x1260 && index != 0x5110 && index != 0x5130 &&
               !(index >= 0x7310 && index <= 0x7370) && !(index >= 0x8310 && index <= 0x8370));
    }
    assert(read_sdo(0xB101) == 0.0f);
    if (project_config.supported_modes & CONTROL_MODE_BIT(CONTROL_MODE_HM))
        assert(read_sdo(0xB10C) == 37.0f);
    assert(request(SDO_OP_WRITE, 0x1260, 100, true) == SDO_INVALID);
    if (project_config.torque.sensor_enabled && project_config.torque.zero.output_step_rad > 0) {
        assert(request(SDO_OP_WRITE, 0xE403, 100, true) == SDO_READONLY);
        assert(request(SDO_OP_WRITE, 0x1405, .01f, true) == SDO_OK);
        assert(read_sdo(0x1405) == .01f);
    }
    const float keep_kt = sdo_config_value(&project_config, 0x4203);
    const float keep_limit = sdo_config_value(&project_config, 0x4210);
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(!read_sdo_bool(0x4202) && !drive.config.torque.controller.enabled);
        assert(request(SDO_OP_TUNE, 0x4203, .75f, false) == SDO_OK);
        assert(read_sdo(0x4203) == keep_kt && sdo_config_value(&drive.config, 0x4203) == .75f);
        assert(request(SDO_OP_TUNE, 0x4210, 9.5f, false) == SDO_OK);
        assert(read_sdo(0x4210) == keep_limit && sdo_config_value(&drive.config, 0x4210) == 9.5f);
        drive.config.torque.controller.kt = .6f;
        drive.config.torque.controller.limit_nm = 7.5f;
        assert(request(SDO_OP_INFO, 0, 0, true) == SDO_OK);
        assert(read_sdo(0x4203) == keep_kt && sdo_config_value(&drive.config, 0x4203) == .6f);
        assert(read_sdo(0x4210) == keep_limit && sdo_config_value(&drive.config, 0x4210) == 7.5f);
        const float gain = read_sdo(0x4205);
        assert(request(SDO_OP_TUNE, 0x1101, 11, true) == SDO_READONLY);
        assert(request(SDO_OP_TUNE, 0x4205, 1.25f, false) == SDO_OK);
        assert(read_sdo(0x4205) == gain && sdo_config_value(&drive.config, 0x4205) == 1.25f);
        assert(request(SDO_OP_WRITE, 0x4205, 1.5f, false) == SDO_OK);
        assert(read_sdo(0x4205) == 1.5f && sdo_config_value(&drive.config, 0x4205) == 1.5f);
        assert(request(SDO_OP_WRITE, 0x4210, 14.0f, false) == SDO_OK);
        assert(read_sdo(0x4210) == 14.0f && sdo_config_value(&drive.config, 0x4210) == 14.0f);
        if (project_config.torque.dob.inertia_output_kg_m2 > 0.0f) {
            const float keep_dob_gain = sdo_config_value(&project_config, 0x420C);
            assert(request(SDO_OP_TUNE, 0x420C, 0.35f, false) == SDO_OK);
            assert(read_sdo(0x420C) == keep_dob_gain &&
                   sdo_config_value(&drive.config, 0x420C) == 0.35f);
            assert(request(SDO_OP_WRITE, 0x420D, 15.0f, false) == SDO_OK);
            assert(read_sdo(0x420D) == 15.0f && sdo_config_value(&drive.config, 0x420D) == 15.0f);
            assert(request(SDO_OP_WRITE, 0x420E, 25.0f, false) == SDO_OK);
            assert(read_sdo(0x420E) == 25.0f && sdo_config_value(&drive.config, 0x420E) == 25.0f);
            assert(request(SDO_OP_WRITE, 0x420F, 12.0f, false) == SDO_OK);
            assert(read_sdo(0x420F) == 12.0f && sdo_config_value(&drive.config, 0x420F) == 12.0f);
        }
    }
    assert(fabsf(read_sdo(0x1102) - project_config.current.resistance_ohm * 1000.0f) < 1e-3f);
    assert(fabsf(read_sdo(0x1103) - project_config.current.inductance_d_h * 1000000.0f) < 1e-2f);
    assert(fabsf(read_sdo(0x1104) - project_config.current.inductance_q_h * 1000000.0f) < 1e-2f);
    const float orig_r_mohm = read_sdo(0x1102);
    const float orig_ld_uh = read_sdo(0x1103);
    const float orig_lq_uh = read_sdo(0x1104);
    assert(request(SDO_OP_WRITE, 0x1102, 220.0f, true) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x1103, 180.5f, true) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x1104, 195.0f, true) == SDO_OK);
    assert(fabsf(drive.config.current.resistance_ohm - 0.22f) < 1e-5f);
    assert(fabsf(drive.config.current.inductance_d_h - 1.805e-4f) < 1e-8f);
    assert(fabsf(drive.config.current.inductance_q_h - 1.95e-4f) < 1e-8f);
    assert(request(SDO_OP_WRITE, 0x1102, orig_r_mohm, true) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x1103, orig_ld_uh, true) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x1104, orig_lq_uh, true) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x2103, .005f, true) == SDO_OK);
    const float scale = 1.f / (.005f * project_config.board_amp_gain);
    assert(fabsf(read_sdo(0x2105) - scale) < .001f);
    assert(request(SDO_OP_WRITE, 0x2107, 25.f, true) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x2101, project_config.board_peak_current_a + 1, true) ==
           SDO_INVALID);
    assert(request(SDO_OP_WRITE, 0x2201, 18.5f, true) == SDO_OK);
    if (project_config.board_pwm_hz) {
        assert(request(SDO_OP_WRITE, 0x2401, 25.0f, true) == SDO_OK);
        assert(request(SDO_OP_WRITE, 0x2402, 600.f, true) == SDO_OK);
    }
    assert(request(SDO_OP_WRITE, 0x3101, 2.f, true) == SDO_OK);
    assert(fabsf(read_sdo(0x3106) - .55f) < 1e-6f);
    assert(request(SDO_OP_TUNE, 0x3106, .8f, false) == SDO_OK);
    assert(fabsf(sdo_config_value(&drive.config, 0x3106) - .8f) < 1e-6f);
    assert(request(SDO_OP_WRITE, 0x3106, 0.f, false) == SDO_OK);
    assert(read_sdo(0x3106) == 0.f && drive.config.current.deadtime_compensation == 0.f);
    assert(request(SDO_OP_WRITE, 0x3106, 2.5f, false) == SDO_INVALID);
    assert(request(SDO_OP_WRITE, 0x3106, .55f, false) == SDO_OK);
    assert(request(SDO_OP_WRITE, 0x5101, 1.f, true) == SDO_OK);
    assert(drive.config.modulation.method == MODULATION_SPWM);
    assert(request_bool(SDO_OP_WRITE, 0xA101, true, true) == SDO_OK);
    assert(drive.config.profiling_enabled);
    assert(request_bool(SDO_OP_WRITE, 0xA102, true, true) == SDO_OK);
    assert(drive.config.event_log_enabled);
    if (project_config.motor_temperature_cutoff_hz > 0.0f) {
        assert(read_sdo(0x8101) == project_config.motor_temperature_cutoff_hz);
        assert(request(SDO_OP_WRITE, 0x8101, 0.8f, false) == SDO_OK);
        assert(read_sdo(0x8101) == 0.8f);
        assert(request(SDO_OP_WRITE, 0x8101, project_config.motor_temperature_cutoff_hz, false) ==
               SDO_OK);
    }
    if (project_config.inverter_temperature_cutoff_hz > 0.0f) {
        assert(read_sdo(0x8102) == project_config.inverter_temperature_cutoff_hz);
        assert(request(SDO_OP_WRITE, 0x8102, 0.8f, false) == SDO_OK);
        assert(read_sdo(0x8102) == 0.8f);
        assert(
            request(SDO_OP_WRITE, 0x8102, project_config.inverter_temperature_cutoff_hz, false) ==
            SDO_OK);
    }
    assert(request(SDO_OP_WRITE, 0xD601, 3.0f, true) == SDO_OK);
    if (project_config.phase_loss_enabled &&
        (project_config.fault_enabled_mask & FAULT_PHASE_LOSS)) {
        assert(request(SDO_OP_WRITE, 0xD302, 15.f, true) == SDO_OK);
        assert(drive.config.detection_limits.phase_min_window_us == 15000u);
        assert(runtime_detection_limits.phase_min_window_us == 15000u);
    }
    if (project_config.fault_enabled_mask & FAULT_COMMAND) {
        assert(request(SDO_OP_WRITE, 0xD406, 150.f, true) == SDO_OK);
        assert(drive.config.command_timeout_us == 150000);
    }
    if (project_config.fault_enabled_mask & FAULT_ENCODER_TIMEOUT) {
        assert(request(SDO_OP_WRITE, 0xD501, 3.f, true) == SDO_OK);
        assert(drive.config.motor_fresh_timeout_us == 3000);
    }
    if (project_config.fault_enabled_mask & FAULT_TORQUE_TIMEOUT) {
        assert(request(SDO_OP_WRITE, 0xD504, 6.f, true) == SDO_OK);
        assert(drive.config.torque_fresh_us == 6000);
    }
    drive.aligned = drive.output_direction_ready = true;
    sdo.completed_calibrations = 7;
    assert(request(SDO_OP_WRITE, 0x1101, 2.5f, true) == SDO_INVALID);
    assert(request(SDO_OP_WRITE, 0x1201, 0, true) == SDO_INVALID);
    assert(request(SDO_OP_WRITE, 0x1107, project_config.actuator_peak_current_a + 1, true) ==
           SDO_INVALID);
    assert(request(SDO_OP_WRITE, 0x1109, project_config.motor_max_velocity_rpm + 1, true) ==
           SDO_INVALID);
    assert(request(SDO_OP_WRITE, 0x1202, project_config.max_output_torque_nm + 1, true) ==
           SDO_INVALID);
    assert(drive.aligned && sdo.backup_context == context);
    if (project_config.sensorless.source && project_config.flux_observer_enabled &&
        project_config.sliding_mode_observer_enabled) {
        const float target_observer = project_config.sensorless.source == 1u ? 2.0f : 1.0f;
        assert(request(SDO_OP_WRITE, 0x6101, 0.0f, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x6101, 3.0f, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x6101, target_observer, false) == SDO_BUSY);
        assert(request(SDO_OP_WRITE, 0x6101, target_observer, true) == SDO_OK);
        assert(read_sdo(0x6101) == target_observer);
        assert(drive.config.sensorless.source == (uint32_t)target_observer);
    }
    if (project_config.motor_ntc_model) {
        assert(request(SDO_OP_WRITE, 0x110B, 5, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x110B, 3, false) == SDO_BUSY);
        assert(request(SDO_OP_WRITE, 0x110B, 3, true) == SDO_OK);
    }
    if (project_config.encoder_baud) {
        assert(request(SDO_OP_WRITE, 0x1302, 123456, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x1302, 2500000, true) == SDO_OK);
    }
    if (project_config.torque_sensor_model) {
        assert(request(SDO_OP_WRITE, 0x1402, 6100000, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x1402, 460800, true) == SDO_OK);
        assert(request(SDO_OP_WRITE, 0x1401, 4, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x1401, 2, true) == SDO_OK);
        TorqueSensorState sensor;
        TorqueSensorConfig cfg = torque_sensor_uart_config.sensor;
        for (unsigned id = 1; id <= 3; ++id) {
            cfg.model = (TorqueSensorModel)id;
            assert(torque_sensor_init(&sensor, &cfg, 0));
            assert(sensor.driver->model == cfg.model && sensor.driver->start_size > 0);
        }
        cfg.model = (TorqueSensorModel)4;
        assert(!torque_sensor_init(&sensor, &cfg, 0));
    }
    if (project_config.encoder_model) {
        assert(read_sdo(0x1301) == (float)project_config.encoder_model);
        assert(request(SDO_OP_WRITE, 0x1301, 2.0f, true) == SDO_OK);
        assert(request(SDO_OP_WRITE, 0x1301, 1.0f, true) == SDO_OK);
        assert(request(SDO_OP_WRITE, 0x1301, 3.0f, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x1301, 0.0f, true) == SDO_INVALID);
    }
    if (project_config.torque.tracking_filter_configured) {
        assert(read_sdo(0x8301) == project_config.torque.filter.motor_orders[0]);
        assert(read_sdo(0x8309) == project_config.torque.filter.tracking_q);
        assert(request(SDO_OP_WRITE, 0x8301, 3.0f, true) == SDO_OK);
        assert(request(SDO_OP_WRITE, 0x8309, 4.0f, true) == SDO_OK);
        assert(drive.config.torque.filter.motor_orders[0] == 3.0f);
        assert(drive.config.torque.filter.tracking_q == 4.0f);
    }
    if (project_config.board_hardware_profile == 1u) {
        assert(request(SDO_OP_WRITE, 0x2401, 50.0f, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x2402, 2500.0f, true) == SDO_INVALID);
        assert(read_sdo(0x2501) == 0.0f);
        assert(request(SDO_OP_WRITE, 0x2501, 1.0f, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x2502, 1000.0f, true) == SDO_INVALID);
        assert(read_sdo(0x2601) == 0.0f);
        assert(request(SDO_OP_WRITE, 0x2601, 2.0f, true) == SDO_INVALID);
        assert(request(SDO_OP_WRITE, 0x2601, 4.0f, true) == SDO_OK);
        assert(read_sdo(0x2601) == 4.0f);
    } else {
        if (project_config.gate_driver_configurable) {
            assert(request(SDO_OP_WRITE, 0x2501, 1.0f, true) == SDO_OK);
            assert(read_sdo(0x2501) == 1.0f);
            assert(request(SDO_OP_WRITE, 0x2502, 75.0f, true) == SDO_INVALID);
            assert(request(SDO_OP_WRITE, 0x2502, 450.0f, true) == SDO_OK);
            assert(request(SDO_OP_WRITE, 0x2503, 900.0f, true) == SDO_OK);
            assert(request(SDO_OP_WRITE, 0x2504, 300.0f, true) == SDO_OK);
            assert(request(SDO_OP_WRITE, 0x2505, 600.0f, true) == SDO_OK);
            assert(request(SDO_OP_WRITE, 0x2506, 150.0f, true) == SDO_INVALID);
            assert(request(SDO_OP_WRITE, 0x2506, 200.0f, true) == SDO_OK);
            assert(request(SDO_OP_WRITE, 0x2507, 250.0f, true) == SDO_INVALID);
            assert(request(SDO_OP_WRITE, 0x2507, 800.0f, true) == SDO_OK);
            assert(request(SDO_OP_WRITE, 0x2508, 3.0f, true) == SDO_INVALID);
            assert(request(SDO_OP_WRITE, 0x2508, 4.0f, true) == SDO_OK);
            assert(read_sdo(0x2502) == 450.0f && read_sdo(0x2503) == 900.0f);
            assert(read_sdo(0x2504) == 300.0f && read_sdo(0x2505) == 600.0f);
            assert(read_sdo(0x2506) == 200.0f && read_sdo(0x2507) == 800.0f &&
                   read_sdo(0x2508) == 4.0f);
        }
    }
    const bool has_full_closed_loop_sdo =
        (project_config.supported_modes &
         (CONTROL_MODE_BIT(CONTROL_MODE_PP) | CONTROL_MODE_BIT(CONTROL_MODE_CSP))) &&
        (project_config.position_output_axis || project_config.torque.zero_output_encoder);
    if (has_full_closed_loop_sdo) {
        const bool toggled = !project_config.position.full_closed_loop;
        assert(read_sdo_bool(0x4502) == project_config.position.full_closed_loop);
        assert(request_bool(SDO_OP_WRITE, 0x4502, toggled, false) == SDO_BUSY);
        drive.position_origin_ready = true;
        drive.motion.initialized = true;
        assert(request_bool(SDO_OP_WRITE, 0x4502, toggled, true) == SDO_OK);
        assert(drive.config.position.full_closed_loop == toggled);
        assert(!drive.position_origin_ready && !drive.motion.initialized);
        assert(read_sdo_bool(0x4502) == toggled);
    } else {
        assert(request_bool(SDO_OP_WRITE, 0x4502, true, true) == SDO_INVALID);
    }
    for (unsigned i = 0; i < 7; ++i) {
        assert(request(SDO_OP_WRITE, indices[i], values[i], false) == SDO_BUSY);
        assert(request(SDO_OP_WRITE, indices[i], values[i], true) == SDO_OK);
        assert(read_sdo(indices[i]) == values[i]);
    }
    assert(drive.aligned && drive.output_direction_ready && sdo.completed_calibrations == 7);
    assert(sdo.backup_context == context && drive.config.pole_pairs == project_config.pole_pairs);
    assert(drive.config.ratio == project_config.ratio &&
           drive.config.board_shunt_ohm == project_config.board_shunt_ohm);
    assert(drive.config.actuator_rated_current_a == values[1]);
    assert(drive.config.max_output_torque_nm == values[6]);
    assert(request(SDO_OP_SAVE, 0, 0, true) == SDO_OK);
    assert(sdo.backup_context == context && drive.config.ratio == project_config.ratio);
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(sdo_config_value(&drive.config, 0x4205) == 1.5f);
        assert(sdo_config_value(&drive.config, 0x4210) == 14.0f);
    }
    boot(2);
    assert(sdo.backup_context != context);
    assert(drive.config.pole_pairs == values[0] && drive.config.ratio == values[4]);
    if (torque_controller_configured(&project_config.torque.controller)) {
        assert(sdo_config_value(&drive.config, 0x4205) == 1.5f);
        assert(sdo_config_value(&drive.config, 0x4210) == 14.0f);
        assert(sdo_config_value(&drive.config, 0x4203) == keep_kt);
    }
    if (project_config.fault_enabled_mask & FAULT_COMMAND)
        assert(drive.config.command_timeout_us == 150000);
    if (project_config.fault_enabled_mask & FAULT_ENCODER_TIMEOUT)
        assert(drive.config.motor_fresh_timeout_us == 3000);
    if (project_config.fault_enabled_mask & FAULT_TORQUE_TIMEOUT)
        assert(drive.config.torque_fresh_us == 6000);
    assert(drive.config.board_bus_scale == 18.5f);
    if (project_config.board_pwm_hz) {
        assert(drive.config.board_pwm_hz == 25000u && drive.config.board_deadtime_ns == 600u);
    }
    assert(drive.config.current_divider == 2u);
    assert(drive.config.modulation.method == MODULATION_SPWM);
    assert(drive.config.profiling_enabled && drive.config.event_log_enabled);
    assert(fabsf(drive.config.adc_offset_tolerance - 0.03f) < 1e-5f);
    if (project_config.phase_loss_enabled &&
        (project_config.fault_enabled_mask & FAULT_PHASE_LOSS)) {
        assert(drive.config.detection_limits.phase_min_window_us == 15000u);
        assert(runtime_detection_limits.phase_min_window_us == 15000u);
    }
    const uint32_t expected_offset_samples = project_config.board_hardware_profile == 1u
                                                 ? 627u
                                                 : (project_config.board_pwm_hz ? 625u : 500u);
    assert(drive.config.offset_samples == expected_offset_samples &&
           fabsf(drive.config.adc_current_scale_a[0] - 3.3f * scale) < .001f);
    assert(fabsf(sdo_config_value(&drive.config, 0x1106) - inertia) < 1e-9f);
    assert(fabsf(sdo_config_value(&drive.config, 0x9202) - sweep) < 1e-5f);
    assert(fabsf(drive.config.velocity.velocity_limit_rad_s -
                 values[3] / values[4] * .10471975512f) < 1e-4f);
    for (unsigned i = 0; i < 7; ++i)
        assert(read_sdo(indices[i]) == values[i]);
    if (project_config.sensorless.source && project_config.flux_observer_enabled &&
        project_config.sliding_mode_observer_enabled) {
        const float target_observer = project_config.sensorless.source == 1u ? 2.0f : 1.0f;
        assert(read_sdo(0x6101) == target_observer);
        assert(drive.config.sensorless.source == (uint32_t)target_observer);
    }
    if (project_config.motor_ntc_model)
        assert(read_sdo(0x110B) == 3);
    if (project_config.encoder_model)
        assert(read_sdo(0x1301) == (float)project_config.encoder_model);
    if (project_config.torque.tracking_filter_configured) {
        assert(read_sdo(0x8301) == 3.0f && read_sdo(0x8309) == 4.0f);
        assert(drive.config.torque.filter.motor_orders[0] == 3.0f);
        assert(drive.config.torque.filter.tracking_q == 4.0f);
    }
    if (project_config.encoder_baud)
        assert(read_sdo(0x1302) == 2500000);
    if (project_config.torque_sensor_model) {
        assert(read_sdo(0x1401) == TORQUE_SENSOR_SMH);
        assert(read_sdo(0x1402) == 460800);
    }
    if (project_config.board_hardware_profile == 1u) {
        assert(drive.config.gate_driver_model == 0u);
        assert(drive.config.gate_driver_enable_level == 0u);
        assert(drive.config.gate_driver_enable_pin == 0xc6u);
        assert(drive.config.board_pwm_timer == 0u);
        assert(drive.config.board_pwm_pins[0] == 0xa0u);
        assert(drive.config.encoder_uart_instance == 4u);
        assert(drive.config.encoder_uart_tx == 0x70u);
        assert(drive.config.encoder_uart_rx == 0x71u);
        assert(drive.config.encoder_uart_de == 0x72u);
        assert(read_sdo(0x2501) == 0.0f && read_sdo(0x2601) == 4.0f);
    } else {
        if (project_config.gate_driver_configurable) {
            assert(drive.config.gate_driver_model == 1u);
            assert(drive.config.gate_driver_enable_level == 1u);
            assert(drive.config.gate_driver_source_high_ma == 450u);
            assert(drive.config.gate_driver_sink_high_ma == 900u);
            assert(drive.config.gate_driver_source_low_ma == 300u);
            assert(drive.config.gate_driver_sink_low_ma == 600u);
            assert(drive.config.gate_driver_deadtime_ns == 200u);
            assert(drive.config.gate_driver_vds_mv == 800u);
            assert(drive.config.gate_driver_deglitch_us == 4u);
            assert(read_sdo(0x2501) == 1.0f && read_sdo(0x2502) == 450.0f &&
                   read_sdo(0x2503) == 900.0f && read_sdo(0x2504) == 300.0f &&
                   read_sdo(0x2505) == 600.0f && read_sdo(0x2506) == 200.0f &&
                   read_sdo(0x2507) == 800.0f && read_sdo(0x2508) == 4.0f);
        }
    }
    if (has_full_closed_loop_sdo) {
        const bool toggled = !project_config.position.full_closed_loop;
        assert(drive.config.position.full_closed_loop == toggled);
        assert(read_sdo_bool(0x4502) == toggled);
    }
    DriveSetpoint ref;
    drive_state_setpoint(&drive, &ref);
    ref.sdo_revision = sdo.revision;
    CurrentLoopState loop;
    assert(current_loop_init(&loop, &project_current_config));
    current_loop_step(&loop, &(DriveFrame){0}, &ref);
    assert(loop.config.pole_pairs == values[0]);
    assert(request(SDO_OP_DEFAULTS, 0, 0, true) == SDO_OK);
    assert(read_sdo(0x1101) == project_config.pole_pairs &&
           read_sdo(0x1201) == project_config.ratio);
    assert(drive.config.pole_pairs == values[0] && drive.config.ratio == values[4]);
    assert(drive.config.actuator_rated_current_a == project_config.actuator_rated_current_a);
    assert(request(SDO_OP_RESTORE, 0, 0, true) == SDO_OK);
    assert(read_sdo(0x1101) == values[0] && read_sdo(0x1201) == values[4]);
    assert(drive.config.actuator_rated_current_a == values[1]);
    printf("PASS actuator SDO (%u device entries)\n", (unsigned)sdo.count);
    return 0;
}
