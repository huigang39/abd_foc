import argparse
import csv
import json
import math
from pathlib import Path
import numpy as np


def load_csv(path: Path):
    rows = list(csv.DictReader(path.open(encoding="utf-8")))
    t = np.array([float(r["host_s"]) for r in rows], dtype=float)
    load = np.array([float(r["load_nm"]) for r in rows], dtype=float)
    iq = np.array([float(r["iq_a"]) for r in rows], dtype=float)
    opos = np.array([float(r["output_position_rad"]) for r in rows], dtype=float)
    mpos = np.array([float(r["motor_position_rad"]) for r in rows], dtype=float)
    spd = np.array([float(r["speed_rad_s"]) for r in rows], dtype=float)
    return t, load, iq, opos, mpos, spd


def find_taps(t, load, min_peak_nm=0.4, min_gap_s=1.2):
    # High-pass quick envelope to find tap impulses regardless of slow DC shift
    dt = float(np.median(np.diff(t)))
    fs = 1.0 / dt
    win = max(5, int(0.15 * fs))
    # local median baseline
    taps = []
    # Find peaks above threshold separated by min_gap_s
    # Remove simple moving average (0.2 s)
    kernel = np.ones(win) / win
    hp = load - np.convolve(load, kernel, mode="same")
    hp[:win] = 0.0
    hp[-win:] = 0.0
    mag = np.abs(hp)
    while True:
        idx = int(np.argmax(mag))
        if mag[idx] < min_peak_nm:
            break
        taps.append(float(t[idx]))
        # Mask +/- min_gap_s around this tap
        mag[np.abs(t - t[idx]) < min_gap_s] = 0.0
    taps.sort()
    return taps


def analyze_single_tap(t, load, iq, opos, t_tap, post_s=1.2):
    dt = float(np.median(np.diff(t)))
    fs = 1.0 / dt
    m = (t >= t_tap - 0.1) & (t <= t_tap + post_s)
    ts = t[m]
    ys = load[m].copy()
    os_ = opos[m].copy()
    iqs = iq[m].copy()
    if len(ts) < 20:
        return None
    # Steady baseline from last 0.2 s of this tap window
    tail = max(10, int(0.2 * fs))
    ys -= float(np.median(ys[-tail:]))
    os_ -= float(np.median(os_[-tail:]))

    pk = int(np.argmax(np.abs(ys[: int(0.25 * fs)])))
    tp = float(ts[pk])
    amp = float(np.abs(ys[pk]))
    seg_t = ts[pk:] - tp
    seg_y = ys[pk:]
    seg_o = os_[pk:]
    seg_iq = iqs[pk:]

    n_u = max(64, int(round(seg_t[-1] * fs)))
    tu = np.linspace(0.0, seg_t[-1], n_u)
    yu = np.interp(tu, seg_t, seg_y)
    yu -= np.mean(yu)
    spec = np.abs(np.fft.rfft(yu * np.hanning(len(yu))))
    freqs = np.fft.rfftfreq(len(yu), d=1.0 / fs)
    mask = (freqs >= 2.0) & (freqs <= 150.0)
    f_dom = float(freqs[mask][int(np.argmax(spec[mask]))])

    ab10 = np.where(np.abs(seg_y) > 0.10 * amp)[0]
    ts10 = float(seg_t[ab10[-1]]) if len(ab10) else 0.0
    ab05 = np.where(np.abs(seg_y) > 0.05 * amp)[0]
    ts05 = float(seg_t[ab05[-1]]) if len(ab05) else 0.0

    # Energy (RMS over first 0.5 s normalized by peak)
    n_05 = min(len(seg_y), max(5, int(0.5 * fs)))
    rms_05 = float(np.sqrt(np.mean(seg_y[:n_05] ** 2)))
    norm_rms_05 = rms_05 / max(amp, 1e-6)
    zeta = float(math.log(10.0) / (2.0 * math.pi * f_dom * max(ts10, 0.01)))

    return {
        "t_peak_s": round(tp, 3),
        "peak_load_nm": round(amp, 3),
        "peak_opos_mrad": round(float(np.max(np.abs(seg_o)) * 1000.0), 3),
        "peak_iq_a": round(float(np.max(np.abs(seg_iq))), 3),
        "f_dom_hz": round(f_dom, 2),
        "ts10_s": round(ts10, 3),
        "ts5_s": round(ts05, 3),
        "est_zeta": round(zeta, 4),
        "norm_rms_0p5s": round(norm_rms_05, 4),
    }


def analyze_file(path: Path, min_peak_nm=0.4):
    t, load, iq, opos, mpos, spd = load_csv(path)
    dt = float(np.median(np.diff(t)))
    fs = 1.0 / dt
    tap_times = find_taps(t, load, min_peak_nm=min_peak_nm)
    taps = []
    for tt in tap_times:
        res = analyze_single_tap(t, load, iq, opos, tt)
        if res:
            taps.append(res)
    summary = {}
    if taps:
        summary = {
            "tap_count": len(taps),
            "median_f_dom_hz": round(float(np.median([x["f_dom_hz"] for x in taps])), 2),
            "median_ts10_s": round(float(np.median([x["ts10_s"] for x in taps])), 3),
            "median_ts5_s": round(float(np.median([x["ts5_s"] for x in taps])), 3),
            "median_zeta": round(float(np.median([x["est_zeta"] for x in taps])), 4),
            "median_norm_rms_0p5s": round(float(np.median([x["norm_rms_0p5s"] for x in taps])), 4),
        }
    return {
        "file": str(path),
        "samples": int(len(t)),
        "fs_hz": round(fs, 1),
        "summary": summary,
        "taps": taps,
    }


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("csv_path", type=Path)
    ap.add_argument("--min-peak", type=float, default=0.4)
    args = ap.parse_args()
    print(json.dumps(analyze_file(args.csv_path, args.min_peak), indent=2, ensure_ascii=False))
