import argparse
import csv
import json
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

from bench_sine_analyze import integral_mean


def analyze(directory, steady_start_s):
    config = json.loads((directory / "test_config.json").read_text(encoding="utf-8"))
    target_nm = config["pulse_nm"]
    with (directory / "samples.csv").open(encoding="utf-8") as stream:
        all_rows = list(csv.DictReader(stream))
    rows = [row for row in all_rows if row["phase"] == "pulse" and int(row["statusword"]) & 0x6f == 0x27
            and abs(float(row["command_nm"]) - target_nm) < 1e-5]
    if len(rows) < 3:
        raise ValueError("Insufficient confirmed step samples")
    counters = np.array([int(row["device_us"]) for row in rows], dtype=np.int64)
    time_s = np.concatenate(([0.0], np.cumsum(np.diff(counters) & 0xffffffff) * 1e-6))
    measured = np.array([float(row["load_nm"]) for row in rows])
    error = target_nm - measured
    retained = time_s >= steady_start_s
    if np.count_nonzero(retained) < 3:
        raise ValueError("Insufficient steady samples")
    outside = np.flatnonzero(np.abs(error) >= .1)
    settling_s = float(time_s[outside[-1] + 1]) if len(outside) and outside[-1] + 1 < len(time_s) else None if len(outside) else 0.0
    shutdown = json.loads((directory / "shutdown.json").read_text(encoding="utf-8"))
    active_faults = sorted({int(row["faults"]) for row in rows})
    report = {
        "run": directory.name, "configuration": config,
        "completed_cleanly": bool(time_s[-1] >= config["pulse_ms"] * .001 - .1 and active_faults == [0]
                                  and shutdown["output_disabled_confirmed"] and shutdown["error"] is None
                                  and (directory / "result.json").exists()),
        "active_faults": active_faults, "duration_s": float(time_s[-1]),
        "settling_to_0_1_nm_s": settling_s,
        "settled_band_observed_s": float(time_s[-1] - settling_s) if settling_s is not None else 0,
        "overshoot_nm": float(max(0, np.max(np.sign(target_nm) * measured) - abs(target_nm))),
        "steady_start_s": steady_start_s,
        "steady_rmse_nm": float(np.sqrt(integral_mean(error[retained] ** 2, time_s[retained]))),
        "steady_maximum_absolute_error_nm": float(np.max(np.abs(error[retained]))),
        "maximum_absolute_error_including_transition_nm": float(np.max(np.abs(error))),
        "shutdown": shutdown,
    }
    (directory / "step_analysis.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    figure, axes = plt.subplots(2, 1, figsize=(10, 6), sharex=True)
    axes[0].axhline(target_nm, linestyle="--", color="tab:blue", label="Confirmed step target")
    axes[0].plot(time_s, measured, label="Load feedback")
    axes[0].set_ylabel("Torque (Nm)")
    axes[0].legend()
    axes[0].set_title(f"Step {target_nm:g} Nm | steady peak error {report['steady_maximum_absolute_error_nm']:.4f} Nm")
    axes[1].plot(time_s, error)
    axes[1].axhspan(-.1, .1, color="green", alpha=.2)
    axes[1].set_ylabel("Error (Nm)")
    axes[1].set_xlabel("Device time from confirmed target (s)")
    for axis in axes:
        axis.axvspan(0, steady_start_s, color="grey", alpha=.12)
        axis.grid(alpha=.25)
    figure.tight_layout()
    figure.savefig(directory / "step_tracking.png", dpi=150)
    plt.close(figure)
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directories", type=Path, nargs="+")
    parser.add_argument("--steady-start-s", type=float, default=2.0)
    args = parser.parse_args()
    for directory in args.directories:
        print(json.dumps(analyze(directory, args.steady_start_s), indent=2))
