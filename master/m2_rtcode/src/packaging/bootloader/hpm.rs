use crate::bootloader::BootConfiguration;
use serde_json::{Value, json};
use std::path::Path;

const FLASH_BASE: u32 = 0x80000000;
const FLASH_BYTES: u32 = 0x00100000;
const MIN_LOADER_BYTES: u32 = 24 * 1024;
const SECTOR_BYTES: u32 = 4096;
const TRIAL_ADDRESS: u32 = 0x0021FE00;
const HANDOFF_ADDRESS: u32 = 0xF0207F00;

fn linker(address: u32, bytes: u32) -> String {
    format!(
        "ENTRY(_start)

STACK_SIZE = 8192;
HEAP_SIZE = 0;

MEMORY
{{
    FLASH (rx) : ORIGIN = 0x{address:08x}, LENGTH = {bytes}
    ILM (wx) : ORIGIN = 0x00000000, LENGTH = 128K
    DLM (w) : ORIGIN = 0x00200000, LENGTH = 128K - 512
    DLM_TRIAL (rw) : ORIGIN = 0x{TRIAL_ADDRESS:08x}, LENGTH = 256
    AHB_HANDOFF (rw) : ORIGIN = 0x{HANDOFF_ADDRESS:08x}, LENGTH = 32
}}

__nor_cfg_option_load_addr__ = ORIGIN(FLASH) + 0x400;
__boot_header_load_addr__ = ORIGIN(FLASH) + 0x1000;
__app_load_addr__ = ORIGIN(FLASH) + 0x3000;
__boot_header_length__ = __boot_header_end__ - __boot_header_start__;
__app_offset__ = __app_load_addr__ - __boot_header_load_addr__;

SECTIONS
{{
    .nor_cfg_option __nor_cfg_option_load_addr__ : {{
        KEEP(*(.nor_cfg_option))
    }} > FLASH

    .boot_header __boot_header_load_addr__ : {{
        __boot_header_start__ = .;
        KEEP(*(.boot_header))
        KEEP(*(.fw_info_table))
        KEEP(*(.dc_info))
        __boot_header_end__ = .;
    }} > FLASH

    .start __app_load_addr__ : {{
        . = ALIGN(8);
        KEEP(*(.start))
        . = ALIGN(8);
    }} > FLASH

    __vector_load_addr__ = ADDR(.start) + SIZEOF(.start);
    .vectors ORIGIN(ILM) : AT(__vector_load_addr__) ALIGN(8) {{
        __vector_ram_start__ = .;
        KEEP(*(.vector_table))
        KEEP(*(.isr_vector))
        KEEP(*(.isr_vector.*))
        KEEP(*(.vector_s_table))
        KEEP(*(.isr_s_vector))
        KEEP(*(.isr_s_vector.*))
        . = ALIGN(8);
        __vector_ram_end__ = .;
    }} > ILM

    .text (__vector_load_addr__ + SIZEOF(.vectors)) : {{
        . = ALIGN(8);
        *(EXCLUDE_FILE (*hpm_l1c_drv*.o*) .text .text.*)
        *(EXCLUDE_FILE (*hpm_l1c_drv*.o*) .rodata .rodata.* .srodata .srodata.*)
        KEEP(*(.init))
        KEEP(*(.fini))
        . = ALIGN(8);
    }} > FLASH

    .eh_frame : {{
        __eh_frame_start = .;
        KEEP(*(.eh_frame))
        __eh_frame_end = .;
    }} > FLASH

    .eh_frame_hdr : {{
        KEEP(*(.eh_frame_hdr))
    }} > FLASH
    __eh_frame_hdr_start = SIZEOF(.eh_frame_hdr) > 0 ? ADDR(.eh_frame_hdr) : 0;
    __eh_frame_hdr_end = SIZEOF(.eh_frame_hdr) > 0 ? . : 0;

    .rel : {{
        KEEP(*(.rel*))
    }} > FLASH

    . = ALIGN(8);
    PROVIDE(__etext = .);
    PROVIDE(_etext = .);
    PROVIDE(etext = .);

    __data_load_addr__ = etext;
    .data : AT(__data_load_addr__) ALIGN(8) {{
        __data_start__ = .;
        __global_pointer$ = . + 0x800;
        *(.data .data.* .sdata .sdata.*)
        . = ALIGN(8);
        PROVIDE(__preinit_array_start = .);
        KEEP(*(.preinit_array))
        PROVIDE(__preinit_array_end = .);
        . = ALIGN(8);
        PROVIDE(__init_array_start = .);
        KEEP(*(SORT_BY_INIT_PRIORITY(.init_array.*)))
        KEEP(*(.init_array))
        PROVIDE(__init_array_end = .);
        . = ALIGN(8);
        PROVIDE(__fini_array_start = .);
        KEEP(*(SORT_BY_INIT_PRIORITY(.fini_array.*)))
        KEEP(*(.fini_array))
        PROVIDE(__fini_array_end = .);
        . = ALIGN(8);
        __data_end__ = .;
        PROVIDE(__edata = .);
        PROVIDE(_edata = .);
        PROVIDE(edata = .);
    }} > DLM

    __fast_load_addr__ = etext + SIZEOF(.data);
    .fast : AT(__fast_load_addr__) ALIGN(8) {{
        PROVIDE(__ramfunc_start__ = .);
        *(.fast .fast.*)
        *hpm_l1c_drv*.o* (.text .text.* .rodata .rodata.* .srodata .srodata.*)
        . = ALIGN(8);
        PROVIDE(__ramfunc_end__ = .);
    }} > ILM

    __tdata_load_addr__ = etext + SIZEOF(.data) + SIZEOF(.fast);
    .tdata : AT(__tdata_load_addr__) ALIGN(8) {{
        PROVIDE(__tdata_start__ = .);
        *(.tdata .tdata.*)
        . = ALIGN(8);
        PROVIDE(__tdata_end__ = .);
    }} > DLM

    .tbss (NOLOAD) : {{
        . = ALIGN(8);
        PROVIDE(__tbss_start__ = .);
        __thread_pointer$ = .;
        *(.tbss .tbss.* .tcommon)
        . = ALIGN(8);
        PROVIDE(__tbss_end__ = .);
    }} > DLM

    __noncacheable_init_load_addr__ = __tdata_load_addr__ + SIZEOF(.tdata);
    __noncacheable_init_start__ = 0;
    __noncacheable_init_end__ = 0;
    __noncacheable_bss_start__ = 0;
    __noncacheable_bss_end__ = 0;
    __fast_ram_init_load_addr__ = __noncacheable_init_load_addr__;
    __fast_ram_init_start__ = 0;
    __fast_ram_init_end__ = 0;
    __fast_ram_bss_start__ = 0;
    __fast_ram_bss_end__ = 0;

    .boot_trial_shared (NOLOAD) : {{ KEEP(*(.bss.boot_trial_shared)) }} > DLM_TRIAL
    .boot_handoff (NOLOAD) : {{ KEEP(*(.bss.boot_handoff)) }} > AHB_HANDOFF

    .bss (NOLOAD) : {{
        . = ALIGN(8);
        __bss_start__ = .;
        *(.bss .bss.* .sbss* .scommon* .dynsbss*)
        *(COMMON)
        . = ALIGN(8);
        _end = .;
        __bss_end__ = .;
    }} > DLM

    .heap (NOLOAD) : {{
        . = ALIGN(8);
        __heap_start__ = .;
        . += HEAP_SIZE;
        . = ALIGN(8);
        __heap_end__ = .;
    }} > DLM

    .stack (NOLOAD) : {{
        . = ALIGN(16);
        __stack_base__ = .;
        . += STACK_SIZE;
        . = ALIGN(16);
        PROVIDE(_stack = .);
        PROVIDE(_stack_safe = .);
    }} > DLM

    __fw_size__ = SIZEOF(.start) + SIZEOF(.vectors) + SIZEOF(.rel) + SIZEOF(.text) + SIZEOF(.data) + SIZEOF(.fast) + SIZEOF(.tdata) + SIZEOF(.eh_frame) + SIZEOF(.eh_frame_hdr);
    __last_addr__ = __tdata_load_addr__ + SIZEOF(.tdata);
    ASSERT(__last_addr__ <= ORIGIN(FLASH) + LENGTH(FLASH), \"HPM Bootloader exceeds flash partition\")
    ASSERT(SIZEOF(.boot_trial_shared) == 256, \"Boot confirmation mailbox changed\")
    ASSERT(SIZEOF(.boot_handoff) == 32, \"Boot handoff mailbox changed\")
}}
"
    )
}

pub(super) fn generate(configuration: &BootConfiguration, output: &Path) -> Result<Value, String> {
    let loader = &configuration.loader;
    if configuration.core.code != 3
        || loader.address != FLASH_BASE
        || loader.bytes < MIN_LOADER_BYTES
        || !loader.bytes.is_multiple_of(SECTOR_BYTES)
        || loader
            .address
            .checked_add(loader.bytes)
            .is_none_or(|end| end > FLASH_BASE + FLASH_BYTES)
    {
        return Err(
            "HPM5E3Y Bootloader 需要位于 0x80000000 起至少 24 KiB 的连续 4 KiB 扇区".into(),
        );
    }
    crate::generator::write(
        &output.join("loader.ld"),
        linker(loader.address, loader.bytes),
    )?;
    crate::generator::write(
        &output.join("boot_shared.c"),
        "#include \"boot_handoff.h\"\n#include \"boot_trial.h\"\nBootTrialShared boot_trial_shared __attribute__((section(\".bss.boot_trial_shared\"), aligned(32), used));\nBootHandoff boot_handoff __attribute__((section(\".bss.boot_handoff\"), aligned(4), used));\n",
    )?;
    crate::generator::write(
        &output.join("loader_entry.c"),
        "#include \"boot_configuration.h\"
#include \"boot_flash.h\"
#include \"boot_flash_io.h\"
#include \"boot_handoff.h\"
#include \"boot_start.h\"
#include \"boot_trial.h\"

extern BootTrialShared boot_trial_shared;
extern BootHandoff boot_handoff;

static bool always_ok(void *context) {
    (void)context;
    return true;
}

_Noreturn void boot_runtime_run(void) {
    if (boot_start_io_initialize()) {
        BootFlash flash = {0};
        BootStorage storage =
            boot_flash_open(&flash, &boot_configuration, (void *)0, always_ok, (void (*)(void *))0);
        Bootloader loader = {0};
        BootResult res = boot_initialize(&loader, &boot_configuration, storage);
        if (res == BOOT_OK) {
            (void)boot_trial_confirm(&loader, &boot_trial_shared);
            (void)boot_resume(&loader);
        }
        BootStartEntry entries[BOOT_MAX_IMAGES] = {0};
        BootManifest manifest = {0};
        bool ready = false;
        BootReason boot_reason = BOOT_REASON_DIRECT;
        uint32_t image_version = 0u;
        if (boot_start_inspect(&loader, entries) &&
            boot_prepare_start(&loader, &manifest) == BOOT_OK) {
            ready = true;
            boot_reason = loader.record.phase == BOOT_TRIAL
                              ? BOOT_REASON_TRIAL
                              : (loader.record.phase == BOOT_ROLLBACK ? BOOT_REASON_ROLLBACK
                                                                      : BOOT_REASON_CONFIRMED);
            image_version = manifest.release;
            if (loader.record.phase == BOOT_TRIAL)
                (void)boot_trial_prepare(&boot_trial_shared, &loader);
        } else if (boot_start_inspect_direct(&boot_configuration, boot_flash_io_read, entries)) {
            ready = true;
        }
        if (ready) {
            boot_handoff_write(&boot_handoff,
                               boot_reason,
                               image_version,
                               loader.record.confirmed,
                               loader.record.attempts,
                               entries[0].entry);
            (void)boot_start_io_enter(&entries[0]);
        }
    }
    for (;;) {
        __asm volatile(\"wfi\");
    }
}

int main(void) {
    boot_runtime_run();
}
",
    )?;
    Ok(json!({
        "provided": true,
        "runtimeIntegrated": true,
        "firmwareReady": true,
        "coordinator": {
            "core": "rv32",
            "coreCode": 3,
            "address": loader.address,
            "bytes": loader.bytes,
            "entry": "loader_entry.c",
            "gccLinker": "loader.ld"
        },
        "sources": [
            "platform/boot_start.c",
            "platform/boot_start_io.c",
            "boot_shared.c"
        ],
        "trialShared": {
            "address": TRIAL_ADDRESS,
            "bytes": 256,
            "zeroedByStartup": false,
            "cacheable": false,
            "section": ".bss.boot_trial_shared"
        },
        "handoffShared": {
            "address": HANDOFF_ADDRESS,
            "bytes": 32,
            "zeroedByStartup": false,
            "cacheable": false,
            "section": ".bss.boot_handoff"
        },
        "requires": [
            "boot_runtime_run",
            "application-confirmation"
        ]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deployment::{BootMode, set_boot_mode};

    #[test]
    fn hpm5e_managed_bootloader_generates_runtime_and_hex_flash_profile() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap();
        let bytes =
            std::fs::read(root.join("projects/YITA_100P_C/YITA_100P_C.rtcode.json")).unwrap();
        let mut project: Value = serde_json::from_slice(&bytes).unwrap();
        crate::configuration::normalize_project(&mut project);
        set_boot_mode(&mut project, BootMode::Managed).unwrap();
        assert_eq!(crate::bootloader::build_blocker(&project), None);

        let flash = crate::generator::hpm_board::flash(&project).unwrap();
        assert_eq!(flash["bootloader"]["loader"]["address"], 0x8000_0000u64);
        assert_eq!(flash["bootloader"]["loader"]["maxBytes"], 24 * 1024);
        assert_eq!(flash["bootloader"]["journalA"]["address"], 0x8000_6000u64);
        assert_eq!(flash["bootloader"]["journalB"]["address"], 0x8000_7000u64);

        let out = std::env::temp_dir().join(format!("abd-hpm-boot-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let meta = crate::bootloader::generate(&project, &root.join("slave"), &out).unwrap();
        assert_eq!(meta["platformStorage"]["provided"], true);
        assert_eq!(meta["platformStartup"]["firmwareReady"], true);
        assert_eq!(meta["platformStartup"]["coordinator"]["core"], "rv32");
        for file in [
            "loader.ld",
            "boot_shared.c",
            "loader_entry.c",
            "boot_configuration.c",
            "platform/boot_flash.c",
            "platform/boot_flash_io.c",
            "platform/boot_start.c",
            "platform/boot_start_io.c",
        ] {
            assert!(out.join(file).is_file(), "missing generated file {file}");
        }
        let _ = std::fs::remove_dir_all(&out);

        let profile = crate::rtlink_profile::build_rtlink_profile(&project, None);
        assert_eq!(profile["firmwareImage"], "build/slave.hex");
    }
}
