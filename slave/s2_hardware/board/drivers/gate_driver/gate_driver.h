#ifndef GATE_DRIVER_H
#define GATE_DRIVER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef enum {
    GATE_DRIVER_DISCRETE = 0,
    GATE_DRIVER_DRV8353 = 1
} GateDriverModel;

typedef struct {
    uint8_t port, pin;
    bool enable_high;
    uint8_t model;
    uint8_t spi_instance;
    uint8_t spi_sck_port, spi_sck_pin;
    uint8_t spi_miso_port, spi_miso_pin;
    uint8_t spi_mosi_port, spi_mosi_pin;
    uint8_t spi_nss_port, spi_nss_pin;
    float amp_gain;
    uint16_t source_high_ma, sink_high_ma;
    uint16_t source_low_ma, sink_low_ma;
    uint16_t deadtime_ns, vds_mv;
    uint8_t deglitch_us;
} GateDriverConfig;

typedef struct {
    bool (*start)(const GateDriverConfig *config);
    bool (*set_enabled)(bool enabled);
    bool (*ready)(void);
    bool (*fault)(void);
    void (*service)(uint32_t now_us);
} GateDriverOps;

extern const GateDriverConfig gate_driver_config;
extern const GateDriverOps gpio_gate_driver_ops;
extern const GateDriverOps drv8353_gate_driver_ops;
extern const GateDriverOps *const gate_driver_drivers[];
extern const size_t gate_driver_driver_count;

bool gate_driver_start(const GateDriverConfig *config);

bool gate_driver_set_enabled(bool enabled);
bool gate_driver_ready(void);
bool gate_driver_fault(void);
void gate_driver_service(uint32_t now_us);

#endif
