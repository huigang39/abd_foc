use rtcore::ScalarType;
use std::path::Path;
#[test]
fn arm_elf_decodes_struct_arrays_types_and_fixed_addresses() {
    let symbols = rtlink::jlink::symbols::load(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/debug-vars.elf.bin"
    )))
    .unwrap();
    let get = |name| {
        symbols
            .variables
            .iter()
            .find(|v| v.name == name)
            .unwrap_or_else(|| panic!("missing {name}; {:?}", symbols.variables))
    };
    assert_eq!(get("motor.speed").scalar, ScalarType::F32);
    assert_eq!(get("motor.current").scalar, ScalarType::I16);
    assert_eq!(get("motor.current").address, get("motor.speed").address + 4);
    assert_eq!(get("motor.position").scalar, ScalarType::F64);
    assert_eq!(get("phase[1][2]").address, get("phase[0][0]").address + 20);
    assert_eq!(get("counter").scalar, ScalarType::I32);
    assert_eq!(get("enabled").scalar, ScalarType::Bool);
    assert_eq!(get("ticks").scalar, ScalarType::U64);
    assert_eq!(get("hidden").scalar, ScalarType::F32);
    assert!(
        !symbols
            .variables
            .iter()
            .any(|v| v.name.starts_with("flags."))
    );
    assert!(symbols.variables.iter().all(|v| v.address > 0));
}
#[test]
fn invalid_symbol_file_reports_an_error() {
    assert!(
        rtlink::jlink::symbols::load(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/debug-vars.c"
        )))
        .is_err()
    );
}
