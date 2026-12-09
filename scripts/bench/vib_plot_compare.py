import argparse
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
from vib_analyze import load_csv, find_taps, analyze_file


def extract_best_tap(path: Path, pre_s=0.05, post_s=0.8):
    t, load, iq, opos, mpos, spd = load_csv(path)
    dt = float(np.median(np.diff(t)))
    fs = 1.0 / dt
    taps = find_taps(t, load)
    if not taps:
        raise RuntimeError(f"No taps found in {path}")
    # Pick the tap with largest peak
    best = None
    for tt in taps:
        m = (t >= tt - pre_s) & (t <= tt + post_s)
        ts, ys, iqs, os_ = t[m], load[m].copy(), iq[m].copy(), opos[m].copy()
        tail = max(10, int(0.15 * fs))
        ys -= float(np.median(ys[-tail:]))
        os_ -= float(np.median(os_[-tail:]))
        pk = int(np.argmax(np.abs(ys[: int(0.2 * fs)])))
        amp = float(np.abs(ys[pk]))
        if best is None or amp > best[0]:
            best = (amp, ts - ts[pk], ys, iqs, os_ * 1000.0, fs)
    return best


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--off", type=Path, required=True)
    ap.add_argument("--on", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--label-off", default="Baseline (OFF)")
    ap.add_argument("--label-on", default="Active Damping (ON)")
    args = ap.parse_args()

    res_off = analyze_file(args.off)
    res_on = analyze_file(args.on)
    _, t0, y0, iq0, o0, fs0 = extract_best_tap(args.off)
    _, t1, y1, iq1, o1, fs1 = extract_best_tap(args.on)

    plt.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "DejaVu Sans"]
    plt.rcParams["axes.unicode_minus"] = False

    fig, axes = plt.subplots(3, 1, figsize=(10, 8), sharex=False)
    # 1. Load torque time-domain
    axes[0].plot(t0 * 1000, y0, label=f"{args.label_off} (ts10%={res_off['summary'].get('median_ts10_s','?')}s)", alpha=0.85, lw=1.4)
    axes[0].plot(t1 * 1000, y1, label=f"{args.label_on} (ts10%={res_on['summary'].get('median_ts10_s','?')}s)", alpha=0.9, lw=1.6)
    axes[0].set_xlim(-30, 650)
    axes[0].set_ylabel("Load Torque Δτ (Nm)")
    axes[0].set_title("Pendulum Tap Response — Vibration Suppression A/B Comparison")
    axes[0].grid(True, alpha=0.3)
    axes[0].legend()

    # 2. Motor current Iq
    axes[1].plot(t0 * 1000, iq0, label=args.label_off, alpha=0.8, lw=1.2)
    axes[1].plot(t1 * 1000, iq1, label=args.label_on, alpha=0.9, lw=1.4)
    axes[1].set_xlim(-30, 650)
    axes[1].set_xlabel("Time after tap peak (ms)")
    axes[1].set_ylabel("Motor Current Iq (A)")
    axes[1].grid(True, alpha=0.3)
    axes[1].legend()

    # 3. FFT Spectrum (post-tap 0..0.7s)
    for tt, yy, fs, lbl in [(t0, y0, fs0, args.label_off), (t1, y1, fs1, args.label_on)]:
        m = (tt >= 0.0) & (tt <= 0.7)
        tu = np.linspace(0, 0.7, int(0.7 * fs))
        yu = np.interp(tu, tt[m], yy[m])
        yu -= np.mean(yu)
        spec = np.abs(np.fft.rfft(yu * np.hanning(len(yu)))) * 2.0 / len(yu)
        freqs = np.fft.rfftfreq(len(yu), 1.0 / fs)
        axes[2].plot(freqs, spec, label=lbl, lw=1.5)
    axes[2].set_xlim(0, 120)
    axes[2].set_xlabel("Frequency (Hz)")
    axes[2].set_ylabel("Torque FFT Amplitude (Nm)")
    axes[2].grid(True, alpha=0.3)
    axes[2].legend()

    plt.tight_layout()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    plt.savefig(args.out, dpi=150)
    print("Saved plot to", args.out)


if __name__ == "__main__":
    main()
