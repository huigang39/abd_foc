use super::{Startup, gcc_link_args};
use object::{Object, ObjectSection, ObjectSegment, ObjectSymbol, SegmentFlags, elf};
use std::{fs, io::ErrorKind, path::Path, process::Command};

const FIXTURE: &str = r#"
extern unsigned _estack;
extern void __libc_init_array(void);
void Reset_Handler(void);
__attribute__((section(".isr_vector"), used))
const unsigned vectors[] = {(unsigned)&_estack, (unsigned)Reset_Handler};
#ifdef CORE_CM7
unsigned char identity[64] __attribute__((section(".identity")));
unsigned char host[256] __attribute__((section(".host_mailbox")));
unsigned char parameters[512] __attribute__((section(".sdo_mailbox")));
#endif
volatile unsigned marker = 1;
__attribute__((constructor)) void fixture_ctor(void) { marker = 7; }
__attribute__((section(".ramfunc"), noinline)) void ram_step(void) { marker++; }
int main(void) { ram_step(); return 0; }
void Reset_Handler(void) {
    __libc_init_array();
    main();
    for (;;) {}
}
"#;

#[test]
fn cmsis_owns_startup_and_keeps_executable_loads_read_only() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../slave/s2_hardware/board/platform/stm32h7");
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("fixture.c"), FIXTURE).unwrap();
    for (core, cpu, fpu, ram) in [
        ("cm7", "cortex-m7", "fpv5-d16", 0x100..0x10000),
        ("cm4", "cortex-m4", "fpv4-sp-d16", 0x30000000..0x30020000),
    ] {
        let image = dir.path().join(format!("{core}.elf"));
        let args = gcc_link_args(
            vec![
                format!("-mcpu={cpu}"),
                format!("-mfpu={fpu}"),
                format!("-DCORE_{}", core.to_uppercase()),
                "-mthumb".into(),
                "-mfloat-abi=hard".into(),
                "-Wl,--fatal-warnings".into(),
            ],
            Startup::Cmsis,
            &["fixture.c".into()],
            &root.join(format!("{core}.ld")),
            &image,
        );
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.tools/arm-gcc/bin")
            .join(format!("arm-none-eabi-gcc{}", std::env::consts::EXE_SUFFIX));
        let gcc = if bundled.is_file() {
            bundled.as_os_str().to_owned()
        } else {
            std::ffi::OsString::from("arm-none-eabi-gcc")
        };
        let output = match Command::new(&gcc)
            .current_dir(dir.path())
            .args(args)
            .output()
        {
            Err(e) if e.kind() == ErrorKind::NotFound => {
                eprintln!("skipping STM32 link test: arm-none-eabi-gcc not found");
                return;
            }
            result => result.unwrap(),
        };
        assert!(
            output.status.success(),
            "{core}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = fs::read(&image).unwrap();
        let file = object::File::parse(bytes.as_slice()).unwrap();
        let address = |name: &str| {
            file.symbol_by_name(name)
                .filter(|symbol| symbol.is_definition())
                .unwrap_or_else(|| panic!("{core}: missing {name}"))
                .address()
        };
        assert_eq!(file.entry(), address("Reset_Handler") | 1);
        let vectors = file.section_by_name(".isr_vector").unwrap().data().unwrap();
        assert_eq!(vectors[4..8], (file.entry() as u32).to_le_bytes());
        address("__libc_init_array");
        address("_init");
        let init = file.section_by_name(".init_array").unwrap().data().unwrap();
        let ctor = (address("fixture_ctor") as u32 | 1).to_le_bytes();
        assert!(init.as_chunks::<4>().0.iter().any(|word| word == &ctor));
        let step = address("ram_step") & !1;
        assert!(ram.contains(&step));
        let mut executable_ram = false;
        for segment in file.segments() {
            let SegmentFlags::Elf { p_flags } = segment.flags() else {
                panic!("expected ELF")
            };
            if p_flags & elf::PF_X != 0 {
                assert_eq!(
                    p_flags & elf::PF_W,
                    0,
                    "{core}: W+X at {:#x}",
                    segment.address()
                );
                executable_ram |=
                    (segment.address()..segment.address() + segment.size()).contains(&step);
            }
        }
        assert!(
            executable_ram,
            "{core}: ram_step missing from executable segment"
        );
        let map = fs::read(image.with_extension("map")).unwrap();
        assert!(
            !String::from_utf8_lossy(&map)
                .lines()
                .any(|line| { line.starts_with("LOAD ") && line.trim_end().ends_with("crt0.o") })
        );
    }
}
