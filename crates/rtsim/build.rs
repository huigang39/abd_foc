fn main() {
    let sources = [
        "../../codebase/algorithms/current/current.c",
        "../../codebase/algorithms/compensator/angle_delay.c",
        "../../codebase/application/control/speed.c",
        "native/controller.c",
    ];
    cc::Build::new()
        .files(sources)
        .include("../../codebase/algorithms/current")
        .include("../../codebase/algorithms/compensator")
        .include("../../codebase/algorithms/modulation")
        .include("../../codebase/application/control")
        .flag_if_supported("-std=c11")
        .compile("simulation_control");
    for source in sources {
        println!("cargo:rerun-if-changed={source}");
    }
    for path in [
        "../../codebase/algorithms/current/current.h",
        "../../codebase/algorithms/compensator/angle_delay.h",
        "../../codebase/algorithms/modulation",
        "../../codebase/application/control/speed.h",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
}
