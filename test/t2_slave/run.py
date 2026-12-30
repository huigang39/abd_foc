import argparse
import json
import os
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path


TESTS = Path(__file__).resolve().parent
ROOT = TESTS.parents[1]
LIBRARY = ROOT / "slave"
BUILD = ROOT / "target" / "firmware-tests"

SOURCES = {
    "test_actuator_calibration": ("actuator",),
    "test_board_peripherals": (),
    "test_bootloader": ("bootloader", "boot_hash", "boot_handoff", "boot_trial", "boot_foe", "boot_service"),
    "test_layer_contracts": (
        "actuator", "algorithm_exchange", "boot_foe", "boot_handoff", "boot_hash", "bootloader",
        "control", "control_mode", "control_step", "core_exchange", "drive_state", "fault",
        "runtime_detection_limits",
        "flash_io", "cogging", "cogging_config", "friction", "friction_config", "friction_temperature", "io_exchange",
        "lifecycle", "motion", "position_reference", "position_tracker", "report_harmonics",
        "s_curve", "sample_pwm", "velocity_controller", "velocity_observer", "temperature",
        "torque_control", "torque_controller", "torque_dob",
        "torque_dob_config", "torque_filter", "torque_filter_config", "harmonic_reducer_torque_harmonic",
        "harmonic_reducer_torque_harmonic_config", "torque_motion", "torque_residual", "torque_zero",
        "torque_zero_control", "torque_thermal_gradient", "torque_thermal_gradient_config",
        "vibration_damping", "vibration_damping_config",
    ),
    "test_calibration_review": (
        "actuator", "alignment", "byte_order", "checksum", "cia402", "control_mode", "host",
        "host_fast_torque", "host_mailbox", "cogging_config", "cogging_identification", "friction_temperature", "sdo_backup", "sdo_catalog", "sdo_log",
        "sdo_records", "sdo_store", "sdo", "runtime_detection_limits", "velocity_observer",
    ),
    "test_canfd_transport": (
        "actuator", "byte_order", "canfd_pdo", "canfd_sdo", "canfd_transport", "checksum",
        "cia402", "control_mode", "host", "host_fast_torque", "host_mailbox", "sdo_records",
        "sdo_store",
    ),
    "test_current_client": ("current_client", "core_exchange"),
    "test_current_loop": (
        "actuator", "angle_feedback", "current_controller",
        "current_controller_config", "current_loop", "flux_observer", "hfi_observer",
        "position_tracker", "sensorless_drive", "sliding_mode_observer",
        "runtime_detection_limits", "modulation",
    ),
    "test_cogging": (
        "actuator", "alignment", "angle_feedback", "calibration", "cogging",
        "cogging_config", "cogging_identification", "control", "control_mode", "control_step",
        "current_controller", "current_controller_config", "current_loop", "drive_init",
        "drive_state", "encoder_nonlinearity", "fault", "flux_observer", "friction",
        "friction_calibration", "friction_config", "friction_dynamics", "friction_heating",
        "friction_identification", "friction_temperature", "friction_thermal", "hfi_observer",
        "lifecycle", "modulation", "motion", "position_reference", "position_tracker",
        "report_harmonics", "runtime_detection_limits", "s_curve", "sensorless_calibration",
        "sensorless_drive", "sliding_mode_observer", "temperature", "torque_control",
        "torque_controller", "torque_dob", "torque_dob_config", "torque_filter",
        "torque_filter_config", "harmonic_reducer_torque_harmonic", "harmonic_reducer_torque_harmonic_config",
        "harmonic_reducer_torque_harmonic_fit", "torque_motion", "torque_residual", "harmonic_reducer_torque_ripple_calibration",
        "harmonic_reducer_torque_ripple_identification", "torque_zero", "torque_zero_control",
        "velocity_controller", "velocity_observer", "torque_thermal_gradient",
        "torque_thermal_gradient_config", "vibration_damping",
        "vibration_damping_config", "algorithm_exchange",
    ),
    "test_encoder_driver": ("encoder", "gw", "jg"),
    "test_encoder_gw": ("gw",),
    "test_ethercat_pdo": ("ethercat_pdo",),
    "test_foc_timing": ("hardware_runtime", "hardware_service", "current_client", "core_exchange"),
    "test_gate_driver": ("gate_driver", "gpio_gate_driver", "drv8353"),
    "test_fault_categories": ("encoder_nonlinearity", "sensorless_calibration", "sensorless_drive", "hfi_observer", "fault", "runtime_detection_limits", "lifecycle", "control_mode", "drive_state", "temperature", "velocity_observer",
        "torque_zero", "s_curve", "alignment", "velocity_controller", "torque_control", "torque_controller",
        "torque_filter", "torque_dob_config", "torque_thermal_gradient", "torque_thermal_gradient_config",
        "vibration_damping_config", "cogging", "cogging_config", "actuator"),
    "test_friction_heat": ("friction_heating", "friction_thermal", "friction_temperature",
        "friction_identification", "friction_dynamics", "runtime_detection_limits", "s_curve"),
    "test_friction_current": ("friction", "friction_config", "friction_identification", "friction_dynamics", "runtime_detection_limits", "s_curve"),
    "test_hfi_observer": ("current_controller", "current_controller_config", "flux_observer", "hfi_observer", "runtime_detection_limits", "sensorless_drive", "sliding_mode_observer"),
    "test_motion_planning": ("motion", "s_curve"),
    "test_sdo_records": ("byte_order", "sdo_records"),
    "test_sdo_store_geometry": ("byte_order", "checksum", "sdo_records", "sdo_store"),
    "test_pdo_tuning": (
        "actuator", "byte_order", "canfd_pdo", "canfd_sdo", "canfd_transport", "checksum",
        "cia402", "control_mode", "current_controller_config", "ethercat_pdo",
        "host", "host_fast_torque", "host_mailbox", "host_tuning", "sdo_records",
        "sdo_store", "shared_memory_transport", "velocity_observer", "torque_controller",
    ),
    "test_position_feedback": ("position_tracker", "position_reference"),
    "test_protocol": ("byte_order", "checksum", "host_mailbox", "host_fast_torque"),
    "test_shared_memory": ("byte_order", "checksum", "control_mode", "host_mailbox", "shared_memory_transport"),
    "test_sound_injection": (
        "actuator", "byte_order", "checksum", "cia402", "control_mode",
        "current_controller", "current_controller_config", "high_frequency_injection",
        "host", "host_fast_torque", "host_mailbox", "sound_synthesis",
    ),
    "test_velocity_observer": ("velocity_observer",),
    "test_torque_control": (
        "actuator", "algorithm_exchange", "cogging", "cogging_config", "friction", "friction_config", "friction_temperature", "report_harmonics",
        "torque_control", "torque_motion", "torque_controller", "torque_dob",
        "torque_dob_config", "torque_filter",
        "torque_filter_config", "harmonic_reducer_torque_harmonic", "harmonic_reducer_torque_harmonic_config", "torque_residual", "torque_zero", "torque_zero_control", "runtime_detection_limits", "s_curve",
        "torque_thermal_gradient", "torque_thermal_gradient_config",
        "vibration_damping", "vibration_damping_config",
    ),
    "test_torque_feedback": ("torque_controller",),
    "test_torque_reference": ("torque_controller",),
    "test_harmonic_reducer_torque_ripple": ("harmonic_reducer_torque_ripple_identification", "runtime_detection_limits", "s_curve", "harmonic_reducer_torque_harmonic", "harmonic_reducer_torque_harmonic_fit",
                           "harmonic_reducer_torque_harmonic_config"),
    "test_torque_sensor": ("byte_order", "checksum", "kw", "ld", "smh", "torque_sensor", "xh"),
    "test_torque_zero_control": ("actuator", "torque_zero", "torque_zero_control", "runtime_detection_limits", "s_curve"),
    "test_torque_thermal_gradient": ("torque_thermal_gradient", "torque_thermal_gradient_config"),
    "test_vibration_damping": ("vibration_damping", "vibration_damping_config"),
}
SOURCES["test_alignment_resume"] = tuple(dict.fromkeys((
    *SOURCES["test_calibration_review"], *SOURCES["test_torque_control"],
    "calibration", "drive_state", "lifecycle", "velocity_controller",
)))
SOURCES["test_startup_sound"] = tuple(dict.fromkeys((
    *SOURCES["test_alignment_resume"],
    "sound", "sound_synthesis", "high_frequency_injection",
    "sdo_service", "sdo_mailbox",
    "friction_identification", "friction_dynamics", "harmonic_reducer_torque_ripple_identification",
    "temperature", "current_controller", "current_controller_config",
)))
SOURCES["test_test_interface"] = tuple(dict.fromkeys((
    *SOURCES["test_fault_categories"],
    "byte_order", "checksum", "fault_selftest",
    "host_mailbox", "host_test_probe",
    "sdo_records", "sdo_store", "sdo_test_probe",
)))


SOURCES["test_diagnostics_protocol"] = tuple(dict.fromkeys((
    *SOURCES["test_startup_sound"],
    "canfd_sdo", "profiler", "event_log",
)))
SOURCES["test_profiler_and_events"] = tuple(dict.fromkeys((
    *SOURCES["test_current_loop"],
    "hardware_runtime", "hardware_service", "current_client", "core_exchange",
    "profiler", "event_log",
)))


def compose_headers(output_dir=None, overrides=None):
    selection = {
        "control_feedback": "motion",
        "calibration_observer": "flux",
        "velocity_feedback": "pll",
        "current_observer": "none",
        "current_sliding_observer": "none",
        "sensorless": "none",
        "sound": "none",
        "profiling": "none",
        "event_log": "none",
        "algorithm_execution": "local",
        "calibration_storage": "volatile",
    }
    if overrides:
        selection.update(overrides)
    manifest = json.loads((LIBRARY / "library.json").read_text(encoding="utf-8"))
    generated = (output_dir or (BUILD / "include")) / "composition"
    generated.mkdir(parents=True, exist_ok=True)
    for name, spec in manifest["composition"].items():
        variant = selection.get(spec["select"])
        if variant is None:
            continue
        source = spec["variants"][variant]
        parts = source if isinstance(source, list) else [source]
        fragment = b"\n".join((LIBRARY / part).read_bytes() for part in parts if part)
        (generated / Path(name).name).write_bytes(fragment)


def main():
    parser = argparse.ArgumentParser(description="Build and run native firmware tests with GCC")
    parser.add_argument("tests", nargs="*", help="Test names without the .c extension")
    parser.add_argument("--cc", default=os.environ.get("CC", "gcc"))
    parser.add_argument("--benchmark-foc", action="store_true", help="Time the host current loop")
    parser.add_argument("-j", "--jobs", type=int, default=3)
    args = parser.parse_args()
    missing = {path.stem for path in TESTS.glob("test_*.c")} - SOURCES.keys()
    if missing:
        parser.error(f"Register test dependencies in SOURCES for {sorted(missing)}")
    selected = args.tests or (["test_current_loop"] if args.benchmark_foc else sorted(SOURCES))
    if args.benchmark_foc and selected != ["test_current_loop"]:
        parser.error("--benchmark-foc must run test_current_loop in isolation")
    unknown = set(selected) - SOURCES.keys()
    if unknown:
        parser.error(f"Unknown tests {sorted(unknown)}")
    if args.jobs < 1:
        parser.error("--jobs must be positive")

    compose_headers()
    compose_headers(BUILD / "include-telemetry", {"profiling": "enabled", "event_log": "enabled"})
    compose_headers(BUILD / "include-sound", {"sound": "sound"})
    compose_headers(
        BUILD / "include-sensorless",
        {"current_observer": "flux", "current_sliding_observer": "smo", "sensorless": "observer"},
    )
    dependencies = {source for name in selected for source in SOURCES[name]}
    sources = {}
    for path in LIBRARY.rglob("*.c"):
        if path.stem in dependencies:
            if path.stem in sources:
                parser.error(f"Ambiguous firmware source {path.name}")
            sources[path.stem] = path
    if dependencies - sources.keys():
        parser.error(f"Missing sources {sorted(dependencies - sources.keys())}")
    headers = sorted({path.parent for path in LIBRARY.rglob("*.h")})
    base_flags = ["-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "-Wpedantic"]
    header_flags = [f"-I{path}" for path in headers]
    env = dict(os.environ, TEMP=str(BUILD), TMP=str(BUILD), TMPDIR=str(BUILD))

    def run(name):
        output = BUILD / (name + (".exe" if os.name == "nt" else ""))
        support_tests = {
            "test_alignment_resume",
            "test_calibration_review",
            "test_canfd_transport",
            "test_cogging",
            "test_current_client",
            "test_diagnostics_protocol",
            "test_encoder_driver",
            "test_encoder_gw",
            "test_foc_timing",
            "test_gate_driver",
            "test_layer_contracts",
            "test_pdo_tuning",
            "test_profiler_and_events",
            "test_sound_injection",
            "test_startup_sound",
        }
        telemetry_tests = {"test_diagnostics_protocol", "test_profiler_and_events"}
        sound_tests = {"test_sound_injection"}
        sensorless_tests = {"test_cogging", "test_current_loop"}
        include_root = BUILD / (
            "include-telemetry"
            if name in telemetry_tests
            else (
                "include-sound"
                if name in sound_tests
                else ("include-sensorless" if name in sensorless_tests else "include")
            )
        )
        command = [args.cc]
        if name in support_tests:
            command.append(f"-I{TESTS / 'support'}")
        command.extend(base_flags)
        command.append(f"-I{include_root}")
        command.extend(header_flags)
        if name in {"test_alignment_resume", "test_calibration_review", "test_diagnostics_protocol", "test_fault_categories", "test_startup_sound", "test_test_interface"}:
            command.append("-flto")
        if name == "test_torque_sensor":
            command.insert(1, f"-I{TESTS / 'support'}")
        command.append(TESTS / f"{name}.c")
        command.extend(sources[key] for key in SOURCES[name])
        command.extend(["-lm", "-o", output])
        run_command = [output, "--benchmark"] if args.benchmark_foc else [output]
        for invocation in (command, run_command):
            result = subprocess.run(invocation, cwd=BUILD, env=env, capture_output=True)
            if result.returncode:
                print(f"FAIL {name} ({result.returncode})", flush=True)
                print((result.stdout + result.stderr).decode(errors="replace"), flush=True)
                return False
            if args.benchmark_foc and result.stdout:
                print(result.stdout.decode(errors="replace"), end="", flush=True)
        print(f"PASS {name}", flush=True)
        return True

    with ThreadPoolExecutor(args.jobs) as pool:
        passed = sum(pool.map(run, sorted(set(selected))))
    total = len(set(selected))
    print(f"{passed}/{total} firmware tests passed")
    return 0 if passed == total else 1


if __name__ == "__main__":
    raise SystemExit(main())
