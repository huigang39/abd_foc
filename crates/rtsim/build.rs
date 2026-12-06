fn main() {
    let sources = [
        "../../codebase/firmware/algorithms/current_loop/current_controller.c",
        "../../codebase/firmware/algorithms/current_loop/current_controller_config.c",
        "../../codebase/firmware/algorithms/current_loop/angle_delay.c",
        "../../codebase/firmware/application/control_loop/speed_controller.c",
        "native/controller.c",
    ];
    cc::Build::new()
        .files(sources)
        .include("../../codebase/firmware/algorithms/current_loop")
        .include("../../codebase/firmware/algorithms/compensator")
        .include("../../codebase/firmware/algorithms/modulation")
        .include("../../codebase/firmware/application/control_loop")
        .flag_if_supported("-std=c11")
        .compile("simulation_control");
    for source in sources {
        println!("cargo:rerun-if-changed={source}");
    }
    for path in [
        "../../codebase/firmware/algorithms/current_loop/current_controller.h",
        "../../codebase/firmware/algorithms/current_loop/angle_delay.h",
        "../../codebase/firmware/algorithms/modulation",
        "../../codebase/firmware/application/control_loop/speed_controller.h",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
}
