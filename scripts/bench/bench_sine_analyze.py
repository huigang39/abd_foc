import argparse
import csv
import json
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np


def integral_mean(values, time_s):
    intervals = np.diff(time_s)
    return float(np.sum((values[:-1] + values[1:]) * .5 * intervals) / np.sum(intervals))


def metrics(time_s, command, measured, hz):
    error = command - measured
    basis = np.column_stack((np.sin(2 * np.pi * hz * time_s), np.cos(2 * np.pi * hz * time_s), np.ones(len(time_s))))
    fits = [np.linalg.lstsq(basis, signal, rcond=None)[0] for signal in (command, measured)]
    amplitudes = [float(np.hypot(fit[0], fit[1])) for fit in fits]
    phases = [float(np.arctan2(fit[1], fit[0])) for fit in fits]
    lag = float(np.arctan2(np.sin(phases[0] - phases[1]), np.cos(phases[0] - phases[1])))
    return {
        "samples": len(time_s), "duration_s": float(time_s[-1] - time_s[0]),
        "bias_nm": integral_mean(error, time_s),
        "rmse_nm": float(np.sqrt(integral_mean(error * error, time_s))),
        "maximum_absolute_error_nm": float(np.max(np.abs(error))),
        "p95_absolute_error_nm": float(np.percentile(np.abs(error), 95)),
        "fraction_below_0_1_nm": float(np.mean(np.abs(error) < .1)),
        "command_fundamental_amplitude_nm": amplitudes[0],
        "feedback_fundamental_amplitude_nm": amplitudes[1],
        "amplitude_ratio": amplitudes[1] / amplitudes[0],
        "phase_lag_deg": float(np.degrees(lag)),
        "equivalent_delay_ms": lag / (2 * np.pi * hz) * 1000,
        "feedback_nonsinusoidal_rms_nm": float(np.sqrt(integral_mean((measured - basis @ fits[1]) ** 2, time_s)))
    }


def analyze(directory):
    config = json.loads((directory / "test_config.json").read_text())
    with (directory / "samples.csv").open(encoding="utf-8") as file:
        all_rows = list(csv.DictReader(file))
    rows = [row for row in all_rows if row["phase"] == "sine" and int(row["statusword"]) & 0x6f == 0x27]
    if len(rows) < 3:
        raise ValueError(f"Insufficient sine samples: {directory}")
    counters = np.array([int(row["device_us"]) for row in rows], dtype=np.int64)
    time_s = np.concatenate(([0.0], np.cumsum(np.diff(counters) & 0xffffffff) * 1e-6))
    command = np.array([float(row["command_nm"]) for row in rows])
    measured = np.array([float(row["load_nm"]) for row in rows])
    if not np.all(np.isfinite(command)) or not np.all(np.isfinite(measured)):
        raise ValueError("Nonfinite sine measurements")
    hz = config["sine_hz"]
    retained = time_s >= 1 / hz
    shutdown_path = directory / "shutdown.json"
    shutdown = json.loads(shutdown_path.read_text()) if shutdown_path.exists() else None
    active_faults = sorted(set(int(row["faults"]) for row in rows))
    expected_duration_s = config["sine_cycles"] / hz
    report = {
        "run": directory.name, "configuration": config,
        "faults": sorted(set(int(row["faults"]) for row in all_rows)),
        "active_faults": active_faults,
        "expected_sine_duration_s": expected_duration_s,
        "completed_cleanly": bool(time_s[-1] >= expected_duration_s - .1 and active_faults == [0]
                                  and shutdown and shutdown["output_disabled_confirmed"]
                                  and shutdown["error"] is None and (directory / "result.json").exists()),
        "all_cycles": metrics(time_s, command, measured, hz),
        "settled_cycles": metrics(time_s[retained], command[retained], measured[retained], hz) if np.count_nonzero(retained) >= 3 else None,
        "discarded_initial_cycles": 1,
        "maximum_sample_gap_ms": float(np.max(np.diff(time_s)) * 1000),
        "maximum_abs_speed_rad_s": max(abs(float(row["speed_rad_s"])) for row in all_rows),
        "maximum_abs_iq_a": max(abs(float(row["iq_a"])) for row in all_rows)
    }
    watches_path = directory / "watches.json"
    if watches_path.exists() and not config.get("fast_sine", False):
        watches = json.loads(watches_path.read_text())
        for index, watch in enumerate(watches):
            values = np.array([float(row["watch_values"].split("|")[index]) for row in rows])
            if watch["name"] == "drive.torque.corrected_nm":
                report["raw_corrected_all_cycles"] = metrics(time_s, command, values, hz)
                report["raw_corrected_cycles"] = metrics(time_s[retained], command[retained], values[retained], hz) if np.count_nonzero(retained) >= 3 else None
            if watch["name"] == "drive.torque.controller.reference_nm":
                report["maximum_reference_command_difference_nm"] = float(np.max(np.abs(values - command)))
            if watch["name"] == "drive.torque.controller.limited":
                report["controller_limited_samples"] = int(np.count_nonzero(values))
    report["shutdown"] = shutdown
    report["full_waveform_below_0_1_nm"] = report["completed_cleanly"] and report["all_cycles"]["maximum_absolute_error_nm"] < .1
    report["acceptance_metric"] = "maximum_absolute_error_after_first_complete_cycle"
    report["settled_waveform_below_0_1_nm"] = bool(report["completed_cleanly"] and report["settled_cycles"]
                                                 and report["settled_cycles"]["maximum_absolute_error_nm"] < .1)
    (directory / "sine_analysis.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    figure, axes = plt.subplots(3, 1, figsize=(11, 8), sharex=True)
    axes[0].plot(time_s, command, "--", label="Command")
    axes[0].plot(time_s, measured, label="Load feedback", linewidth=1)
    axes[0].set_ylabel("Torque (Nm)")
    axes[0].set_title(f"Sine tracking: amplitude {config['sine_amplitude_nm']:g} Nm, {hz:g} Hz")
    axes[0].legend()
    axes[1].plot(time_s, command - measured, linewidth=1)
    axes[1].axhspan(-.1, .1, color="green", alpha=.2)
    axes[1].set_ylabel("Error (Nm)")
    axes[2].plot(time_s, [float(row["speed_rad_s"]) for row in rows], linewidth=1)
    axes[2].set_ylabel("Output speed (rad/s)")
    axes[2].set_xlabel("Device time from sine start (s)")
    for axis in axes:
        axis.axvspan(0, 1 / hz, color="grey", alpha=.12)
        axis.grid(alpha=.3)
    figure.tight_layout()
    figure.savefig(directory / "sine_tracking.png", dpi=160)
    plt.close(figure)
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directories", type=Path, nargs="+")
    args = parser.parse_args()
    for directory in args.directories:
        result = analyze(directory)
        print(json.dumps({key:result[key] for key in ("run","completed_cleanly","full_waveform_below_0_1_nm","settled_waveform_below_0_1_nm","active_faults","all_cycles","settled_cycles","shutdown")}, indent=2))
