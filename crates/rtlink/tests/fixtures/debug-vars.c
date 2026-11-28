/* Rebuild: arm-none-eabi-gcc -mcpu=cortex-m7 -mthumb -g -O0 -ffreestanding -nostdlib
 * -Wl,--entry=Reset_Handler -Wl,-Ttext=0x08000000 -Wl,-Tdata=0x24000000
 * debug-vars.c -o debug-vars.elf.bin */
#include <stdint.h>
#include <stdbool.h>
struct Motor { volatile float speed; int16_t current; uint8_t flags; double position; };
volatile struct Motor motor = {12.5f, -7, 3, 1.25};
volatile float phase[2][3] = {{1,2,3},{4,5,6}};
volatile int32_t counter = -123;
volatile bool enabled = false;
volatile uint64_t ticks = 123456;
struct Flags { unsigned one:1; unsigned other:7; } flags;
const char name[] = "test";
static volatile float hidden = 8.0f;
void Reset_Handler(void) { while (1) { counter++; hidden = 1; } }
