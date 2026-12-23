#include "boot_foe.h"
#include "boot_handoff.h"
#include "control.h"
#include "control_step.h"
#include "drive.h"
#include "drive_state.h"
#include "fault.h"
#include "flash_io.h"
#include "io_exchange.h"
#include "sample_pwm.h"
#include <assert.h>
#include <math.h>
#include <string.h>

const DriveConfig project_config = {0};

uint32_t calibration_progress(const DriveState *state, const DriveOutput *output) {
    (void)state;
    (void)output;
    return 0u;
}

typedef struct {
    uint8_t memory[16384];
    uint32_t base;
} MockFlash;

static bool mock_flash_read(void *context, uint32_t address, void *data, size_t bytes) {
    MockFlash *flash = context;
    if (address < flash->base)
        return false;
    const uint32_t offset = address - flash->base;
    if (offset + bytes > sizeof(flash->memory))
        return false;
    memcpy(data, flash->memory + offset, bytes);
    return true;
}

static bool mock_flash_write(void *context, uint32_t address, const void *data, size_t bytes) {
    MockFlash *flash = context;
    if (address < flash->base)
        return false;
    const uint32_t offset = address - flash->base;
    if (offset + bytes > sizeof(flash->memory))
        return false;
    memcpy(flash->memory + offset, data, bytes);
    return true;
}

static bool mock_flash_erase(void *context, uint32_t address, uint32_t bytes) {
    MockFlash *flash = context;
    if (address < flash->base)
        return false;
    const uint32_t offset = address - flash->base;
    if (offset + bytes > sizeof(flash->memory))
        return false;
    memset(flash->memory + offset, 0xff, bytes);
    return true;
}

static uint32_t entered_address;

static bool mock_enter(uint32_t address) {
    entered_address = address;
    return true;
}

typedef struct {
    SampleFrame sample;
    PwmFrame applied;
    bool last_permitted;
} MockSamplePwm;

static bool mock_sample_read(void *context, SampleFrame *frame) {
    MockSamplePwm *io = context;
    *frame = io->sample;
    return true;
}

static bool mock_pwm_write(void *context, const PwmFrame *frame, bool permitted) {
    MockSamplePwm *io = context;
    io->applied = *frame;
    io->last_permitted = permitted;
    return true;
}

static void test_flash_io_contract(void) {
    MockFlash mem = {.base = 0x08000000u};
    memset(mem.memory, 0xff, sizeof(mem.memory));
    FlashIo io = {.context = &mem,
                  .read = mock_flash_read,
                  .write = mock_flash_write,
                  .erase = mock_flash_erase};
    io.partitions[FLASH_PARTITION_IMAGE_A] = (FlashPartitionSpec){.address = 0x08000000u,
                                                                  .bytes = 4096u,
                                                                  .erase_bytes = 512u,
                                                                  .program_bytes = 32u,
                                                                  .writable = true};
    io.partitions[FLASH_PARTITION_SDO] = (FlashPartitionSpec){.address = 0x08001000u,
                                                              .bytes = 4096u,
                                                              .erase_bytes = 512u,
                                                              .program_bytes = 32u,
                                                              .writable = true};
    io.partitions[FLASH_PARTITION_APPLICATION] = (FlashPartitionSpec){.address = 0x08002000u,
                                                                      .bytes = 4096u,
                                                                      .erase_bytes = 512u,
                                                                      .program_bytes = 32u,
                                                                      .writable = false};
    uint8_t block[32];
    uint8_t readback[32] = {0};
    for (unsigned i = 0u; i < 32u; ++i)
        block[i] = (uint8_t)(0x40u + i);
    assert(flash_erase(&io, FLASH_PARTITION_SDO, 0u, 512u));
    assert(flash_write(&io, FLASH_PARTITION_SDO, 0u, block, sizeof(block)));
    assert(flash_read(&io, FLASH_PARTITION_SDO, 0u, readback, sizeof(readback)));
    assert(memcmp(block, readback, sizeof(block)) == 0);
    assert(!flash_write(&io, FLASH_PARTITION_SDO, 4u, block, sizeof(block)));
    assert(!flash_write(&io, FLASH_PARTITION_APPLICATION, 0u, block, sizeof(block)));
    assert(!flash_read(&io, FLASH_PARTITION_SDO, 4096u, readback, 1u));
}

static void test_boot_jump_and_foe_slave_bin(void) {
    Bootloader loader = {0};
    loader.ready = true;
    loader.result = BOOT_OK;
    loader.record.phase = BOOT_TRIAL;
    loader.record.pending = 1u;
    loader.record.attempts = 2u;
    loader.manifest.release = 42u;
    BootHandoff handoff = {0};
    entered_address = 0u;
    assert(boot_jump(&handoff,
                     BOOT_REASON_TRIAL,
                     loader.manifest.release,
                     loader.record.pending,
                     loader.record.attempts,
                     0x08040000u,
                     mock_enter));
    assert(entered_address == 0x08040000u);
    BootReason reason = BOOT_REASON_COLD;
    uint32_t image_version = 0u;
    assert(boot_handoff_read(&handoff, &reason, &image_version));
    assert(reason == BOOT_REASON_TRIAL);
    assert(image_version == 42u);
    handoff.image_version = 99u;
    assert(!boot_handoff_valid(&handoff));

    BootFoe foe = {0};
    assert(boot_foe_init(&foe, &loader, 512u, 1000000u, 7u));
    uint8_t wrq[6 + 9] = {2u, 0u};
    boot_write_u32(wrq + 2, 7u);
    memcpy(wrq + 6, "slave.bin", 9u);
    uint8_t response[6] = {0};
    assert(boot_foe_receive(&foe, true, 100u, wrq, sizeof(wrq), response) == 6u);
    assert(response[0] == 5u || response[0] == 4u);
}

static void test_sample_pwm_and_io_exchange(void) {
    MockSamplePwm mock = {0};
    mock.sample.bus_v = 48.0f;
    mock.sample.now_us = 1234u;
    SamplePwmIo io = {.context = &mock, .read = mock_sample_read, .write = mock_pwm_write};
    SampleFrame frame = {0};
    assert(sample_read(&io, &frame));
    assert(frame.bus_v == 48.0f && frame.now_us == 1234u);

    PwmFrame pwm = {.duty = {0.4f, 0.5f, 0.6f}, .gate_enable = true, .short_circuit = false};
    assert(pwm_write(&io, &pwm, false));
    assert(!mock.last_permitted && !mock.applied.gate_enable && mock.applied.duty[0] == 0.0f);
    assert(pwm_write(&io, &pwm, true));
    assert(mock.last_permitted && mock.applied.gate_enable && mock.applied.duty[1] == 0.5f);

    HardwareTransport transport;
    hardware_transport_init(&transport, 9u);
    HardwareTelemetry telemetry = {.session = 9u, .updated_us = 500u, .healthy = true};
    assert(core_exchange_publish(&transport.telemetry, &telemetry, sizeof(telemetry)));
    IoCommand command = {.session = 9u, .updated_us = 600u, .calibration_sequence = 1u};
    IoStatus status = {0};
    assert(io_exchange(&transport, &command, &status, 600u, 1000u));
    assert(status.received && status.healthy && !status.protection_tripped);
}

static void test_control_step_contract(void) {
    DriveState state = {0};
    state.command.valid = true;
    state.command.enable = true;
    state.command.mode = CONTROL_MODE_IF;
    state.command.velocity_rad_s = 2.0f;
    state.config.open_loop.acceleration = 100.0f;
    state.config.ratio = 1.0f;
    state.config.pole_pairs = 7.0f;
    ControlStepInput input = {.elapsed_us = 1000u, .output_permitted = true};
    ControlStepOutput output = {0};
    assert(control_step(&state, &input, &output));
    assert(output.active && output.forced_velocity_rad_s > 0.0f);
    input.output_permitted = false;
    assert(control_step(&state, &input, &output));
    assert(!output.active);
}

static void test_position_full_closed_loop_contract(void) {
    DriveState state = {0};
    state.config.angle_source = ANGLE_ENCODER;
    state.config.ratio = 10.0f;
    state.config.pole_pairs = 7.0f;
    state.config.current.current_limit_a = 10.0f;
    state.config.supported_modes = CONTROL_MODE_BIT(CONTROL_MODE_CSP);
    state.config.position.kp = 5.0f;
    state.config.position.full_closed_loop = true;
    state.config.torque.zero_output_encoder = true;
    state.config.velocity.kp = 2.0f;
    state.config.velocity.output_limit = 10.0f;
    state.config.velocity.velocity_limit_rad_s = 10.0f;
    state.config.velocity_observer.bandwidth_hz = 20.0f;
    state.config.velocity_observer.max_sample_age_s = 0.01f;
    state.config.velocity_observer.max_sample_interval_s = 0.01f;
    state.config.velocity_observer.direction = 1;
    state.config.velocity_observer.resolution_rad = 0.0001f;
    assert(velocity_observer_init(&state.observer, &state.config.velocity_observer));
    assert(velocity_controller_init(&state.config.velocity, &state.velocity));
    state.config.torque_calibration.count = 2;
    state.config.torque_calibration.current_a[0] = 0.0f;
    state.config.torque_calibration.current_a[1] = 10.0f;
    state.config.torque_calibration.torque_nm[0] = 0.0f;
    state.config.torque_calibration.torque_nm[1] = 10.0f;
    state.config.torque.friction.transition_rad_s = 0.1f;
    state.config.torque.friction.limit_a = 1.0f;
    state.config.torque.friction.slew_a_s = 10.0f;
    state.config.loop_dividers.torque = 1u;
    state.config.loop_dividers.velocity = 1u;
    state.config.loop_dividers.position = 1u;
    state.config.fault_enabled_mask = FAULT_ENCODER_TIMEOUT;
    state.config.fault_latched_mask = FAULT_ENCODER_TIMEOUT;
    state.aligned = true;
    state.encoder_direction = 1;
    state.output_encoder_direction = 1;
    state.output_direction_ready = true;
    state.sample.output.offset_ready = true;
    state.sample.output.motor_position_valid = true;
    state.sample.output.output_position_valid = true;
    state.sample.frame.now_us = 1000u;
    state.sample.frame.motor_sample_us = 1000u;
    state.sample.frame.motor_valid = true;
    state.sample.frame.output_valid = true;
    state.sample.frame.motor_angle_rad = 0.0f;
    state.sample.frame.output_angle_rad = 0.8f;
    state.sample.motor_position_rad = 10.0;
    state.sample.output_position_rad = 0.8;
    state.command.valid = true;
    state.command.enable = true;
    state.command.mode = CONTROL_MODE_CSP;
    state.command.position_rad = 0.8f;

    control_loop_step(&state, 1000u);
    assert(state.previous_output.position_valid);
    assert(fabs(state.position_rad - 0.8) < 1e-6);
    assert(fabsf(state.control_timing.velocity_rad_s) < 1e-4f);

    state.sample.frame.now_us = 2000u;
    state.sample.frame.motor_sample_us = 2000u;
    state.command.position_rad = 1.0f;
    control_loop_step(&state, 1000u);
    assert(fabs(state.position_rad - 0.8) < 1e-6);
    assert(fabsf(state.control_timing.velocity_rad_s - 1.0f) < 1e-3f);

    DriveSetpoint ref;
    drive_state_setpoint(&state, &ref);
    assert(ref.enabled && ref.output_feedback_required);

    state.sample.frame.output_valid = false;
    DriveMonitor monitor = {0};
    fault_update_diagnostics(&state, &monitor, 3000u, 1000u);
    assert((state.faults & FAULT_ENCODER_TIMEOUT) != 0u);

    state.faults = 0u;
    state.policy_faults = 0u;
    state.config.position.full_closed_loop = false;
    state.position_origin_ready = false;
    state.position_turn_offset_rad = 0.0;
    state.sample.output.output_position_valid = false;
    state.sample.frame.now_us = 3000u;
    state.sample.frame.motor_sample_us = 3000u;
    state.command.position_rad = 1.0f;
    control_loop_step(&state, 1000u);
    assert(state.previous_output.position_valid);
    assert(fabs(state.position_rad - 1.0) < 1e-6);
    assert(fabsf(state.control_timing.velocity_rad_s) < 1e-4f);

    drive_state_setpoint(&state, &ref);
    assert(ref.enabled && !ref.output_feedback_required);
}

static void test_control_loop_waits_for_velocity_valid_without_numeric_fault(void) {
    DriveState state;
    memset(&state, 0, sizeof(state));
    state.config.ratio = 10.0f;
    state.config.pole_pairs = 7.0f;
    state.config.current.current_limit_a = 10.0f;
    state.config.velocity.kp = 5.0f;
    state.config.velocity.ki = 10.0f;
    state.config.velocity.output_limit = 10.0f;
    state.config.velocity.velocity_limit_rad_s = 10.0f;
    state.config.pd_enabled = true;
    state.config.pd_kp = 2.0f;
    state.config.pd_kd = 0.2f;
    state.config.velocity_observer.bandwidth_hz = 50.0f;
    state.config.velocity_observer.max_sample_age_s = 0.0005f;
    state.config.velocity_observer.max_sample_interval_s = 0.0025f;
    state.config.velocity_observer.direction = 1;
    state.config.velocity_observer.resolution_rad = 0.0001f;
    assert(velocity_observer_init(&state.observer, &state.config.velocity_observer));
    assert(velocity_controller_init(&state.config.velocity, &state.velocity));
    state.config.torque_calibration.count = 2;
    state.config.torque_calibration.current_a[0] = 0.0f;
    state.config.torque_calibration.current_a[1] = 10.0f;
    state.config.torque_calibration.torque_nm[0] = 0.0f;
    state.config.torque_calibration.torque_nm[1] = 10.0f;
    state.config.torque.friction.transition_rad_s = 0.1f;
    state.config.torque.friction.limit_a = 1.0f;
    state.config.torque.friction.slew_a_s = 10.0f;
    state.config.loop_dividers.torque = 1u;
    state.config.loop_dividers.velocity = 1u;
    state.config.loop_dividers.position = 1u;
    state.config.loop_dividers.pd = 1u;
    state.config.fault_enabled_mask = FAULT_NUMERIC;
    state.config.fault_latched_mask = FAULT_NUMERIC;
    state.aligned = true;
    state.encoder_direction = 1;
    state.feedback_direction = 1;
    state.sample.output.offset_ready = true;
    state.sample.output.motor_position_valid = true;
    state.sample.frame.now_us = 1000u;
    state.sample.frame.motor_sample_us = 1000u;
    state.sample.frame.motor_valid = true;
    state.sample.frame.motor_angle_rad = 0.5f;
    state.sample.motor_position_rad = 5.0;
    state.command.valid = true;
    state.command.enable = true;
    state.command.mode = CONTROL_MODE_CSV;
    state.command.velocity_rad_s = 1.0f;

    control_loop_step(&state, 1000u);
    assert(state.previous_output.position_valid);
    assert(!state.velocity_valid);
    assert(state.faults == 0u);
    assert(state.policy_faults == 0u);
    assert(state.held_iq_a == 0.0f);
    assert(!state.motion.initialized);

    state.sample.frame.now_us = 2000u;
    state.sample.frame.motor_sample_us = 2000u;
    control_loop_step(&state, 1000u);
    assert(state.velocity_valid);
    assert(state.faults == 0u);
    assert(state.held_iq_a > 0.0f);

    state.sample.frame.now_us = 3600u;
    state.sample.frame.motor_sample_us = 3000u;
    state.command.mode = CONTROL_MODE_PD;
    state.command.position_rad = 1.0f;
    control_loop_step(&state, 1000u);
    assert(state.previous_output.position_valid);
    assert(!state.velocity_valid);
    assert(state.faults == 0u);
    assert(state.held_iq_a == 0.0f);
}

int main(void) {
    test_flash_io_contract();
    test_boot_jump_and_foe_slave_bin();
    test_sample_pwm_and_io_exchange();
    test_control_step_contract();
    test_position_full_closed_loop_contract();
    test_control_loop_waits_for_velocity_valid_without_numeric_fault();
    return 0;
}
