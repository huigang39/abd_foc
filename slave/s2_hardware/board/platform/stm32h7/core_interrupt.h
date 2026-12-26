#ifndef CORE_INTERRUPT_H
#define CORE_INTERRUPT_H

#include <stdbool.h>
#include <stdint.h>

bool core_interrupt_start(unsigned channel, void (*handler)(void *), void *context);
void core_interrupt_stop(void);
bool core_interrupt_notify(unsigned channel);

#endif
