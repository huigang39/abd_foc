#!/usr/bin/env python3
"""Compare internal torque sensor & closed-loop tracking against external bench torque transducer."""

from __future__ import annotations

import csv
import json
import math
import os
import re
import zipfile
import xml.etree.ElementTree as ET
from datetime import datetime, timedelta
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

plt.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "DejaVu Sans"]
plt.rcParams["axes.unicode_minus"] = False

REPO_ROOT = Path(__file__).resolve().parents[1]
XLSX_PATH = Path(
    r"C:\Users\huigang39\.gemini\antigravity\brain\63b6e01d-aef2-4dc0-ab1a-72d3116e3ee7\.user_uploaded\media_1796709107980_3fa43f69.xlsx"
)
RUN_DIR = REPO_ROOT / "project" / "NEO_75H_LD" / "bench" / "ext_ref_sine_a50_f005_60nm_final_20261208"
REPORT_DIR = REPO_ROOT / "project" / "NEO_75H_LD" / "bench" / "final_report_20261208"
OUT_CSV_DIR = REPORT_DIR / "4_力矩闭环" / "csv_外置力传对比"
OUT_PNG = REPORT_DIR / "4_力矩闭环" / "外置台架力矩传感器精度对比图.png"

CURRENT_SENSOR_GAIN = -1.1939
FULL_SCALE_HALF = 50.0   # ±50 Nm rated test amplitude
FULL_SCALE_SPAN = 100.0  # 100 Nm peak-to-peak span


def parse_xlsx_sheet1(xlsx_path: Path) -> tuple[list[str], list[list[str]]]:
    ns = {"a": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
    with zipfile.ZipFile(xlsx_path, "r") as z:
        sst: list[str] = []
        if "xl/sharedStrings.xml" in z.namelist():
            root = ET.fromstring(z.read("xl/sharedStrings.xml"))
            for si in root.findall("a:si", ns):
                sst.append("".join(t.text or "" for t in si.findall(".//a:t", ns)))

        def col_idx(ref: str) -> int:
            m = re.match(r"([A-Z]+)", ref)
            idx = 0
            for ch in m.group(1):
                idx = idx * 26 + (ord(ch) - ord("A") + 1)
            return idx - 1

        ws = ET.fromstring(z.read("xl/worksheets/sheet1.xml"))
        rows: list[list[str]] = []
        for r in ws.findall(".//a:sheetData/a:row", ns):
            cells: dict[int, str] = {}
            for c in r.findall("a:c", ns):
                ci = col_idx(c.attrib["r"])
                t = c.attrib.get("t")
                v = c.find("a:v", ns)
                if v is None:
                    is_el = c.find("a:is", ns)
                    val = "".join(x.text or "" for x in is_el.findall(".//a:t", ns)) if is_el is not None else ""
                elif t == "s":
                    val = sst[int(v.text)]
                else:
                    val = v.text or ""
                cells[ci] = val
            maxc = max(cells) + 1 if cells else 0
            rows.append([cells.get(i, "") for i in range(maxc)])
    return rows[0], rows[1:]


def calc_err_stats(err: np.ndarray) -> dict[str, float]:
    abs_e = np.abs(err)
    rmse = float(np.sqrt(np.mean(err ** 2)))
    mae = float(np.mean(abs_e))
    p95 = float(np.percentile(abs_e, 95))
    max_abs = float(np.max(abs_e))
    return {
        "mean_nm": float(np.mean(err)),
        "std_nm": float(np.std(err)),
        "rmse_nm": rmse,
        "mae_nm": mae,
        "p95_abs_nm": p95,
        "max_abs_nm": max_abs,
        "rmse_pct_50nm": rmse / FULL_SCALE_HALF * 100.0,
        "max_pct_50nm": max_abs / FULL_SCALE_HALF * 100.0,
        "rmse_pct_100nm_span": rmse / FULL_SCALE_SPAN * 100.0,
        "max_pct_100nm_span": max_abs / FULL_SCALE_SPAN * 100.0,
    }


def main() -> None:
    hdr, raw_ext_rows = parse_xlsx_sheet1(XLSX_PATH)
    # Keep only the initial monotonically increasing timestamp prefix (bench logger overwrites top of previous xlsx)
    ext_rows: list[list[str]] = []
    prev_dt: datetime | None = None
    for row in raw_ext_rows:
        if not row or not row[0]:
            break
        cur_dt = datetime.strptime(row[0], "%Y-%m-%d %H:%M:%S.%f")
        if prev_dt is not None and cur_dt <= prev_dt:
            break
        ext_rows.append(row)
        prev_dt = cur_dt
    stale_rows_dropped = len(raw_ext_rows) - len(ext_rows)
    assert len(ext_rows) > 500, f"Unexpected external rows: {len(ext_rows)}"

    # Export clean external CSV
    ext_csv_path = RUN_DIR / "external_bench_sensor.csv"
    with open(ext_csv_path, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.writer(f)
        w.writerow(hdr)
        w.writerows(ext_rows)

    t0 = datetime.strptime(ext_rows[0][0], "%Y-%m-%d %H:%M:%S.%f")
    ext_wall = [r[0] for r in ext_rows]
    ext_t = np.array([(datetime.strptime(r[0], "%Y-%m-%d %H:%M:%S.%f") - t0).total_seconds() for r in ext_rows])
    ext_raw_inst = np.array([float(r[4]) for r in ext_rows])   # 负载瞬态扭矩
    ext_raw_filt = np.array([float(r[5]) for r in ext_rows])   # 负载扭矩 (0.5s filtered)
    ext_tau = -ext_raw_inst                                     # Sign-aligned with internal load_nm
    ext_ang = np.array([float(r[14]) for r in ext_rows])       # 负载高分编码器角度 (deg)
    ext_sup_v = np.array([float(r[21]) for r in ext_rows])     # 供电电压 (V)
    ext_sup_i = np.array([float(r[22]) for r in ext_rows])     # 供电电流 (A)

    # Load internal samples.csv
    int_t, int_phase, int_cmd, int_load, int_em, int_iq, int_vbus, int_pos = [], [], [], [], [], [], [], []
    with open(RUN_DIR / "samples.csv", "r", encoding="utf-8") as f:
        for row in csv.DictReader(f):
            int_t.append(float(row["host_s"]))
            int_phase.append(row["phase"])
            int_cmd.append(float(row["command_nm"]))
            int_load.append(float(row["load_nm"]))
            int_em.append(float(row["electromagnetic_nm"]))
            int_iq.append(float(row["iq_a"]))
            int_vbus.append(float(row["bus_v"]))
            int_pos.append(float(row["output_position_rad"]))

    int_t = np.array(int_t)
    int_phase_arr = np.array(int_phase)
    int_cmd = np.array(int_cmd)
    int_load = np.array(int_load)
    int_em = np.array(int_em)
    int_iq = np.array(int_iq)
    int_vbus = np.array(int_vbus)
    int_pos = np.array(int_pos)

    sine_mask = int_phase_arr == "sine"
    t_sine_start = float(int_t[sine_mask][0])
    t_sine_end = float(int_t[sine_mask][-1])

    # High-precision time alignment:
    # Step 1 (coarse): minimize raw RMSE(yi - ye) so flat idle regions can never spoof linear-fit RMSE
    def raw_rmse_at_offset(off: float) -> float:
        t_al = ext_t - off
        m = (t_al >= t_sine_start) & (t_al <= t_sine_end)
        if np.sum(m) < 200:
            return 1e9
        yi = np.interp(t_al[m], int_t, int_load)
        ye = ext_tau[m]
        return float(np.sqrt(np.mean((yi - ye) ** 2)))

    # Step 2 (fine): minimize post-linear-fit RMSE around best_coarse (ensuring k > 0.5)
    def fit_at_offset(off: float) -> tuple[float, float, float]:
        t_al = ext_t - off
        m = (t_al >= t_sine_start) & (t_al <= t_sine_end)
        if np.sum(m) < 200:
            return 1e9, 1.0, 0.0
        yi = np.interp(t_al[m], int_t, int_load)
        ye = ext_tau[m]
        k, b = np.polyfit(yi, ye, 1)
        if k < 0.5:
            return 1e9, float(k), float(b)
        res = ye - (k * yi + b)
        return float(np.sqrt(np.mean(res ** 2))), float(k), float(b)

    coarse_offs = np.linspace(ext_t[0], ext_t[-1] - 40.0, 2000)
    best_coarse = float(min(coarse_offs, key=raw_rmse_at_offset))
    fine_offs = np.linspace(best_coarse - 0.5, best_coarse + 0.5, 4001)
    best_off = float(min(fine_offs, key=lambda o: fit_at_offset(o)[0]))
    _, k_all, b_all = fit_at_offset(best_off)

    t_ext_aligned = ext_t - best_off
    m_active = (t_ext_aligned >= t_sine_start) & (t_ext_aligned <= t_sine_end)
    t_s = t_ext_aligned[m_active] - t_sine_start  # 0..40 s relative to sine start
    yc = np.interp(t_ext_aligned[m_active], int_t, int_cmd)
    yi = np.interp(t_ext_aligned[m_active], int_t, int_load)
    ye = ext_tau[m_active]
    yiq = np.interp(t_ext_aligned[m_active], int_t, int_iq)
    yvbus = np.interp(t_ext_aligned[m_active], int_t, int_vbus)
    yang = ext_ang[m_active]

    # Calibration model: ext ≈ k * int + b  => calibrated_int = k * int + b
    y_cal = k_all * yi + b_all
    res_all = ye - y_cal
    raw_diff_int_minus_ext = yi - ye
    raw_diff_cmd_minus_ext = yc - ye
    # R^2
    ss_res = float(np.sum(res_all ** 2))
    ss_tot = float(np.sum((ye - np.mean(ye)) ** 2))
    r2_all = 1.0 - ss_res / ss_tot

    # Fundamental harmonic fit (0.05 Hz)
    w = 2.0 * math.pi * 0.05
    X = np.column_stack([np.ones_like(t_s), np.sin(w * t_s), np.cos(w * t_s)])
    cc, *_ = np.linalg.lstsq(X, yc, rcond=None)
    ci, *_ = np.linalg.lstsq(X, yi, rcond=None)
    ce, *_ = np.linalg.lstsq(X, ye, rcond=None)
    amp_c = float(math.hypot(cc[1], cc[2]))
    amp_i = float(math.hypot(ci[1], ci[2]))
    amp_e = float(math.hypot(ce[1], ce[2]))
    ph_c = float(math.degrees(math.atan2(cc[2], cc[1])))
    ph_i = float(math.degrees(math.atan2(ci[2], ci[1])))
    ph_e = float(math.degrees(math.atan2(ce[2], ce[1])))

    # Cycle 1 (0..20 s) vs Cycle 2 (20..40 s)
    m_c1 = t_s < 20.0
    m_c2 = t_s >= 20.0
    k_c1, b_c1 = np.polyfit(yi[m_c1], ye[m_c1], 1)
    k_c2, b_c2 = np.polyfit(yi[m_c2], ye[m_c2], 1)
    res_c1 = ye[m_c1] - (k_c1 * yi[m_c1] + b_c1)
    res_c2 = ye[m_c2] - (k_c2 * yi[m_c2] + b_c2)
    res_c2_global = res_all[m_c2]

    # Positive vs negative half-cycle sensitivity (|tau| > 5 Nm)
    m_pos = yi > 5.0
    m_neg = yi < -5.0
    k_pos, b_pos = np.polyfit(yi[m_pos], ye[m_pos], 1)
    k_neg, b_neg = np.polyfit(yi[m_neg], ye[m_neg], 1)

    # Standard transducer metrology decomposition on Cycle 2 (steady-state cyclic loop):
    # Separate ascending (t in [20, 25) U [35, 40]) and descending (t in [25, 35))
    t_c2 = t_s[m_c2] - 20.0
    yi_c2 = yi[m_c2]
    ye_c2 = ye[m_c2]
    # Segment 1: ascending from 0 -> +50 (0..5 s), descending +50 -> -50 (5..15 s), ascending -50 -> 0 (15..20 s)
    idx_peak_pos = int(np.argmax(yi_c2))
    idx_peak_neg = int(np.argmin(yi_c2))
    # Build monotonic ascending branch (-50 -> +50) and descending branch (+50 -> -50)
    # Ascending: [idx_peak_neg .. end] concatenated with [0 .. idx_peak_pos]
    asc_yi = np.concatenate([yi_c2[idx_peak_neg:], yi_c2[: idx_peak_pos + 1]])
    asc_ye = np.concatenate([ye_c2[idx_peak_neg:], ye_c2[: idx_peak_pos + 1]])
    ord_asc = np.argsort(asc_yi)
    asc_yi, asc_ye = asc_yi[ord_asc], asc_ye[ord_asc]

    dsc_yi = yi_c2[idx_peak_pos : idx_peak_neg + 1]
    dsc_ye = ye_c2[idx_peak_pos : idx_peak_neg + 1]
    ord_dsc = np.argsort(dsc_yi)
    dsc_yi, dsc_ye = dsc_yi[ord_dsc], dsc_ye[ord_dsc]

    grid = np.linspace(-48.0, 48.0, 193)  # 0.5 Nm grid
    ye_asc_g = np.interp(grid, asc_yi, asc_ye)
    ye_dsc_g = np.interp(grid, dsc_yi, dsc_ye)
    hyst_curve = ye_asc_g - ye_dsc_g
    mid_curve = 0.5 * (ye_asc_g + ye_dsc_g)
    nonlin_curve = mid_curve - (k_c2 * grid + b_c2)

    max_hyst_nm = float(np.max(np.abs(hyst_curve)))
    rms_hyst_nm = float(np.sqrt(np.mean(hyst_curve ** 2)))
    max_nonlin_nm = float(np.max(np.abs(nonlin_curve)))
    rms_nonlin_nm = float(np.sqrt(np.mean(nonlin_curve ** 2)))

    # Repeatability between Cycle 1 and Cycle 2 (after t=2.5s initial fixture breakaway)
    # Compare descending branch (+48 -> -48) and lower ascending branch (-48 -> 0)
    yi_c1 = yi[m_c1]
    ye_c1 = ye[m_c1]
    i1_p = int(np.argmax(yi_c1))
    i1_n = int(np.argmin(yi_c1))
    d1_yi = yi_c1[i1_p : i1_n + 1]
    d1_ye = ye_c1[i1_p : i1_n + 1]
    od1 = np.argsort(d1_yi)
    ye_d1_g = np.interp(grid, d1_yi[od1], d1_ye[od1])
    rep_dsc = ye_dsc_g - ye_d1_g
    max_rep_nm = float(np.max(np.abs(rep_dsc)))
    rms_rep_nm = float(np.sqrt(np.mean(rep_dsc ** 2)))

    # Pre / Post zero check
    m_pre = (t_ext_aligned >= 0.0) & (t_ext_aligned < t_sine_start)
    m_post = (t_ext_aligned > t_sine_end) & (t_ext_aligned <= float(int_t[-1]))
    pre_int = float(np.mean(int_load[int_phase_arr == "sine_prepare"]))
    pre_ext = float(np.mean(ext_tau[m_pre])) if np.any(m_pre) else float("nan")
    post_int = float(np.mean(int_load[int_phase_arr == "recovery"]))
    post_ext = float(np.mean(ext_tau[m_post])) if np.any(m_post) else float("nan")

    # Recommended sensor_gain correction
    # load_nm = (raw - zero) * sensor_gain; ext ≈ k * load_nm => true_gain = sensor_gain * k
    recommended_gain_all = CURRENT_SENSOR_GAIN * k_all
    recommended_gain_c2 = CURRENT_SENSOR_GAIN * float(k_c2)
    scale_error_pct = (1.0 / k_all - 1.0) * 100.0  # how much internal reads high (+) vs external

    summary = {
        "test_name": "ext_ref_sine_a50_f005_60nm_final_20261208",
        "external_file": "FSA_75H_LD_4力矩精度_60nm_tared.xlsx",
        "external_rows": len(ext_rows),
        "external_rows_dropped_stale": stale_rows_dropped,
        "external_sample_hz": round(1.0 / float(np.median(np.diff(ext_t))), 2),
        "internal_rows": len(int_t),
        "internal_sample_hz": round((len(int_t) - 1) / float(int_t[-1] - int_t[0]), 1),
        "alignment": {
            "time_offset_s": best_off,
            "aligned_host_s0_wall_clock": (t0 + timedelta(seconds=best_off)).strftime("%Y-%m-%d %H:%M:%S.%f")[:-3],
            "active_sine_window_host_s": [t_sine_start, t_sine_end],
            "aligned_active_samples": int(np.sum(m_active)),
            "sign_convention": "external_torque_nm = -负载瞬态扭矩 (反作用力矩取反以对齐内置力矩正方向)",
        },
        "fundamental_0p05hz": {
            "command_amp_nm": amp_c,
            "command_dc_nm": float(cc[0]),
            "internal_amp_nm": amp_i,
            "internal_dc_nm": float(ci[0]),
            "external_amp_nm": amp_e,
            "external_dc_nm": float(ce[0]),
            "gain_ratio_ext_over_int": amp_e / amp_i,
            "internal_overread_pct": (amp_i / amp_e - 1.0) * 100.0,
            "phase_diff_ext_minus_int_deg": ph_e - ph_i,
        },
        "peaks_nm": {
            "internal_max": float(np.max(yi)),
            "internal_min": float(np.min(yi)),
            "external_max": float(np.max(ye)),
            "external_min": float(np.min(ye)),
            "bench_encoder_span_deg": float(np.max(yang) - np.min(yang)),
        },
        "raw_internal_vs_external": calc_err_stats(raw_diff_int_minus_ext),
        "raw_command_vs_external": calc_err_stats(raw_diff_cmd_minus_ext),
        "linear_calibration_all_2cycles": {
            "slope_k_ext_over_int": k_all,
            "intercept_b_nm": b_all,
            "r_squared": r2_all,
            "internal_scale_overread_pct": scale_error_pct,
            "current_sensor_gain_0x6101": CURRENT_SENSOR_GAIN,
            "recommended_sensor_gain_0x6101": recommended_gain_all,
            "post_cal_residual": calc_err_stats(res_all),
        },
        "cycle_breakdown": {
            "cycle1": {
                "slope_k": float(k_c1),
                "intercept_b_nm": float(b_c1),
                "post_cal_residual": calc_err_stats(res_c1),
            },
            "cycle2_steady_state": {
                "slope_k": float(k_c2),
                "intercept_b_nm": float(b_c2),
                "recommended_sensor_gain": recommended_gain_c2,
                "post_cal_residual": calc_err_stats(res_c2),
                "post_global_cal_residual": calc_err_stats(res_c2_global),
            },
        },
        "half_cycle_sensitivity": {
            "positive_gt_5nm_k": float(k_pos),
            "positive_gt_5nm_b": float(b_pos),
            "negative_lt_m5nm_k": float(k_neg),
            "negative_lt_m5nm_b": float(b_neg),
            "pos_neg_gain_asymmetry_pct": float((k_pos - k_neg) / k_all * 100.0),
        },
        "metrology_cycle2_pm48nm": {
            "nonlinearity_max_nm": max_nonlin_nm,
            "nonlinearity_rms_nm": rms_nonlin_nm,
            "nonlinearity_max_pct_50nm": max_nonlin_nm / FULL_SCALE_HALF * 100.0,
            "nonlinearity_max_pct_100nm_span": max_nonlin_nm / FULL_SCALE_SPAN * 100.0,
            "hysteresis_max_nm": max_hyst_nm,
            "hysteresis_rms_nm": rms_hyst_nm,
            "hysteresis_max_pct_50nm": max_hyst_nm / FULL_SCALE_HALF * 100.0,
            "hysteresis_max_pct_100nm_span": max_hyst_nm / FULL_SCALE_SPAN * 100.0,
            "repeatability_c1_vs_c2_dsc_max_nm": max_rep_nm,
            "repeatability_c1_vs_c2_dsc_rms_nm": rms_rep_nm,
            "repeatability_max_pct_50nm": max_rep_nm / FULL_SCALE_HALF * 100.0,
        },
        "pre_post_zero_check": {
            "sine_prepare_int_nm": pre_int,
            "sine_prepare_ext_nm": pre_ext,
            "recovery_int_nm": post_int,
            "recovery_ext_nm": post_ext,
        },
        "electrical": {
            "iq_min_a": float(np.min(int_iq[sine_mask])),
            "iq_max_a": float(np.max(int_iq[sine_mask])),
            "vbus_min_v": float(np.min(int_vbus[sine_mask])),
            "vbus_max_v": float(np.max(int_vbus[sine_mask])),
            "vbus_mean_v": float(np.mean(int_vbus[sine_mask])),
            "bench_supply_v_mean": float(np.mean(ext_sup_v[m_active])),
            "bench_supply_i_max_a": float(np.max(ext_sup_i[m_active])),
        },
    }

    summary_path = RUN_DIR / "ext_sensor_accuracy_summary.json"
    with open(summary_path, "w", encoding="utf-8") as f:
        json.dump(summary, f, ensure_ascii=False, indent=2)

    # Export synchronized aligned comparison CSV (including 1s pre & 0.5s post margin)
    m_export = (t_ext_aligned >= 0.0) & (t_ext_aligned <= float(int_t[-1]))
    aligned_csv_path = RUN_DIR / "aligned_comparison.csv"
    with open(aligned_csv_path, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.writer(f)
        w.writerow([
            "wall_clock",
            "host_s_aligned",
            "sine_time_s",
            "command_nm",
            "internal_load_nm",
            "external_torque_nm",
            "external_raw_inst_nm",
            "raw_diff_int_minus_ext_nm",
            "calibrated_internal_nm",
            "post_cal_residual_nm",
            "iq_a",
            "bus_v",
            "bench_encoder_deg",
            "bench_supply_v",
            "bench_supply_a",
        ])
        idxs = np.where(m_export)[0]
        for idx in idxs:
            ts = float(t_ext_aligned[idx])
            cmd_v = float(np.interp(ts, int_t, int_cmd))
            int_v = float(np.interp(ts, int_t, int_load))
            ext_v = float(ext_tau[idx])
            cal_v = k_all * int_v + b_all
            iq_v = float(np.interp(ts, int_t, int_iq))
            vb_v = float(np.interp(ts, int_t, int_vbus))
            w.writerow([
                ext_wall[idx],
                f"{ts:.4f}",
                f"{ts - t_sine_start:.4f}",
                f"{cmd_v:.5f}",
                f"{int_v:.5f}",
                f"{ext_v:.5f}",
                f"{float(ext_raw_inst[idx]):.5f}",
                f"{int_v - ext_v:.5f}",
                f"{cal_v:.5f}",
                f"{ext_v - cal_v:.5f}",
                f"{iq_v:.5f}",
                f"{vb_v:.4f}",
                f"{float(ext_ang[idx]):.4f}",
                f"{float(ext_sup_v[idx]):.4f}",
                f"{float(ext_sup_i[idx]):.4f}",
            ])

    # ---- Plot 4-panel Chinese Comparison Figure ----
    fig = plt.figure(figsize=(14.5, 11.5), dpi=160)
    gs = fig.add_gridspec(3, 2, height_ratios=[1.15, 1.15, 0.85], hspace=0.34, wspace=0.22)

    ax1 = fig.add_subplot(gs[0, :])
    ax2 = fig.add_subplot(gs[1, 0])
    ax3 = fig.add_subplot(gs[1, 1])
    ax4 = fig.add_subplot(gs[2, :])

    fig.suptitle(
        "NEO_75H_LD 外置台架力矩传感器绝对精度对比(0x6101 = -1.1939, 外置归零, 60 Nm 限幅, 锁轴 ±50 Nm @ 0.05 Hz)",
        fontsize=13.8,
        fontweight="bold",
        y=0.98,
    )

    # Panel 1: Time-domain waveform
    t_int_rel = int_t[sine_mask] - t_sine_start
    ax1.plot(t_int_rel, int_cmd[sine_mask], color="#444444", ls="--", lw=1.4, label="指令力矩 (Command)")
    ax1.plot(t_int_rel, int_load[sine_mask], color="#1f77b4", lw=1.8, label="内置力矩传感器 (1000 Hz)")
    ax1.plot(t_s, ye, color="#d62728", lw=1.7, alpha=0.92, label="外置台架参考力矩 (-负载瞬态扭矩, 10 Hz)")
    ax1.axvline(20.0, color="#888888", ls=":", lw=1.1)
    ax1.text(9.5, -53.0, "第 1 周期(±50 Nm 往复加载)", ha="center", va="center", fontsize=9.2, color="#555555",
             bbox=dict(boxstyle="round,pad=0.22", facecolor="#ffffff", edgecolor="#dddddd", alpha=0.88))
    ax1.text(29.5, -53.0, "第 2 周期(稳态往复加载)", ha="center", va="center", fontsize=9.2, color="#1f77b4",
             bbox=dict(boxstyle="round,pad=0.22", facecolor="#ffffff", edgecolor="#d0e2f5", alpha=0.88))
    ax1.set_xlim(0, 40)
    ax1.set_ylim(-60, 66)
    ax1.set_xlabel("正弦测试时间 (s)")
    ax1.set_ylabel("力矩 (Nm)")
    ax1.set_title(
        f"时域波形对比 | 内置峰值 +{np.max(yi):.2f} / {np.min(yi):.2f} Nm, 外置峰值 +{np.max(ye):.2f} / {np.min(ye):.2f} Nm"
        f" | 线性斜率 外置/内置 = {k_all:.4f}(比例误差 {(k_all - 1.0)*100:+.2f}%)",
        fontsize=10.5,
    )
    ax1.grid(True, alpha=0.3)
    ax1.legend(loc="upper center", ncol=3, fontsize=9.2, framealpha=0.95)

    # Panel 2: Time-domain errors
    ax2.axhline(0.0, color="#333333", lw=0.9)
    ax2.plot(
        t_s,
        raw_diff_int_minus_ext,
        color="#e67e22",
        lw=1.5,
        label=f"原始偏差 (内置 − 外置): RMSE={summary['raw_internal_vs_external']['rmse_nm']:.3f} Nm, Max={summary['raw_internal_vs_external']['max_abs_nm']:.3f} Nm",
    )
    ax2.plot(
        t_s,
        res_all,
        color="#2ca02c",
        lw=1.6,
        label=f"修正增益与零点后残差: 全程RMSE={summary['linear_calibration_all_2cycles']['post_cal_residual']['rmse_nm']:.3f} Nm, C2={summary['cycle_breakdown']['cycle2_steady_state']['post_cal_residual']['rmse_nm']:.3f} Nm",
    )
    ax2.axvline(20.0, color="#888888", ls=":", lw=1.1)
    ax2.set_xlim(0, 40)
    y2_max = max(float(np.max(np.abs(raw_diff_int_minus_ext))), float(np.max(np.abs(res_all))), 0.35)
    ax2.set_ylim(-max(0.55, y2_max * 1.45), max(0.55, y2_max * 1.25))
    ax2.set_xlabel("正弦测试时间 (s)")
    ax2.set_ylabel("力矩误差 (Nm)")
    ax2.set_title("原始偏差 vs 标定后残差(时域)", fontsize=10.5)
    ax2.grid(True, alpha=0.3)
    ax2.legend(loc="lower right", fontsize=8.3, framealpha=0.92)

    # Panel 3: Residual vs Torque (Nonlinearity + Hysteresis loop)
    ax3.axhline(0.0, color="#333333", lw=0.9)
    ax3.plot(yi[m_c1], res_all[m_c1], color="#95a5a6", lw=1.1, alpha=0.75, label="第 1 周期残差轨迹")
    # Plot C2 strictly in chronological segments to avoid artificial jump lines
    res_c2_plot = ye_c2 - (k_all * yi_c2 + b_all)
    ax3.plot(yi_c2[: idx_peak_pos + 1], res_c2_plot[: idx_peak_pos + 1], color="#1f77b4", lw=1.8, label="第 2 周期递增加载 (-50→+50 Nm)")
    ax3.plot(yi_c2[idx_peak_neg:], res_c2_plot[idx_peak_neg:], color="#1f77b4", lw=1.8)
    ax3.plot(yi_c2[idx_peak_pos : idx_peak_neg + 1], res_c2_plot[idx_peak_pos : idx_peak_neg + 1], color="#d62728", lw=1.8, label="第 2 周期递减卸载 (+50→-50 Nm)")
    ax3.set_xlim(-53, 53)
    y3_max = max(float(np.max(np.abs(res_all))), 0.25)
    ax3.set_ylim(-max(0.45, y3_max * 1.55), max(0.55, y3_max * 1.85))
    ax3.set_xlabel("内置力矩传感器读数 (Nm)")
    ax3.set_ylabel("线性拟合残差 外置 − (k·内置 + b) (Nm)")
    ax3.set_title("非线性度与迟滞回环分析(去增益/零偏后)", fontsize=10.5)
    ax3.grid(True, alpha=0.3)
    ax3.legend(loc="lower right", fontsize=8.3, framealpha=0.92)
    info_txt = (
        f"线性回归: 外置 = {k_all:.4f}·内置 {b_all:+.3f} Nm\n"
        f"决定系数 R² = {r2_all:.6f}\n"
        f"当前 0x6101 增益: {CURRENT_SENSOR_GAIN:.4f}(比例误差 {(k_all-1)*100:+.2f}%)\n"
        f"C2 非线性度: Max {max_nonlin_nm:.3f} Nm ({max_nonlin_nm/50*100:.2f}%FS)\n"
        f"C2 迟滞误差: Max {max_hyst_nm:.3f} Nm ({max_hyst_nm/50*100:.2f}%FS)\n"
        f"C1/C2 重复性: RMS {rms_rep_nm:.3f} Nm (Max {max_rep_nm:.3f} Nm)"
    )
    ax3.text(
        0.025,
        0.97,
        info_txt,
        transform=ax3.transAxes,
        va="top",
        ha="left",
        fontsize=8.4,
        bbox=dict(boxstyle="round,pad=0.4", facecolor="#f8f9fa", edgecolor="#cccccc", alpha=0.95),
    )

    # Panel 4: Iq and Vbus (matching unified Chinese report style)
    ax4_r = ax4.twinx()
    l1 = ax4.plot(t_int_rel, int_iq[sine_mask], color="#1f77b4", lw=1.3, label=f"q轴电流 Iq (范围 {np.min(int_iq[sine_mask]):+.2f} ~ {np.max(int_iq[sine_mask]):+.2f} A)")
    l2 = ax4_r.plot(t_int_rel, int_vbus[sine_mask], color="#e67e22", lw=1.3, alpha=0.9, label=f"母线电压 Vbus (范围 {np.min(int_vbus[sine_mask]):.2f} ~ {np.max(int_vbus[sine_mask]):.2f} V)")
    ax4.set_xlim(0, 40)
    ax4.set_xlabel("正弦测试时间 (s)")
    ax4.set_ylabel("q轴电流 Iq (A)", color="#1f77b4")
    ax4_r.set_ylabel("母线电压 Vbus (V)", color="#e67e22")
    ax4_r.set_ylim(46.0, 50.0)
    ax4.tick_params(axis="y", labelcolor="#1f77b4")
    ax4_r.tick_params(axis="y", labelcolor="#e67e22")
    ax4.set_title("实测电气状态: q轴电流 Iq 与母线电压 Vbus(内置高频采样)", fontsize=10.5)
    ax4.grid(True, alpha=0.3)
    lines = l1 + l2
    ax4.legend(lines, [l.get_label() for l in lines], loc="upper right", fontsize=9.0, framealpha=0.92)

    OUT_PNG.parent.mkdir(parents=True, exist_ok=True)
    fig.savefig(OUT_PNG, dpi=160, bbox_inches="tight")
    fig.savefig(RUN_DIR / "ext_sensor_comparison_cn.png", dpi=160, bbox_inches="tight")
    plt.close(fig)

    # Copy raw CSVs & summary into report folder
    OUT_CSV_DIR.mkdir(parents=True, exist_ok=True)
    import shutil
    shutil.copy2(RUN_DIR / "samples.csv", OUT_CSV_DIR / "internal_samples_a50_f005.csv")
    shutil.copy2(RUN_DIR / "watches.json", OUT_CSV_DIR / "internal_samples_a50_f005.watches.json")
    shutil.copy2(ext_csv_path, OUT_CSV_DIR / "external_bench_sensor.csv")
    shutil.copy2(aligned_csv_path, OUT_CSV_DIR / "aligned_comparison_10hz.csv")
    shutil.copy2(summary_path, OUT_CSV_DIR / "ext_sensor_accuracy_summary.json")
    shutil.copy2(XLSX_PATH, OUT_CSV_DIR / "FSA_75H_LD_4力矩精度.xlsx")

    print(json.dumps(summary, ensure_ascii=False, indent=2))
    print(f"\nSaved plot to: {OUT_PNG}")
    print(f"Saved CSVs to: {OUT_CSV_DIR}")


if __name__ == "__main__":
    main()
