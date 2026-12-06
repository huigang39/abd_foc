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

static bool outputs, have_sequence;
static uint32_t session, sequence;
static bool restart_pending;
static uint32_t restart_requested_us, restart_sequence;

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

UINT8 ethercat_restart_write(UINT16 index, UINT8 subindex, UINT32 size,
                             UINT16 MBXMEM *data, UINT8 complete) {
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
    disable();
    return 0;
}

UINT16 APPL_StartInputHandler(UINT16 *mask) {
    (void)mask;
    return 0;
}

UINT16 APPL_StopInputHandler(void) {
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
    *input = sizeof(EthercatFeedback);
    *output = sizeof(EthercatCommand);
    return 0;
}

void APPL_OutputMapping(UINT16 *data) {
    EthercatCommand candidate;
    memcpy(&candidate, data, sizeof(candidate));
    if (!outputs)
        return;
    if (have_sequence && (int32_t)(candidate.sequence - sequence) <= 0)
        return;
    sequence = candidate.sequence;
    have_sequence = true;

    ethercat_rx_command = candidate;
    variable_monitor_request(platform_monitor_shared(), &candidate.monitor,
                             ethercat_platform_now_us());
    publish(&candidate, 1);
}

void APPL_InputMapping(UINT16 *data) {
    static uint32_t diagnostics[37];
    (void)ethercat_read_feedback(ETHERCAT_MAILBOX, &ethercat_tx_feedback);
    (void)ethercat_read_diagnostics(ETHERCAT_SHARED_DIAGNOSTICS, diagnostics);
    memcpy(ethercat_tx_feedback.diagnostics, diagnostics, sizeof(diagnostics));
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
    memcpy(data, &ethercat_tx_feedback, sizeof(ethercat_tx_feedback));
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
    restart_pending = false;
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
