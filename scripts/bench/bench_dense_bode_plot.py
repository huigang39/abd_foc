import json
import math
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

BENCH = Path("project/NEO_75H_LD/bench")
OUT = BENCH / "report_dense_bode_20261208"
OUT.mkdir(parents=True, exist_ok=True)

FREQS_17 = [1, 2, 3, 5, 7, 10, 12, 15, 18, 20, 25, 30, 35, 40, 45, 50, 60]
CURVES = [
    ("dense_b0_a1", FREQS_17, "0 ± 1 Nm (Zero-bias, Kt=3.2, Kv=48)", "tab:gray", "--", "o"),
    ("dense_b0_a5", FREQS_17, "0 ± 5 Nm (Zero-bias, Kt=3.2, Kv=48)", "tab:red", "--", "x"),
    ("dense_b10_a5", FREQS_17, "10 ± 5 Nm (Biased, Kt=3.2, Kv=48)", "tab:orange", ":", "^"),
    ("dense_damped_b10_a5", FREQS_17, "10 ± 5 Nm (Biased Damped, Kt=2.4, Kv=65)", "tab:blue", "-", "s"),
    ("dense_damped_b20_a10", FREQS_17, "20 ± 10 Nm (Biased Damped, Kt=2.4, Kv=65)", "tab:green", "-", "D"),
    ("dense_damped_b35_a8", FREQS_17[:15], "35 ± 8 Nm (High-Preload, Kt=2.4, Kv=65)", "tab:purple", "-", "v"),
]


def load_curve(prefix, freqs):
    pts = []
    for hz in freqs:
        d = BENCH / f"{prefix}_f{hz}_20261208"
        sa = json.loads((d / "sine_analysis.json").read_text(encoding="utf-8"))
        hw = json.loads((d / "hw_summary.json").read_text(encoding="utf-8"))
        st = sa["settled_cycles"]
        amp = float(st["amplitude_ratio"])
        pts.append({
            "hz": hz,
            "amp_ratio": amp,
            "gain_db": 20.0 * math.log10(max(amp, 1e-9)),
            "phase_lag_deg": float(st["phase_lag_deg"]),
            "rmse_nm": float(st["rmse_nm"]),
            "max_err_nm": float(st["maximum_absolute_error_nm"]),
            "nonsin_rms_nm": float(st["feedback_nonsinusoidal_rms_nm"]),
            "iq_max_a": float(hw["iq_abs_max_a"]),
            "phase_max_a": hw.get("phase_a_abs_max_a", []),
            "bus_v_min": float(hw["bus_v_min"]),
            "bus_v_max": float(hw["bus_v_max"]),
        })
    # Unwrap phase lag monotonically
    raw_rad = np.deg2rad([p["phase_lag_deg"] for p in pts])
    unwrapped_deg = np.rad2deg(np.unwrap(raw_rad))
    for p, ph in zip(pts, unwrapped_deg):
        p["phase_unwrapped_deg"] = float(ph)
    return pts


def find_bw(pts, level_db=-3.0):
    for a, b in zip(pts[:-1], pts[1:]):
        if a["gain_db"] >= level_db and b["gain_db"] < level_db:
            frac = (level_db - a["gain_db"]) / (b["gain_db"] - a["gain_db"])
            return float(math.exp(math.log(a["hz"]) + frac * math.log(b["hz"] / a["hz"])))
    return None


def main():
    summary = {}
    fig, axes = plt.subplots(4, 1, figsize=(12, 14), sharex=True)

    for prefix, freqs, label, color, ls, marker in CURVES:
        pts = load_curve(prefix, freqs)
        hz = [p["hz"] for p in pts]
        db = [p["gain_db"] for p in pts]
        ph = [p["phase_unwrapped_deg"] for p in pts]
        iq = [p["iq_max_a"] for p in pts]
        vmin = [p["bus_v_min"] for p in pts]
        bw = find_bw(pts, -3.0)
        bw_str = f"{bw:.1f} Hz" if bw else f">{hz[-1]} Hz"
        full_label = f"{label}  [BW(-3dB): {bw_str}]"

        axes[0].semilogx(hz, db, linestyle=ls, marker=marker, markersize=5, color=color, linewidth=1.6, label=full_label)
        axes[1].semilogx(hz, ph, linestyle=ls, marker=marker, markersize=5, color=color, linewidth=1.5)
        axes[2].semilogx(hz, iq, linestyle=ls, marker=marker, markersize=5, color=color, linewidth=1.5)
        axes[3].semilogx(hz, vmin, linestyle=ls, marker=marker, markersize=4, color=color, linewidth=1.3)

        summary[prefix] = {
            "label": label,
            "bw_minus_3db_hz": bw,
            "max_freq_tested_hz": hz[-1],
            "peak_gain_db": max(db),
            "peak_gain_hz": hz[int(np.argmax(db))],
            "gain_at_50hz_db": next((p["gain_db"] for p in pts if p["hz"] == 50), None),
            "iq_max_overall_a": max(iq),
            "bus_v_min_overall": min(vmin),
            "points": pts,
        }

    axes[0].axhline(0.0, color="black", linewidth=0.8, alpha=0.5)
    axes[0].axhline(-3.0, color="red", linestyle="--", linewidth=1.0, alpha=0.7, label="-3 dB Bandwidth Line")
    axes[0].axhline(3.0, color="gray", linestyle=":", linewidth=0.9, alpha=0.6)
    axes[0].set_ylabel("Magnitude (dB)")
    axes[0].set_title("NEO_75H_LD Dense Closed-Loop Torque Bode Plot (1–60 Hz): Zero-Bias vs Biased Preload & Damping Tuning")
    axes[0].legend(loc="lower left", fontsize=8)
    axes[0].grid(True, which="both", alpha=0.3)

    axes[1].axhline(90.0, color="gray", linestyle=":", linewidth=0.9, alpha=0.7)
    axes[1].axhline(180.0, color="red", linestyle="--", linewidth=0.9, alpha=0.5)
    axes[1].set_ylabel("Phase Lag (deg)")
    axes[1].grid(True, which="both", alpha=0.3)

    axes[2].set_ylabel("Peak Iq Current (A)")
    axes[2].grid(True, which="both", alpha=0.3)

    axes[3].set_ylabel("Min Bus Voltage (V)")
    axes[3].set_xlabel("Frequency (Hz)")
    axes[3].set_ylim(47.0, 48.2)
    axes[3].set_xticks([1, 2, 3, 5, 7, 10, 15, 20, 30, 40, 50, 60])
    axes[3].get_xaxis().set_major_formatter(matplotlib.ticker.ScalarFormatter())
    axes[3].grid(True, which="both", alpha=0.3)

    fig.tight_layout()
    fig.savefig(OUT / "bode_dense_all.png", dpi=170)
    plt.close(fig)

    (OUT / "dense_bode_summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    for k, v in summary.items():
        bw = f"{v['bw_minus_3db_hz']:.1f} Hz" if v["bw_minus_3db_hz"] else f">{v['max_freq_tested_hz']} Hz"
        g50 = f"{v['gain_at_50hz_db']:+.2f} dB" if v["gain_at_50hz_db"] is not None else "N/A"
        print(f"{k:22s} | BW(-3dB)={bw:8s} | peak={v['peak_gain_db']:+5.2f}dB@{v['peak_gain_hz']:2d}Hz | 50Hz={g50:9s} | iq_max={v['iq_max_overall_a']:5.2f}A | bus_min={v['bus_v_min_overall']:.2f}V")


if __name__ == "__main__":
    main()
