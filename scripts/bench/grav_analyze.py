import argparse
import csv
import json
import math
from pathlib import Path
import numpy as np


def fit_gravity_id(path: Path):
    rows = list(csv.DictReader(path.open(encoding="utf-8")))
    # Use only the stationary 'hold' phase (discard first 0.5 s of each hold segment)
    pts_theta, pts_tau = [], []
    seg_t, seg_th, seg_tau = [], [], []
    for r in rows:
        if r["phase"] == "hold":
            seg_t.append(float(r["host_s"]))
            seg_th.append(float(r["position_rad"]))
            seg_tau.append(float(r["load_nm"]))
        else:
            if len(seg_t) > 20:
                t0 = seg_t[0]
                m = np.array(seg_t) >= t0 + 0.5
                if np.sum(m) >= 10:
                    pts_theta.append(float(np.median(np.array(seg_th)[m])))
                    pts_tau.append(float(np.median(np.array(seg_tau)[m])))
            seg_t, seg_th, seg_tau = [], [], []
    if len(seg_t) > 20:
        t0 = seg_t[0]
        m = np.array(seg_t) >= t0 + 0.5
        if np.sum(m) >= 10:
            pts_theta.append(float(np.median(np.array(seg_th)[m])))
            pts_tau.append(float(np.median(np.array(seg_tau)[m])))

    th = np.array(pts_theta)
    tau = np.array(pts_tau)
    X = np.column_stack([np.sin(th), np.cos(th), np.ones_like(th)])
    coef, _, _, _ = np.linalg.lstsq(X, tau, rcond=None)
    a, b, c = [float(v) for v in coef]
    pred = X @ coef
    resid = tau - pred
    rmse = float(np.sqrt(np.mean(resid**2)))
    amp = float(math.hypot(a, b))
    zero_err_deg = float(math.degrees(math.atan2(b, a))) if amp > 1e-6 else 0.0
    r2 = float(1.0 - np.sum(resid**2) / max(np.sum((tau - np.mean(tau))**2), 1e-12))

    return {
        "file": str(path),
        "hold_points": len(pts_theta),
        "points": [{"theta_rad": round(float(t), 4), "theta_deg": round(math.degrees(float(t)), 2), "load_nm": round(float(y), 4)} for t, y in zip(th, tau)],
        "fit_sin_nm": round(a, 5),
        "fit_cos_nm": round(b, 5),
        "fit_offset_nm": round(c, 5),
        "gravity_amplitude_nm": round(amp, 4),
        "zero_angle_offset_deg": round(zero_err_deg, 2),
        "fit_rmse_nm": round(rmse, 4),
        "r2": round(r2, 5),
    }


def analyze_gravity_comp(path: Path):
    rows = list(csv.DictReader(path.open(encoding="utf-8")))
    active = [r for r in rows if r["phase"] == "active"]
    t = np.array([float(r["host_s"]) for r in active])
    pos = np.array([float(r["position_rad"]) for r in active])
    spd = np.array([float(r["speed_rad_s"]) for r in active])
    tgt = np.array([float(r["target_nm"]) for r in active])
    cmd = np.array([float(r["command_nm"]) for r in active])
    load = np.array([float(r["load_nm"]) for r in active])
    iq = np.array([float(r["iq_a"]) for r in active])
    err = load - tgt
    return {
        "file": str(path),
        "active_samples": len(active),
        "duration_s": round(float(t[-1] - t[0]), 2) if len(t) > 1 else 0.0,
        "pos_min_deg": round(math.degrees(float(np.min(pos))), 2),
        "pos_max_deg": round(math.degrees(float(np.max(pos))), 2),
        "max_speed_rad_s": round(float(np.max(np.abs(spd))), 3),
        "target_nm_range": [round(float(np.min(tgt)), 3), round(float(np.max(tgt)), 3)],
        "load_nm_range": [round(float(np.min(load)), 3), round(float(np.max(load)), 3)],
        "tracking_rmse_nm": round(float(np.sqrt(np.mean(err**2))), 4),
        "tracking_max_err_nm": round(float(np.max(np.abs(err))), 4),
        "peak_iq_a": round(float(np.max(np.abs(iq))), 3),
    }


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("mode", choices=("id", "comp"))
    ap.add_argument("csv_path", type=Path)
    args = ap.parse_args()
    out = fit_gravity_id(args.csv_path) if args.mode == "id" else analyze_gravity_comp(args.csv_path)
    print(json.dumps(out, indent=2, ensure_ascii=False))
