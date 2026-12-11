OUTPUT_FORMAT ("elf32-littlearm", "elf32-bigarm", "elf32-littlearm")
SEARCH_DIR(.)
GROUP(-lgcc -lc -lnosys )
GROUP(libgcc.a libc.a libm.a libnosys.a)
ENTRY(Reset_Handler)

STACK_SIZE = 0x2000;
RAMVECTORS_ALIGNMENT                = 1024;

EXTERN(Reset_Handler)

_base_SRAM                          = 0x34000000;
_size_SRAM                          = 0x00010000;
_size_DATA_SRAM = 0xF800;

_size_FLASH_NSC                     = 0x00000100;
_size_SRAM_S_SHM                    = 0x00000800;

_base_CODE_FLASH_VMA                = 0x12000000;
_base_CODE_FLASH_LMA = @FLASH_ORIGIN@;
_size_CODE_FLASH = @FLASH_LENGTH@ - _size_FLASH_NSC;

_base_FLASH_NSC_VMA                 = _base_CODE_FLASH_VMA + _size_CODE_FLASH;
_base_FLASH_NSC_LMA                 = _base_CODE_FLASH_LMA + _size_CODE_FLASH;

_base_SRAM_S_SHM                    = _base_SRAM + _size_SRAM - _size_SRAM_S_SHM;

MEMORY
{
    sram              (rwx)   : ORIGIN = _base_SRAM,           LENGTH = _size_DATA_SRAM
    flash             (rx)    : ORIGIN = _base_CODE_FLASH_VMA, LENGTH = _size_CODE_FLASH
    shm_sram          (rwx)   : ORIGIN = _base_SRAM_S_SHM,     LENGTH = _size_SRAM_S_SHM
    nsc               (rwx)   : ORIGIN = _base_FLASH_NSC_VMA,  LENGTH = _size_FLASH_NSC
}

GROUP(libgcc.a libc.a libm.a libnosys.a)

SECTIONS
{

    .text ORIGIN(flash): AT (_base_CODE_FLASH_LMA)
    {

        . = ALIGN(4);
        __Vectors = . ;
        KEEP(*(.vectors))
        . = ALIGN(4);
        __Vectors_End = .;
        __Vectors_Size = __Vectors_End - __Vectors;
        __end__ = .;

        . = ALIGN(4);
        *(.text*)

        KEEP(*(.init))
        KEEP(*(.fini))

        *crtbegin.o(.ctors)
        *crtbegin?.o(.ctors)
        *(EXCLUDE_FILE(*crtend?.o *crtend.o) .ctors)
        *(SORT(.ctors.*))
        *(.ctors)

        *crtbegin.o(.dtors)
        *crtbegin?.o(.dtors)
        *(EXCLUDE_FILE(*crtend?.o *crtend.o) .dtors)
        *(SORT(.dtors.*))
        *(.dtors)

        *(.rodata .rodata.* .constdata .constdata.* .conststring .conststring.*)

        KEEP(*(.eh_frame*))
    } > flash

    .ARM.extab :
    {
        *(.ARM.extab* .gnu.linkonce.armextab.*)
    } > flash

    __exidx_start = .;

    .ARM.exidx :
    {
        *(.ARM.exidx* .gnu.linkonce.armexidx.*)
    } > flash
    __exidx_end = .;

    .copy.table :
    {
        . = ALIGN(4);
        __copy_table_start__ = .;

        LONG (__Vectors)
        LONG (__ram_vectors_start__)
        LONG ((__Vectors_End - __Vectors)/4)

        LONG (__etext)
        LONG (__data_start__)
        LONG ((__data_end__ - __data_start__)/4)

        __copy_table_end__ = .;
    } > flash

    .zero.table :
    {
        . = ALIGN(4);
        __zero_table_start__ = .;
        LONG (__bss_start__)
        LONG ((__bss_end__ - __bss_start__)/4)
        __zero_table_end__ = .;
    } > flash

    __etext =  . ;

    .gnu.sgstubs ORIGIN(nsc): AT(_base_FLASH_NSC_LMA)
    {
        . = ALIGN(32);
        _start_sg = .;
        *(.gnu.sgstubs*)
        . = ALIGN(32);
        _end_sg = .;
    } > nsc

    .ramVectors (NOLOAD) : ALIGN(RAMVECTORS_ALIGNMENT)
    {
        __ram_vectors_start__ = .;
        KEEP(*(.ram_vectors))
        __ram_vectors_end__   = .;
    } > sram

    .data __ram_vectors_end__ : AT(_base_CODE_FLASH_LMA + __etext - ORIGIN(flash))
    {
        . = ALIGN(4);
        __data_start__ = .;

        *(vtable)
        *(.data*)

        . = ALIGN(4);

        PROVIDE_HIDDEN (__preinit_array_start = .);
        KEEP(*(.preinit_array))
        PROVIDE_HIDDEN (__preinit_array_end = .);

        . = ALIGN(4);

        PROVIDE_HIDDEN (__init_array_start = .);
        KEEP(*(SORT(.init_array.*)))
        KEEP(*(.init_array))
        PROVIDE_HIDDEN (__init_array_end = .);

        . = ALIGN(4);

        PROVIDE_HIDDEN (__fini_array_start = .);
        KEEP(*(SORT(.fini_array.*)))
        KEEP(*(.fini_array))
        PROVIDE_HIDDEN (__fini_array_end = .);

        KEEP(*(.jcr*))
        . = ALIGN(4);

        KEEP(*(.cy_ramfunc*))
        . = ALIGN(4);

        __data_end__ = .;

    } > sram

    ASSERT((__etext + (__data_end__ - __data_start__)) <= (ORIGIN(flash) + _size_CODE_FLASH), "Flash overflowed, increase _size_CODE_FLASH")

    .noinit (NOLOAD) : ALIGN(8)
    {
      KEEP(*(.noinit))
    } > sram

    .bss (NOLOAD):
    {
        . = ALIGN(4);
        __bss_start__ = .;
        *(.bss*)
        *(COMMON)
        . = ALIGN(4);
        __bss_end__ = .;
    } > sram

    .heap (NOLOAD):
    {
        . = ALIGN(8);
        __HeapBase = .;
        __end__ = .;
        end = __end__;
        KEEP(*(.heap*))
        . = ALIGN(8);
        . = ORIGIN(sram) + LENGTH(sram) - STACK_SIZE;
        __HeapLimit = .;
    } > sram

    .stack_dummy (NOLOAD):
    {
        KEEP(*(.stack*))
    } > sram

    .host_mailbox @HOST_MAILBOX@ (NOLOAD) : { KEEP(*(.host_mailbox)) } > shm_sram
    .parameter_mailbox @PARAMETER_MAILBOX@ (NOLOAD) : { KEEP(*(.parameter_mailbox)) } > shm_sram
    .identity @IDENTITY@ (NOLOAD) : { KEEP(*(.identity)) } > shm_sram
    .cy_sharedmem (NOLOAD):
    {
        . = ALIGN(4);
        __public_ram_start__ = .;
        KEEP(*(.cy_sharedmem))
        . = ALIGN(4);
        __public_ram_end__ = .;
    } > shm_sram

    . = ALIGN(32);
    __StackTop = ORIGIN(sram) + LENGTH(sram);
    __StackLimit = __StackTop - STACK_SIZE;
    PROVIDE(__stack = __StackTop);

    ASSERT(__StackLimit >= __HeapLimit, "region RAM overflowed with stack")

}

