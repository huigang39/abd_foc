#include "ethercat_application.h"
#include "ethercat_bridge.h"
#include "ethercat_ssc_port.h"
#include "applInterface.h"
#include "ethercat_poll.h"
#include "ethercat_platform.h"
#include "ethercat_task.h"
#include "async_context.h"
#include "qspi.h"
#include "platform_monitor.h"
#include "sdoserv.h"
#include <string.h>
#include <math.h>

static bool outputs, inputs_active, have_sequence;
static uint32_t session, sequence;
static bool restart_pending;
static uint32_t restart_requested_us, restart_sequence;
static EthercatPdoPlan pdo_plan;

static bool restart_stopped(const EthercatFeedback *feedback) {
    const uint16_t state = feedback->feedback.statusword & 0x6fu;
    return !(feedback->feedback.valid & 16u) &&
           (state == 0x40u || state == 0x21u || state == 0x23u || state == 8u);
}

static void publish(const EthercatCommand *command, uint32_t request) {
    ethercat_publish_command(ETHERCAT_MAILBOX, session, command, request);
}

static void disable(void) {
    outputs = false;
    ETHERCAT_SHARED_STATUS->operational = 0;
    publish(NULL, 0);
}

UINT8 ethercat_pdo_assign_write(
    UINT16 index, UINT8 subindex, UINT32 size, UINT16 MBXMEM *data, UINT8 complete) {
    const bool locked = outputs || inputs_active;
    EthercatPdoStatus status = ETHERCAT_PDO_UNSUPPORTED;
    if (index == 0x1c12u)
        status = ethercat_pdo_assign_write_rx(
            &ethercat_rx_pdo_assign, subindex, size, data, complete != 0u, locked);
    else if (index == 0x1c13u)
        status = ethercat_pdo_assign_write_tx(
            &ethercat_tx_pdo_assign, subindex, size, data, complete != 0u, locked);
    switch (status) {
    case ETHERCAT_PDO_OK:
        return 0;
    case ETHERCAT_PDO_BAD_LENGTH:
        return ABORTIDX_PARAM_LENGTH_ERROR;
    case ETHERCAT_PDO_BAD_VALUE:
        return ABORTIDX_VALUE_EXCEEDED;
    case ETHERCAT_PDO_LOCKED:
        return ABORTIDX_DATA_CANNOT_BE_ACCESSED_BECAUSE_OF_LOCAL_CONTROL;
    default:
        return ABORTIDX_UNSUPPORTED_ACCESS;
    }
}

UINT8 ethercat_restart_write(
    UINT16 index, UINT8 subindex, UINT32 size, UINT16 MBXMEM *data, UINT8 complete) {
    if (index != 0x2002u || subindex || complete)
        return ABORTIDX_UNSUPPORTED_ACCESS;
    if (size != sizeof(uint32_t))
        return ABORTIDX_PARAM_LENGTH_ERROR;
    uint32_t value;
    memcpy(&value, data, sizeof(value));
    if (value != 0x52535431u)
        return ABORTIDX_VALUE_EXCEEDED;
    EthercatFeedback feedback;
    if (!ethercat_read_feedback(ETHERCAT_MAILBOX, &feedback) || !restart_stopped(&feedback))
        return ABORTIDX_DATA_CANNOT_BE_ACCESSED_BECAUSE_OF_LOCAL_CONTROL;
    if (!restart_pending) {
        restart_sequence = feedback.feedback.sequence;
        restart_requested_us = ethercat_platform_now_us();
        restart_pending = true;
    }
    disable();
    return 0;
}

static void restart_poll(uint32_t now_us) {
    if (!restart_pending || (uint32_t)(now_us - restart_requested_us) < 100000u)
        return;
    EthercatFeedback feedback;
    if (ethercat_read_feedback(ETHERCAT_MAILBOX, &feedback) &&
        feedback.feedback.sequence != restart_sequence && restart_stopped(&feedback))
        ethercat_platform_restart();
    if ((uint32_t)(now_us - restart_requested_us) >= 1000000u)
        restart_pending = false;
}

_Noreturn void ethercat_application_fault(void) {
    disable();
    ETHERCAT_SHARED_STATUS->transport_fault = 1;
    ethercat_platform_halt();
}

void APPL_AckErrorInd(UINT16 transition) {
    (void)transition;
}

UINT16 APPL_StartMailboxHandler(void) {
    return 0;
}

UINT16 APPL_StopMailboxHandler(void) {
    inputs_active = false;
    disable();
    return 0;
}

UINT16 APPL_StartInputHandler(UINT16 *mask) {
    (void)mask;
    inputs_active = true;
    return 0;
}

UINT16 APPL_StopInputHandler(void) {
    inputs_active = false;
    disable();
    return 0;
}

UINT16 APPL_StartOutputHandler(void) {
    if (restart_pending)
        return ALSTATUSCODE_UNSPECIFIEDERROR;
    if (++session == 0) {
        session = 1;
    }
    have_sequence = false;
    outputs = true;
    ETHERCAT_SHARED_STATUS->operational = 1;
    return 0;
}

UINT16 APPL_StopOutputHandler(void) {
    disable();
    return 0;
}

UINT16 APPL_GenerateMapping(UINT16 *input, UINT16 *output) {
    EthercatPdoPlan next;
    const EthercatPdoCompileStatus status =
        ethercat_pdo_compile(&ethercat_rx_pdo_assign, &ethercat_tx_pdo_assign, &next);
    if (status == ETHERCAT_PDO_COMPILE_BAD_RX)
        return ALSTATUSCODE_INVALIDOUTPUTMAPPING;
    if (status == ETHERCAT_PDO_COMPILE_BAD_TX)
        return ALSTATUSCODE_INVALIDINPUTMAPPING;
    pdo_plan = next;
    *input = pdo_plan.tx_bytes;
    *output = pdo_plan.rx_bytes;
    return 0;
}

void APPL_OutputMapping(UINT16 *data) {
    EthercatCommand candidate;
    ethercat_pdo_unpack_rx(&pdo_plan, data, &candidate);
    if (!outputs)
        return;
    if (have_sequence && (int32_t)(candidate.sequence - sequence) <= 0)
        return;
    sequence = candidate.sequence;
    have_sequence = true;

    ethercat_rx_command = candidate;
    if (pdo_plan.rx_mask & ETHERCAT_RX_GROUP_MONITOR)
        variable_monitor_request(
            platform_monitor_shared(), &candidate.monitor, ethercat_platform_now_us());
    publish(&candidate, 1);
}

void APPL_InputMapping(UINT16 *data) {
    static uint32_t diagnostics[47];
    (void)ethercat_read_feedback(ETHERCAT_MAILBOX, &ethercat_tx_feedback);
    if (pdo_plan.tx_mask & ETHERCAT_TX_GROUP_DIAGNOSTICS) {
        (void)ethercat_read_diagnostics(ETHERCAT_SHARED_DIAGNOSTICS, diagnostics);
        memcpy(ethercat_tx_feedback.diagnostics, diagnostics, sizeof(diagnostics));
    }
    if (pdo_plan.tx_mask & ETHERCAT_TX_GROUP_MONITOR) {
        const volatile VariableMonitorShared *monitor = platform_monitor_shared();
        const uint32_t core = ethercat_rx_command.monitor.core;
        VariableMonitorSample sample = {0};
        if (core < 2u)
            (void)variable_monitor_read_sample(&monitor->cores[core], &sample);
        if (sample.revision != ethercat_rx_command.monitor.revision ||
            (uint32_t)(ethercat_platform_now_us() - sample.timestamp_us) > 250000u) {
            sample.valid = 0;
            sample.status = 5u;
        }
        ethercat_tx_feedback.monitor = sample;
    }
    ethercat_pdo_pack_tx(&pdo_plan, &ethercat_tx_feedback, data);
}

void APPL_Application(void) {
}

static AsyncContext context;
_Alignas(8) static uint32_t task_stack[2048];
static bool initialized;

static void run(void) {
    ethercat_eeprom_init();
    if (!ethercat_port_init() || MainInit() != 0)
        async_context_fail();
    pAPPL_EEPROM_Write = ethercat_eeprom_write;
    pAPPL_EEPROM_Read = ethercat_eeprom_read;
    uint32_t last_tick = ethercat_platform_now_ms();
    for (;;) {
        const uint32_t now = ethercat_platform_now_ms();
        unsigned ticks = 0;
        while (last_tick != now && ticks++ < 4u) {
            last_tick++;
            ECAT_CheckTimer();
        }
        ethercat_poll();
        if (ETHERCAT_SHARED_STATUS->transport_fault)
            async_context_fail();
        async_context_yield();
    }
}

void ethercat_task_init(void) {
    initialized = false;
    outputs = false;
    inputs_active = false;
    restart_pending = false;
    memset(ethercat_mcu_uid, 0, sizeof(ethercat_mcu_uid));
    uint32_t uid_len = ethercat_platform_uid(ethercat_mcu_uid + 4u);
    if (uid_len > 16u)
        uid_len = 16u;
    ethercat_mcu_uid[0] = (uint8_t)uid_len;
    ethercat_pdo_plan_init_default(&pdo_plan);
    volatile VariableMonitorShared *monitor = platform_monitor_shared();
    monitor->magic = 0;
    monitor->publication = 1;
    VariableMonitorRequest request = {0};
    variable_monitor_request(monitor, &request, 0);
    VariableMonitorSample sample = {0};
    for (unsigned core = 0; core < 2; ++core) {
        monitor->cores[core].publication = 1;
        variable_monitor_publish(&monitor->cores[core], &sample);
    }
    atomic_thread_fence(memory_order_release);
    monitor->magic = VARIABLE_MONITOR_MAGIC;
    if (!async_context_start(&context, task_stack, sizeof task_stack / sizeof *task_stack, run))
        ethercat_application_fault();
}

void ethercat_task_poll(void) {
    if (!ETHERCAT_SHARED_STATUS->ready || ETHERCAT_MAILBOX->magic != 0x4a4c4e4bu)
        return;
    if (!initialized) {
        if (!ethercat_platform_init())
            return;
        initialized = true;
    }
    const uint32_t now = ethercat_platform_now_us();
    qspi_service(now);
    if (qspi_transfer()->status != IO_PENDING)
        ethercat_platform_flash_wait();
    async_context_resume(&context, now);
    restart_poll(now);
    if (context.failed) {
        qspi_cancel();
        if (!ETHERCAT_SHARED_STATUS->transport_fault || outputs)
            disable();
        ETHERCAT_SHARED_STATUS->transport_fault = 1;
    }
}

#include "composition/ethercat_application_entrypoint.inc"
