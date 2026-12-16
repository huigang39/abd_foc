#include "sdo_fixture.h"

static float read_sdo(uint16_t index) {
    for (unsigned i = 0; i < params.count; ++i) {
        if (params.definitions[i].index != index) continue;
        assert(request(PARAMETER_DESCRIBE, i, 0, true) == PARAMETER_OK);
        assert(box.response[7] == index && box.response[9] == PARAMETER_FLOAT32);
        assert(box.response[8] == 0 && !(box.response[10] & 16));
        if (index < 0x4000) assert(box.response[10] & PARAMETER_DISABLED);
        assert(request_ext(PARAMETER_DESCRIBE, i, 0, true, 0x3156494Cu) == PARAMETER_OK);
        assert((box.response[10] & 16) && parameter_float_value(box.response[8]) ==
               parameter_config_value(&drive.config, params.definitions[i].id));
        return parameter_float_value(box.response[11]);
    }
    assert(!"missing SDO");
    return NAN;
}

int main(void) {
    memset(memory, 0xff, sizeof(memory));
    boot(1);
    const uint16_t indices[] = {0x1170, 0x1180, 0x1190, 0x11A0, 0x1310, 0x1320, 0x1330};
    const float values[] = {project_config.pole_pairs + 1, project_config.actuator_rated_current_a * .9f,
        project_config.motor_rated_speed_rpm * .95f, project_config.motor_max_speed_rpm * 1.02f,
        project_config.ratio * .98f, project_config.rated_output_torque_nm * .9f,
        project_config.max_output_torque_nm * 1.1f};
    const float sweep = parameter_config_value(&drive.config, 0x5002);
    const float inertia = parameter_config_value(&drive.config, 0x7002);
    const uint32_t context = params.backup_context;
    for (unsigned i=0; i<params.count; ++i) {
        uint16_t index=params.definitions[i].index;
        assert(index!=0x5110 && !(index>=0x8310 && index<=0x8370));
    }
    const float keep_kt = parameter_config_value(&project_config, 0x6001);
    if (project_config.torque.controller.enabled) {
        assert(request(PARAMETER_TUNE, 0x4220, .75f, false) == PARAMETER_OK);
        assert(read_sdo(0x4220) == keep_kt && parameter_config_value(&drive.config, 0x6001) == .75f);
        const float gain = read_sdo(0x4240);
        assert(request(PARAMETER_TUNE, 0x1170, 11, true) == PARAMETER_READONLY);
        assert(request(PARAMETER_TUNE, 0x4240, 1.25f, false) == PARAMETER_OK);
        assert(read_sdo(0x4240) == gain && parameter_config_value(&drive.config, 0x6003)==1.25f);
        assert(request(PARAMETER_WRITE, 0x4240, 1.5f, true) == PARAMETER_OK);
        assert(read_sdo(0x4240) == 1.5f && parameter_config_value(&drive.config, 0x6003)==1.25f);
    }
    assert(request(PARAMETER_WRITE, 0x2130, .005f, true) == PARAMETER_OK);
    const float scale = 1.f / (.005f * project_config.board_amp_gain);
    assert(fabsf(read_sdo(0x2150) - scale) < .001f);
    assert(request(PARAMETER_WRITE, 0x2170, 25.f, true) == PARAMETER_OK);
    assert(request(PARAMETER_WRITE, 0x2180, project_config.board_peak_current_a+1, true) == PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x2220, 18.5f, true) == PARAMETER_OK);
    if (project_config.fault_enabled_mask & FAULT_COMMAND)
        assert(request(PARAMETER_WRITE, 0xD810, 150.f, true) == PARAMETER_OK);
    if (project_config.fault_enabled_mask & FAULT_ENCODER_TIMEOUT)
        assert(request(PARAMETER_WRITE, 0xD910, 3.f, true) == PARAMETER_OK);
    if (project_config.fault_enabled_mask & FAULT_TORQUE_TIMEOUT)
        assert(request(PARAMETER_WRITE, 0xDB10, 6.f, true) == PARAMETER_OK);
    drive.aligned = drive.output_direction_ready = true;
    params.completed_calibrations = 7;
    assert(request(PARAMETER_WRITE, 0x1170, 2.5f, true) == PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1310, 0, true) == PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1180, project_config.actuator_peak_current_a + 1, true) == PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1190, project_config.motor_max_speed_rpm + 1, true) == PARAMETER_INVALID);
    assert(request(PARAMETER_WRITE, 0x1320, project_config.max_output_torque_nm + 1, true) == PARAMETER_INVALID);
    assert(drive.aligned && params.backup_context == context);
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
    assert(params.backup_context == context && drive.config.pole_pairs == project_config.pole_pairs);
    assert(drive.config.ratio==project_config.ratio && drive.config.board_shunt_ohm==project_config.board_shunt_ohm);
    assert(request(PARAMETER_SAVE, 0, 0, true) == PARAMETER_OK);
    assert(params.backup_context==context && drive.config.ratio==project_config.ratio);
    if (project_config.torque.controller.enabled)
        assert(parameter_config_value(&drive.config, 0x6003)==1.25f);
    boot(2);
    assert(params.backup_context != context);
    assert(drive.config.pole_pairs==values[0] && drive.config.ratio==values[4]);
    if (project_config.torque.controller.enabled) {
        assert(parameter_config_value(&drive.config, 0x6003)==1.5f);
        assert(parameter_config_value(&drive.config, 0x6001)==keep_kt);
    }
    if (project_config.fault_enabled_mask & FAULT_COMMAND) assert(drive.config.command_timeout_us==150000);
    if (project_config.fault_enabled_mask & FAULT_ENCODER_TIMEOUT) assert(drive.config.motor_fresh_timeout_us==3000);
    if (project_config.fault_enabled_mask & FAULT_TORQUE_TIMEOUT) assert(drive.config.torque_fresh_us==6000);
    assert(drive.config.board_bus_scale==18.5f);
    assert(drive.config.offset_samples==500 && fabsf(drive.config.adc_current_scale_a[0]-3.3f*scale)<.001f);
    assert(fabsf(parameter_config_value(&drive.config, 0x7002) - inertia) < 1e-9f);
    assert(fabsf(parameter_config_value(&drive.config, 0x5002) - sweep) < 1e-5f);
    assert(fabsf(drive.config.speed.speed_limit_rad_s - values[3] / values[4] * .10471975512f) < 1e-4f);
    for (unsigned i = 0; i < 7; ++i) assert(read_sdo(indices[i]) == values[i]);
    if (project_config.motor_ntc_model) assert(read_sdo(0x11B0) == 3);
    if (project_config.encoder_baud) assert(read_sdo(0x1410) == 2500000);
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
    assert(read_sdo(0x1170) == project_config.pole_pairs && read_sdo(0x1310) == project_config.ratio);
    assert(drive.config.pole_pairs == values[0] && drive.config.ratio == values[4]);
    assert(request(PARAMETER_RESTORE, 0, 0, true) == PARAMETER_OK);
    assert(read_sdo(0x1170) == values[0] && read_sdo(0x1310) == values[4]);
    printf("PASS actuator SDO (%u device entries)\n", (unsigned)params.count);
    return 0;
}
