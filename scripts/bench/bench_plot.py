import argparse
import csv
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("directories", type=Path, nargs="+")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    figure, axes = plt.subplots(3, 1, figsize=(11, 9), sharex=True)
    for directory in args.directories:
        with (directory / "samples.csv").open(encoding="utf-8") as file:
            rows = list(csv.DictReader(file))
        pulses = [row for row in rows if row["phase"] == "pulse"]
        if not pulses:
            continue
        origin = float(pulses[0]["host_s"])
        rows = pulses
        time_s = [float(row["host_s"]) - origin for row in rows]
        command = [float(row["command_nm"]) for row in rows]
        measured = [float(row["load_nm"]) for row in rows]
        line, = axes[0].plot(time_s, measured, label=directory.name)
        axes[0].plot(time_s, command, "--", color=line.get_color(), alpha=.55)
        axes[1].plot(time_s, [target - actual for target, actual in zip(command, measured)], color=line.get_color())
        axes[2].plot(time_s, [float(row["speed_rad_s"]) for row in rows], color=line.get_color())
    axes[0].set_ylabel("Torque (Nm)")
    axes[0].set_title("Enabled test interval: load torque (solid) and command (dashed)")
    axes[0].legend(fontsize=8)
    axes[1].set_ylabel("Tracking error (Nm)")
    axes[1].axhspan(-.1, .1, color="green", alpha=.15)
    axes[2].set_ylabel("Output speed (rad/s)")
    axes[2].set_xlabel("Time from pulse start (s)")
    for axis in axes:
        axis.grid(alpha=.3)
    figure.tight_layout()
    figure.savefig(args.output, dpi=160)


if __name__ == "__main__":
    main()
