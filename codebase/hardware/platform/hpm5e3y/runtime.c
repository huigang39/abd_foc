#include "hpm_clock_drv.h"
#include "hpm_ewdg_drv.h"
#include "hpm_l1c_drv.h"
#include "hpm_soc.h"
#include "parameter_flash.h"
#include "peripherals.h"
#include "platform.h"
#include "protection.h"
/* Match the ROM boot-header declaration, including during LTO. */
extern uint32_t _start[];
uint32_t platform_entry(void) { return (uint32_t)(uintptr_t)_start; }
uint32_t platform_clock_hz(void) { return clock_get_frequency(clock_cpu0); }
bool platform_watchdog_start(void) {
  clock_add_to_group(clock_watchdog0, 0);
  ewdg_config_t c;
  ewdg_get_default_config(HPM_EWDG0, &c);
  clock_set_wdg_source(clock_watchdog0, clk_wdg_src_osc32k);
  c.cnt_src_freq = clock_get_frequency(clock_watchdog0);
  c.enable_watchdog = true;
  c.ctrl_config.keep_running_in_debug_mode = true;
  c.ctrl_config.use_lowlevel_timeout = false;
  c.ctrl_config.timeout_interrupt_us = 200000;
  c.ctrl_config.timeout_reset_us = 250000;
  c.int_rst_config.enable_timeout_reset = true;
  return ewdg_init(HPM_EWDG0, &c) == status_success;
}
void platform_watchdog_feed(void) { (void)ewdg_refresh(HPM_EWDG0); }
void protection_stop(void) {
  (void)platform_irq_save();
  board_gate_off();
  for (;;)
    __asm volatile("wfi");
}
long exception_handler(long cause, long epc) {
  (void)cause;
  (void)epc;
  protection_stop();
  return 0;
}
/* No silent save success: ParameterStore exposes storage-unavailable to the
 * host. */
ParameterStorage parameter_flash_storage(void (*resume)(void)) {
  (void)resume;
  return (ParameterStorage){0};
}
bool parameter_flash_nmi(void) { return false; }
bool parameter_flash_fault(uint32_t *frame) {
  (void)frame;
  return false;
}
/* HPM internal SIP flash uses XPI0 pin group 2. ROM probes SFDP geometry. */
__attribute__((section(".nor_cfg_option"), used))
const uint32_t hpm_flash_option[4] = {0xfcf90002, 0x00000001, 0x1000, 0};
/* Bare metal C runtime: bounded heap, no file or process services. */
#include <errno.h>
#include <stddef.h>
#include <sys/stat.h>
void *_sbrk(ptrdiff_t increment) {
  extern char __heap_start__[], __heap_end__[];
  static char *cursor;
  if (!cursor)
    cursor = __heap_start__;
  if (increment < 0 || (size_t)increment > (size_t)(__heap_end__ - cursor)) {
    errno = ENOMEM;
    return (void *)-1;
  }
  char *previous = cursor;
  cursor += increment;
  return previous;
}
int _close(int fd) {
  (void)fd;
  errno = EBADF;
  return -1;
}
int _fstat(int fd, struct stat *s) {
  (void)fd;
  (void)s;
  errno = ENOSYS;
  return -1;
}
int _isatty(int fd) {
  (void)fd;
  return 0;
}
int _lseek(int fd, int offset, int whence) {
  (void)fd;
  (void)offset;
  (void)whence;
  errno = ENOSYS;
  return -1;
}
int _read(int fd, void *data, size_t size) {
  (void)fd;
  (void)data;
  (void)size;
  errno = ENOSYS;
  return -1;
}
int _write(int fd, const void *data, size_t size) {
  (void)fd;
  (void)data;
  (void)size;
  errno = ENOSYS;
  return -1;
}
int _getpid(void) { return 1; }
int _kill(int pid, int sig) {
  (void)pid;
  (void)sig;
  errno = ESRCH;
  return -1;
}
void _exit(int status) {
  (void)status;
  protection_stop();
  for (;;) {
  }
}
