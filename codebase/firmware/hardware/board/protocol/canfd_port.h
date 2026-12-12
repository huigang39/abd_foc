#ifndef ABD_HARDWARE_BOARD_PROTOCOL_CANFD_PORT_H
#define ABD_HARDWARE_BOARD_PROTOCOL_CANFD_PORT_H

#include <stdbool.h>
#include <stdint.h>

typedef struct {
    uint16_t id;
    uint8_t length;
    bool fd;
    bool brs;
    uint8_t data[64];
} CanFdRawFrame;

bool canfd_port_init(uint32_t nominal_bps, uint32_t data_bps);
bool canfd_port_poll_rx(CanFdRawFrame *out_frame);
bool canfd_port_send(uint16_t std_id, const uint8_t *data, uint8_t length, bool brs);
void canfd_port_service_busoff(uint32_t now_us);
void canfd_port_software_reboot(void);

#endif
