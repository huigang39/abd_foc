ENTRY(Reset_Handler)
MEMORY {
  FLASH (rx) : ORIGIN = 0x08000000, LENGTH = 0x100000
  DTCM (xrw) : ORIGIN = 0x20000000, LENGTH = 0x1ffc0
  IDENTITY (rw) : ORIGIN = 0x2001ffc0, LENGTH = 64
  MAILBOX (rw) : ORIGIN = 0x38000100, LENGTH = 224
}
_estack = ORIGIN(DTCM) + LENGTH(DTCM);
SECTIONS {
  .isr_vector : { . = ALIGN(4); KEEP(*(.isr_vector)) . = ALIGN(4); } > FLASH
  .text : { . = ALIGN(4); *(.text .text.*) *(.rodata .rodata.*) KEEP(*(.init)) KEEP(*(.fini)) . = ALIGN(4); } > FLASH
  .ARM.extab : { *(.ARM.extab* .gnu.linkonce.armextab.*) } > FLASH
  .ARM.exidx : { __exidx_start = .; *(.ARM.exidx*) __exidx_end = .; } > FLASH
  .preinit_array : { PROVIDE_HIDDEN(__preinit_array_start = .); KEEP(*(.preinit_array*)) PROVIDE_HIDDEN(__preinit_array_end = .); } > FLASH
  .init_array : { PROVIDE_HIDDEN(__init_array_start = .); KEEP(*(SORT(.init_array.*))) KEEP(*(.init_array*)) PROVIDE_HIDDEN(__init_array_end = .); } > FLASH
  .fini_array : { PROVIDE_HIDDEN(__fini_array_start = .); KEEP(*(SORT(.fini_array.*))) KEEP(*(.fini_array*)) PROVIDE_HIDDEN(__fini_array_end = .); } > FLASH
  _sidata = LOADADDR(.data);
  .data : { . = ALIGN(4); _sdata = .; *(.data .data.*) . = ALIGN(4); _edata = .; } > DTCM AT> FLASH
  .bss (NOLOAD) : { . = ALIGN(8); _sbss = .; *(.bss .bss.*) *(COMMON) . = ALIGN(8); _ebss = .; } > DTCM
  .identity (NOLOAD) : { KEEP(*(.identity)) } > IDENTITY
  .host_mailbox (NOLOAD) : { KEEP(*(.host_mailbox)) } > MAILBOX
  .heap (NOLOAD) : { . = ALIGN(8); PROVIDE(end = .); PROVIDE(_end = .); . += 0x800; } > DTCM
  ASSERT(. <= _estack - 0x2000, "DTCM leaves insufficient stack")
  ASSERT(SIZEOF(.identity) == 64, "identity ABI changed")
  ASSERT(SIZEOF(.host_mailbox) == 224, "mailbox ABI changed")
  /DISCARD/ : { *(.note.GNU-stack) }
}
