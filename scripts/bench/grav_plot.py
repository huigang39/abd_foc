import argparse
import csv
import math
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt


def plot_comp(path: Path, out: Path):
    rows = list(csv.DictReader(path.open(encoding="utf-8")))
    t = np.array([float(r["host_s"]) for r in rows])
    pos = np.degrees(np.array([float(r["position_rad"]) for r in rows]))
    tgt = np.array([float(r["target_nm"]) for r in rows])
    load = np.array([float(r["load_nm"]) for r in rows])
    iq = np.array([float(r["iq_a"]) for r in rows])
    spd = np.array([float(r["speed_rad_s"]) for r in rows])

    plt.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "DejaVu Sans"]
    plt.rcParams["axes.unicode_minus"] = False
    fig, axes = plt.subplots(3, 1, figsize=(10, 7.5), sharex=True)

    axes[0].plot(t, tgt, label="Gravity Comp Target τ_cmd (Nm)", lw=1.6)
    axes[0].plot(t, load, label="Measured Load Torque τ_load (Nm)", lw=1.2, alpha=0.85)
    axes[0].set_ylabel("Torque (Nm)")
    axes[0].set_title("NEO_75H_LD Pendulum Gravity Compensation (CST Torque Closed-Loop)")
    axes[0].grid(True, alpha=0.3)
    axes[0].legend()

    axes[1].plot(t, pos, label="Pendulum Angle (deg)", color="tab:green", lw=1.5)
    axes[1].set_ylabel("Angle (deg)")
    axes[1].grid(True, alpha=0.3)
    axes[1].legend()

    axes[2].plot(t, iq, label="Motor Iq (A)", color="tab:orange", lw=1.2)
    axes[2].set_ylabel("Iq (A)")
    axes[2].set_xlabel("Time (s)")
    axes[2].grid(True, alpha=0.3)
    axes[2].legend()

    plt.tight_layout()
    out.parent.mkdir(parents=True, exist_ok=True)
    plt.savefig(out, dpi=150)
    print("Saved gravity comp plot to", out)


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("csv_path", type=Path)
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    plot_comp(args.csv_path, args.out)
