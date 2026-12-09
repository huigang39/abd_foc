import argparse
import csv
import json
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np


def plot_run(directory: Path, output: Path | None = None):
    samples_path = directory / "samples.csv"
    if not samples_path.exists():
        samples_path = directory / "commission.csv"
    if not samples_path.exists():
        raise FileNotFoundError(f"No samples.csv or commission.csv in {directory}")

    rows = list(csv.DictReader(samples_path.open(encoding="utf-8")))
    if not rows:
        raise ValueError(f"Empty CSV in {directory}")

    watches = []
    if (directory / "watches.json").exists():
        watches = [w["name"] for w in json.loads((directory / "watches.json").read_text(encoding="utf-8"))]

    # Use device_us if monotonic, else host_s
    t = np.array([float(r["host_s"]) for r in rows])
    t = t - t[0]

    load = np.array([float(r.get("load_nm", "nan")) for r in rows])
    cmd = np.array([float(r["command_nm"]) for r in rows]) if "command_nm" in rows[0] else np.full(len(rows), np.nan)
    iq = np.array([float(r.get("iq_a", "nan")) for r in rows])
    bus_v = np.array([float(r.get("bus_v", "nan")) for r in rows])
    speed = np.array([float(r.get("speed_rad_s", "nan")) for r in rows])

    # Parse watch_values for 3-phase currents (drive.sample.phase_a[0..2]) and id_a
    watch_cols = {}
    if watches and "watch_values" in rows[0]:
        parsed = []
        for r in rows:
            raw = r.get("watch_values", "")
            if raw:
                vals = [float(x) for x in raw.split("|")]
                if len(vals) == len(watches):
                    parsed.append(vals)
                    continue
            parsed.append([np.nan] * len(watches))
        arr = np.array(parsed)
        for idx, name in enumerate(watches):
            watch_cols[name] = arr[:, idx]

    fig, axes = plt.subplots(4, 1, figsize=(12, 11), sharex=True)

    # 1. Torque tracking
    if not np.all(np.isnan(cmd)):
        axes[0].plot(t, cmd, "--", label="Command (Nm)", linewidth=1.2)
    axes[0].plot(t, load, label="Load Torque (Nm)", linewidth=1.0)
    axes[0].set_ylabel("Torque (Nm)")
    axes[0].set_title(f"{directory.name} — Torque, Error, 3-Phase Currents & Bus Voltage")
    axes[0].legend(loc="upper right", fontsize=8)
    axes[0].grid(alpha=0.3)

    # 2. Tracking error or speed
    if not np.all(np.isnan(cmd)):
        err = load - cmd
        axes[1].plot(t, err, label="Error (load - cmd, Nm)", color="tab:red", linewidth=0.9)
        axes[1].axhspan(-0.1, 0.1, color="green", alpha=0.12, label="±0.1 Nm band")
        axes[1].set_ylabel("Error (Nm)")
    else:
        axes[1].plot(t, speed, label="Speed (rad/s)", color="tab:purple", linewidth=1.0)
        axes[1].set_ylabel("Speed (rad/s)")
    axes[1].legend(loc="upper right", fontsize=8)
    axes[1].grid(alpha=0.3)

    # 3. 3-phase currents & iq/id
    has_phase = all(f"drive.sample.phase_a[{i}]" in watch_cols for i in range(3))
    if has_phase:
        axes[2].plot(t, watch_cols["drive.sample.phase_a[0]"], label="Ia (A)", alpha=0.85, linewidth=0.8)
        axes[2].plot(t, watch_cols["drive.sample.phase_a[1]"], label="Ib (A)", alpha=0.85, linewidth=0.8)
        axes[2].plot(t, watch_cols["drive.sample.phase_a[2]"], label="Ic (A)", alpha=0.85, linewidth=0.8)
    axes[2].plot(t, iq, label="Iq (A)", color="black", linewidth=1.1)
    if "drive.sample.output.id_a" in watch_cols:
        axes[2].plot(t, watch_cols["drive.sample.output.id_a"], "--", label="Id (A)", color="gray", linewidth=0.9)
    axes[2].set_ylabel("Current (A)")
    axes[2].legend(loc="upper right", fontsize=8, ncol=3)
    axes[2].grid(alpha=0.3)

    # 4. Bus voltage
    axes[3].plot(t, bus_v, label=f"Bus V (min={np.nanmin(bus_v):.2f}V, max={np.nanmax(bus_v):.2f}V)", color="tab:orange", linewidth=1.0)
    axes[3].set_ylabel("Bus Voltage (V)")
    axes[3].set_xlabel("Time (s)")
    axes[3].legend(loc="upper right", fontsize=8)
    axes[3].grid(alpha=0.3)

    fig.tight_layout()
    out_path = output or (directory / "hw_waveform.png")
    fig.savefig(out_path, dpi=160)
    plt.close(fig)

    summary = {
        "run": directory.name,
        "samples": len(rows),
        "duration_s": float(t[-1]) if len(t) > 1 else 0.0,
        "bus_v_min": float(np.nanmin(bus_v)),
        "bus_v_max": float(np.nanmax(bus_v)),
        "iq_abs_max_a": float(np.nanmax(np.abs(iq))),
        "load_abs_max_nm": float(np.nanmax(np.abs(load))),
    }
    if has_phase:
        summary["phase_a_abs_max_a"] = [
            float(np.nanmax(np.abs(watch_cols[f"drive.sample.phase_a[{i}]"])))
            for i in range(3)
        ]
    (directory / "hw_summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    return summary


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directories", nargs="+", type=Path)
    args = parser.parse_args()
    for d in args.directories:
        s = plot_run(d)
        print(json.dumps(s))


if __name__ == "__main__":
    main()
