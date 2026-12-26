use crate::bootloader::BootConfiguration;
use serde_json::{Value, json};
use std::path::Path;

const PARK_BYTES: u32 = 65536;
const SHARED_ADDRESS: u32 = 0x38000fc0;
const TRIAL_ADDRESS: u32 = 0x38000e00;

fn linker(address: u32, bytes: u32, core: u32) -> String {
    let ram = if core == 1 { 0x00000100 } else { 0x30000000 };
    let data = if core == 1 { 0x20000000 } else { 0x30004000 };
    format!(
        "ENTRY(Reset_Handler)
MEMORY {{
  FLASH (rx) : ORIGIN = 0x{address:08x}, LENGTH = {bytes}
  RAMCODE (xrw) : ORIGIN = 0x{ram:08x}, LENGTH = 16384
  DATA (rw) : ORIGIN = 0x{data:08x}, LENGTH = 65536
  SHARED (rw) : ORIGIN = 0x{SHARED_ADDRESS:08x}, LENGTH = 64
  TRIAL (rw) : ORIGIN = 0x{TRIAL_ADDRESS:08x}, LENGTH = 256
}}
boot_stack_top = ORIGIN(DATA) + LENGTH(DATA);
SECTIONS {{
  .isr_vector : {{ KEEP(*(.isr_vector)) }} > FLASH
  .text : {{ *(.text .text.*) *(.rodata .rodata.*) }} > FLASH
  .ARM.extab : {{ *(.ARM.extab*) }} > FLASH
  .ARM.exidx : {{ *(.ARM.exidx*) }} > FLASH
  _siramfunc = LOADADDR(.ramfunc);
  .ramfunc : {{ _sramfunc = .; *(.ramfunc .ramfunc.*) . = ALIGN(4); _eramfunc = .; }} > RAMCODE AT> FLASH
  _sidata = LOADADDR(.data);
  .data : {{ _sdata = .; *(.data .data.*) . = ALIGN(4); _edata = .; }} > DATA AT> FLASH
  .boot_park_shared (NOLOAD) : {{ KEEP(*(.bss.boot_park_shared)) }} > SHARED
  .boot_trial_shared (NOLOAD) : {{ KEEP(*(.bss.boot_trial_shared)) }} > TRIAL
  .bss (NOLOAD) : {{ _sbss = .; *(.bss .bss.*) *(COMMON) . = ALIGN(8); _ebss = .; }} > DATA
  ASSERT(_ebss <= boot_stack_top - 8192, \"Boot stack reservation exceeded\")
  ASSERT(SIZEOF(.isr_vector) == 1024, \"Boot vectors changed\")
  ASSERT(SIZEOF(.boot_park_shared) == 64, \"Boot mailbox changed\")
  ASSERT(SIZEOF(.boot_trial_shared) == 256, \"Boot confirmation mailbox changed\")
  /DISCARD/ : {{ *(.note.GNU-stack) }}
}}
"
    )
}

fn scatter(address: u32, bytes: u32, core: u32) -> String {
    let ram = if core == 1 { 0x00000100 } else { 0x30000000 };
    let data = if core == 1 { 0x20000000 } else { 0x30004000 };
    format!(
        "LR_BOOT 0x{address:08x} {bytes} {{
  ER_BOOT 0x{address:08x} {bytes} {{ *(.isr_vector, +FIRST) *(InRoot$$Sections) .ANY (+RO) }}
  ER_BOOT_RAM 0x{ram:08x} 16384 {{ *(.ramfunc) }}
  RW_BOOT_SHARED 0x{SHARED_ADDRESS:08x} UNINIT 64 {{ *(.bss.boot_park_shared) }}
  RW_BOOT_TRIAL 0x{TRIAL_ADDRESS:08x} UNINIT 256 {{ *(.bss.boot_trial_shared) }}
  RW_BOOT_DATA 0x{data:08x} 57344 {{ .ANY (+RW +ZI) }}
  ARM_LIB_STACK 0x{stack:08x} EMPTY -8192 {{ }}
}}
",
        stack = data + 65536
    )
}

pub(super) fn generate(configuration: &BootConfiguration, output: &Path) -> Result<Value, String> {
    let coordinator = configuration.core.code;
    let loader = &configuration.loader;
    if !matches!(coordinator, 1 | 2)
        || loader.bytes < PARK_BYTES * 2
        || !loader.address.is_multiple_of(PARK_BYTES)
        || !loader.bytes.is_multiple_of(PARK_BYTES)
        || loader.address < 0x08000000
        || loader
            .address
            .checked_add(loader.bytes)
            .is_none_or(|end| end > 0x08200000 || (loader.address ^ (end - 1)) & 0x00100000 != 0)
    {
        return Err("STM32 Bootloader 需要同一 Flash Bank 内至少 128 KiB 的连续扇区".into());
    }
    let peer = if coordinator == 1 { 2 } else { 1 };
    let main_bytes = loader.bytes - PARK_BYTES;
    let park_address = loader.address + main_bytes;
    let core_name = |code| if code == 1 { "cm7" } else { "cm4" };
    for (name, core, address, bytes) in [
        ("loader", coordinator, loader.address, main_bytes),
        ("parking", peer, park_address, PARK_BYTES),
    ] {
        crate::generator::write(
            &output.join(format!("{name}.ld")),
            linker(address, bytes, core),
        )?;
        crate::generator::write(
            &output.join(format!("{name}.sct")),
            scatter(address, bytes, core),
        )?;
    }
    crate::generator::write(
        &output.join("boot_shared.c"),
        "#include \"boot_park.h\"\n#include \"boot_trial.h\"\nBootParkShared boot_park_shared __attribute__((section(\".bss.boot_park_shared\"), aligned(32)));\nBootTrialShared boot_trial_shared __attribute__((section(\".bss.boot_trial_shared\"), aligned(32)));\n",
    )?;
    crate::generator::write(
        &output.join("parking_entry.c"),
        "#include \"boot_park.h\"\n#include \"boot_configuration.h\"\nextern BootParkShared boot_park_shared;\nint main(void) { boot_park_io_wait(&boot_park_shared, &boot_configuration); }\n",
    )?;
    crate::generator::write(
        &output.join("loader_entry.c"),
        "#include \"boot_configuration.h\"
#include \"boot_flash.h\"
#include \"boot_flash_io.h\"
#include \"boot_handoff.h\"
#include \"boot_park.h\"
#include \"boot_start.h\"
#include \"boot_trial.h\"
#include \"stm32h7xx_hal.h\"

extern BootParkShared boot_park_shared;
extern BootTrialShared boot_trial_shared;

static bool always_ok(void *context) {
    (void)context;
    return true;
}

static bool inspect_direct_flash(const BootConfiguration *cfg, BootStartEntry entries[BOOT_MAX_IMAGES]) {
    if (!cfg || !cfg->image_count || cfg->image_count > BOOT_MAX_IMAGES)
        return false;
    for (unsigned i = 0; i < cfg->image_count; ++i) {
        const BootApplication *app = &cfg->applications[i];
        uint32_t words[2];
        if (!boot_flash_io_read(app->region.address, words, sizeof(words)) ||
            !boot_start_validate_entry(app->core, app->region.address, app->region.bytes, words, &entries[i]))
            return false;
    }
    return true;
}

_Noreturn void boot_runtime_run(void) {
    if (boot_start_io_initialize()) {
        const unsigned coord = boot_configuration.core;
        const unsigned peer = coord == 1u ? 2u : 1u;
        BootPark park = {0};
        bool parked = false;
        if (boot_start_io_peer_held(peer)) {
            if (boot_park_begin(&park, &boot_park_shared, &boot_configuration, 1u, 0u, 500000u)) {
                for (uint32_t step = 0; step < 500000u; ++step) {
                    if (boot_park_poll(&park, step)) {
                        parked = true;
                        break;
                    }
                }
            }
        }
        BootFlash flash = {0};
        BootStorage storage = boot_flash_open(
            &flash,
            &boot_configuration,
            parked ? (void *)&park : (void *)0,
            parked ? boot_park_quiescent : always_ok,
            (void (*)(void *))0,
            3300u);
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
        } else if (inspect_direct_flash(&boot_configuration, entries)) {
            ready = true;
        }
        if (ready) {
            const BootStartEntry *coord_entry = (const BootStartEntry *)0;
            const BootStartEntry *peer_entry = (const BootStartEntry *)0;
            for (unsigned i = 0; i < boot_configuration.image_count; ++i) {
                if (entries[i].core == coord)
                    coord_entry = &entries[i];
                else if (entries[i].core == peer)
                    peer_entry = &entries[i];
            }
            if (peer_entry) {
                if (parked)
                    (void)boot_park_release(&park, peer_entry, always_ok, (void *)0);
                else if (boot_start_io_peer_held(peer))
                    (void)boot_start_io_release_peer(peer, peer_entry->vector);
            }
            if (coord_entry) {
                BootHandoff handoff = {0};
                boot_handoff_write(&handoff,
                                   boot_reason,
                                   image_version,
                                   loader.record.confirmed,
                                   loader.record.attempts,
                                   coord_entry->entry);
                (void)boot_start_io_enter(coord_entry);
            }
        }
    }
    for (;;)
        __WFE();
}

int main(void) {
    boot_runtime_run();
}
",
    )?;
    Ok(json!({
        "provided":true,"runtimeIntegrated":true,"firmwareReady":true,
        "coordinator":{"core":core_name(coordinator),"coreCode":coordinator,
            "address":loader.address,"bytes":main_bytes,"entry":"loader_entry.c",
            "gccLinker":"loader.ld","ac6Linker":"loader.sct"},
        "parking":{"core":core_name(peer),"coreCode":peer,
            "address":park_address,"bytes":PARK_BYTES,"entry":"parking_entry.c",
            "gccLinker":"parking.ld","ac6Linker":"parking.sct"},
        "sources":["platform/boot_start.c","platform/boot_park.c","platform/boot_start_io.c",
            "platform/boot_reset.c","platform/arm_runtime.c","boot_shared.c"],
        "shared":{"address":SHARED_ADDRESS,"bytes":64,"zeroedByStartup":false,
            "cacheable":false,"section":".bss.boot_park_shared"},
        "trialShared":{"address":TRIAL_ADDRESS,"bytes":256,"zeroedByStartup":false,
            "cacheable":false,"section":".bss.boot_trial_shared"},
        "bootOptions":{"BOOT_CM7":coordinator==1,"BOOT_CM4":coordinator==2,
            "CM7_BOOT_ADD0":if coordinator==1 {loader.address>>16} else {park_address>>16},
            "CM7_BOOT_ADD1":if coordinator==1 {loader.address>>16} else {park_address>>16},
            "CM4_BOOT_ADD0":if coordinator==2 {loader.address>>16} else {park_address>>16},
            "CM4_BOOT_ADD1":if coordinator==2 {loader.address>>16} else {park_address>>16},
            "automaticallyWritten":false},
        "requires":["boot_runtime_run","boot-core-option-provisioning","cooperative-peer-firmware",
            "board-shutdown-before-release","application-confirmation"]
    }))
}
