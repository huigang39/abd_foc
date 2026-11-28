#include "peripherals.h"
#include "drive.h"
#include "host.h"
#include "encoder.h"
#include "torque.h"
#include "build_identity.h"
#include "stm32h7xx_hal.h"
#include <string.h>

extern const BoardConfig board_config;
extern const EncoderConfig encoder_config;
extern const UartConfig encoder_uart;
extern void Reset_Handler(void);

typedef struct {
    uint32_t magic, version, size, image;
    uint8_t build[32];
    uint32_t boot, boot_inverse, reset_handler, clock_hz;
} Identity;
_Static_assert(sizeof(Identity) == 64, "identity protocol size");
__attribute__((section(".identity"), used, aligned(4))) static volatile Identity identity;
__attribute__((section(".host_mailbox"), used, aligned(4))) volatile HostMailbox host_mailbox;
#if ABD_ENABLE_ETHERCAT
#include "ecat_shared.h"
static HostState ethercat_host;
#endif
static DriveState drive;
static HostState host;
static DriveOutput previous;
static volatile uint32_t completed_frames;
static IWDG_HandleTypeDef watchdog;

static void stopped(void) {
    __disable_irq(); board_gate_off();
    for (;;) __WFI();
}
void NMI_Handler(void) { stopped(); }
void HardFault_Handler(void) { stopped(); }
void MemManage_Handler(void) { stopped(); }
void BusFault_Handler(void) { stopped(); }
void UsageFault_Handler(void) { stopped(); }

void board_control_frame(const BoardFrame *raw) {
    const EncoderSnapshot encoder = encoder_sample(raw->now_us);
    DriveFrame frame = { .phase_adc = {raw->phase_adc[0], raw->phase_adc[1], raw->phase_adc[2]},
        .bus_v = raw->bus_v, .now_us = raw->now_us, .hardware_fault = raw->hardware_fault,
        .motor_angle_rad = encoder.motor_angle_rad, .output_angle_rad = encoder.output_angle_rad,
        .motor_valid = encoder.motor_valid, .output_valid = encoder.output_valid };
    frame.inverter_temperature_c=raw->inverter_temperature_c;frame.motor_temperature_c=raw->motor_temperature_c;
    frame.inverter_temperature_valid=raw->inverter_temperature_valid;frame.motor_temperature_valid=raw->motor_temperature_valid;
    const TorqueSnapshot torque = torque_sample(raw->now_us);
    frame.load_torque_nm = torque.torque_nm; frame.load_torque_valid = torque.valid;
#if ABD_ENABLE_ETHERCAT
    DriveCommand command = host_dual_command(&host, &host_mailbox,
        &ethercat_host, ECAT_MAILBOX, frame.now_us, &project_config, &previous);
#else
    DriveCommand command = host_command(&host, &host_mailbox, frame.now_us, &project_config, &previous);
#endif
    host_parameters(&host,&drive,&project_config);
#if ABD_ENABLE_ETHERCAT
    host_parameters(&ethercat_host,&drive,&project_config);
#endif
    drive_step(&drive, &frame, &command, &previous);
    board_apply(previous.duty, previous.gate_enabled);
    host_feedback(&host, &host_mailbox, &frame, &project_config, &previous);
#if ABD_ENABLE_ETHERCAT
    host_feedback(&ethercat_host, ECAT_MAILBOX, &frame, &project_config, &previous);
#endif
    completed_frames++;
}
static void publish_identity(void) {
    const uint8_t build[32] = BUILD_ID_BYTES;
    const uint32_t boot = identity.magic == 0x42415641u &&
        (identity.boot ^ identity.boot_inverse) == UINT32_MAX ? identity.boot + 1u : 1u;
    identity.magic = 0;
    identity.version = 1; identity.size = sizeof(Identity); identity.image = 0x08000000u;
    for (unsigned i = 0; i < 32; ++i) identity.build[i] = build[i];
    identity.boot = boot; identity.boot_inverse = ~boot;
    identity.reset_handler = (uint32_t)(uintptr_t)Reset_Handler; identity.clock_hz = SystemCoreClock;
    __DMB(); identity.magic = 0x42415641u; __DMB();
}
int main(void) {
    if (!board_init(&board_config)) stopped();
#if ABD_ENABLE_ETHERCAT
    ABD_SHARED->ready=0;ABD_SHARED->operational=0;ABD_SHARED->transport_fault=0;
#endif
    host_init(&host, &host_mailbox);
#if ABD_ENABLE_ETHERCAT
    host_init(&ethercat_host, ECAT_MAILBOX);
    __DMB();ABD_SHARED->ready=1;__DMB();
#endif
    if (!drive_init(&drive, &project_config)) stopped();
    if (project_config.angle_source == ANGLE_ENCODER
        && (!encoder_start(&encoder_config, &encoder_uart, board_uart_clock_hz(),
                board_now_us()))) stopped();
    if (!torque_start(&torque_uart_config, board_uart_clock_hz(), board_now_us())) stopped();
    watchdog.Instance = IWDG1;
    watchdog.Init.Prescaler = IWDG_PRESCALER_32;
    watchdog.Init.Reload = 249; watchdog.Init.Window = IWDG_WINDOW_DISABLE;
    if (HAL_IWDG_Init(&watchdog) != HAL_OK) stopped();
    publish_identity();
    if (!board_start()) stopped();
    uint32_t fed_frame = 0;
    for (;;) {
        encoder_service(board_now_us());
        torque_service(board_now_us());
        board_poll();
        const uint32_t frame = completed_frames;
        if (frame != fed_frame) { fed_frame = frame; (void)HAL_IWDG_Refresh(&watchdog); }
    }
}
