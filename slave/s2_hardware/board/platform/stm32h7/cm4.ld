ENTRY(Reset_Handler)
MEMORY {
  FLASH (rx) : ORIGIN = 0x08100000, LENGTH = 128K
  RAM (xrw) : ORIGIN = 0x30000000, LENGTH = 128K
}
PHDRS {
  flash PT_LOAD;
  data PT_LOAD;
  ramcode PT_LOAD;
  zero PT_LOAD;
}
_estack = ORIGIN(RAM) + LENGTH(RAM);
SECTIONS {
  .isr_vector : { KEEP(*(.isr_vector)) } > FLASH :flash
  .text : { *(.text .text.*) *(.rodata .rodata.*) KEEP(*(.init)) KEEP(*(.fini)) . = ALIGN(4); } > FLASH
  .ARM.extab : { *(.ARM.extab*) } > FLASH
  .ARM.exidx : { __exidx_start = .; *(.ARM.exidx*) __exidx_end = .; } > FLASH
  .preinit_array (READONLY) : { PROVIDE_HIDDEN(__preinit_array_start = .); KEEP(*(.preinit_array*)) PROVIDE_HIDDEN(__preinit_array_end = .); } > FLASH
  .init_array (READONLY) : { PROVIDE_HIDDEN(__init_array_start = .); KEEP(*(SORT(.init_array.*))) KEEP(*(.init_array*)) PROVIDE_HIDDEN(__init_array_end = .); } > FLASH
  .fini_array (READONLY) : { PROVIDE_HIDDEN(__fini_array_start = .); KEEP(*(SORT(.fini_array.*))) KEEP(*(.fini_array*)) PROVIDE_HIDDEN(__fini_array_end = .); } > FLASH
  _sidata = LOADADDR(.data);
  .data : { . = ALIGN(4); _sdata = .; *(.data .data.*) . = ALIGN(4); } > RAM AT> FLASH :data
  .ramfunc : ALIGN_WITH_INPUT { *(.ramfunc .ramfunc.*) . = ALIGN(4); _edata = .; } > RAM AT> FLASH :ramcode
  ASSERT(SIZEOF(.ramfunc) == 0 || LOADADDR(.ramfunc) - _sidata == ADDR(.ramfunc) - _sdata, "CM4 startup copy must be contiguous")
  .bss (NOLOAD) : AT(ADDR(.bss)) { . = ALIGN(8); _sbss = .; *(.bss .bss.*) *(COMMON) . = ALIGN(8); _ebss = .; } > RAM :zero
  .heap (NOLOAD) : AT(ADDR(.heap)) { . = ALIGN(8); PROVIDE(end = .); PROVIDE(_end = .); . += 0x200; } > RAM :zero
  ASSERT(. <= _estack - 0x2000, "CM4 RAM overflow")
  /DISCARD/ : { *(.note.GNU-stack) }
}
