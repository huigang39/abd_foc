#include "uart.h"
#include "gpio.h"
#include "hpm_clock_drv.h"
#include "hpm_iomux.h"
#include "hpm_soc.h"
#include "hpm_uart_drv.h"
#include <string.h>
typedef struct {
  UART_Type *hw;
  UartConfig cfg;
  uint8_t tx[128];
  size_t size, cursor;
  bool active, failed, ready;
} Port;
static Port ports[2];
static Port *port(uint8_t id) {
  return id == 0 ? &ports[0] : id == 4 ? &ports[1] : NULL;
}
bool uart_start(const UartConfig *c, uint32_t clock) {
  if (!c)
    return false;
  Port *p = port(c->instance);
  unsigned base = c->instance == 0 ? 0 : 16;
  if (!p || c->tx_port != 3 || c->rx_port != 3 || c->de_port != 3 ||
      c->tx_pin != base || c->rx_pin != base + 1 || c->de_pin != base + 2 ||
      !c->rs485 || c->baud == 0 || clock != 24000000)
    return false;
  memset(p, 0, sizeof(*p));
  p->cfg = *c;
  p->hw = c->instance == 0 ? HPM_UART0 : HPM_UART4;
  if (!gpio_output_start(3, base + 2, false))
    return false;
  clock_name_t clk = c->instance == 0 ? clock_uart0 : clock_uart4;
  clock_add_to_group(clk, 0);
  clock_set_source_divider(clk, clk_src_osc24m, 1);
  HPM_IOC->PAD[IOC_PAD_PC00 + base].FUNC_CTL =
      c->instance == 0 ? IOC_PC00_FUNC_CTL_UART0_TXD
                       : IOC_PC16_FUNC_CTL_UART4_TXD;
  HPM_IOC->PAD[IOC_PAD_PC01 + base].FUNC_CTL =
      c->instance == 0 ? IOC_PC01_FUNC_CTL_UART0_RXD
                       : IOC_PC17_FUNC_CTL_UART4_RXD;
  uart_config_t cfg;
  uart_default_config(p->hw, &cfg);
  cfg.src_freq_in_hz = clock;
  cfg.baudrate = c->baud;
  cfg.fifo_enable = true;
  p->ready = uart_init(p->hw, &cfg) == status_success;
  return p->ready;
}
void uart_service(uint8_t id) {
  Port *p = port(id);
  if (!p || !p->ready)
    return;
  uint32_t s = p->hw->LSR;
  if (s & (UART_LSR_OE_MASK | UART_LSR_PE_MASK | UART_LSR_FE_MASK |
           UART_LSR_LBREAK_MASK | UART_LSR_ERRF_MASK)) {
    p->failed = true;
    gpio_write(3, p->cfg.de_pin, false);
    p->active = false;
    return;
  }
  if (!p->active)
    return;
  /* Bounded polling; DE stays asserted until the final stop bit is sent. */
  for (unsigned n = 0;
       n < 16 && p->cursor < p->size && (p->hw->LSR & UART_LSR_THRE_MASK); ++n)
    uart_write_byte(p->hw, p->tx[p->cursor++]);
  if (p->cursor == p->size && (p->hw->LSR & UART_LSR_TEMT_MASK)) {
    gpio_write(3, p->cfg.de_pin, false);
    p->active = false;
  }
}
size_t uart_read(uint8_t id, uint8_t *bytes, size_t capacity) {
  Port *p = port(id);
  if (!p || !p->ready || !bytes)
    return 0;
  uart_service(id);
  size_t n = 0;
  while (n < capacity && (p->hw->LSR & UART_LSR_DR_MASK))
    bytes[n++] = uart_read_byte(p->hw);
  return n;
}
bool uart_send(uint8_t id, const uint8_t *bytes, size_t size) {
  Port *p = port(id);
  if (!p || !p->ready || p->failed || p->active || !bytes || !size ||
      size > sizeof(p->tx))
    return false;
  memcpy(p->tx, bytes, size);
  p->size = size;
  p->cursor = 0;
  p->active = true;
  gpio_write(3, p->cfg.de_pin, true);
  uart_service(id);
  return true;
}
bool uart_busy(uint8_t id) {
  Port *p = port(id);
  return p && p->active;
}
bool uart_failed(uint8_t id) {
  Port *p = port(id);
  return !p || !p->ready || p->failed;
}
void uart_recover(uint8_t id) {
  Port *p = port(id);
  if (p && p->ready) {
    uart_reset_rx_fifo(p->hw);
    uart_reset_tx_fifo(p->hw);
    p->failed = false;
    p->active = false;
    gpio_write(3, p->cfg.de_pin, false);
  }
}
