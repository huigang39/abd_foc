import argparse
import csv
import json
from pathlib import Path
import numpy as np
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt


def load_swing(path: Path, grav_amp=1.96):
    rows = [r for r in csv.DictReader(path.open(encoding="utf-8")) if r["phase"] == "swing"]
    t = np.array([float(r["host_s"]) for r in rows])
    t = t - t[0]
    pos = np.array([float(r["position_rad"]) for r in rows])
    spd = np.array([float(r["speed_rad_s"]) for r in rows])
    ld = np.array([float(r["load_nm"]) for r in rows])
    iq = np.array([float(r["iq_a"]) for r in rows])
    grav = grav_amp * np.sin(pos)
    dyn = ld - grav
    fs = 250.0
    tu = np.linspace(t[0], t[-1], int((t[-1] - t[0]) * fs))
    su = np.interp(tu, t, spd)
    du = np.interp(tu, t, dyn)
    acc = np.gradient(su, 1.0 / fs)
    a25 = (2 * np.pi * 25 / fs) / (1 + 2 * np.pi * 25 / fs)
    acf = np.zeros_like(acc)
    v = 0.0
    for i, x in enumerate(acc):
        v += a25 * (x - v)
        acf[i] = v
    j_slope = float(np.dot(du, acf) / max(np.dot(acf, acf), 1e-9))
    return {
        "t": t, "pos": pos, "spd": spd, "ld": ld, "iq": iq, "grav": grav, "dyn": dyn,
        "tu": tu, "acf": acf, "du": du,
        "metrics": {
            "samples": len(rows),
            "pos_p2p_deg": round(float(np.degrees(np.ptp(pos))), 2),
            "max_speed_rad_s": round(float(np.max(np.abs(spd))), 3),
            "acc_rms_rad_s2": round(float(np.std(acf)), 2),
            "acc_peak_rad_s2": round(float(np.max(np.abs(acf))), 2),
            "dyn_rmse_nm": round(float(np.sqrt(np.mean(dyn**2))), 4),
            "dyn_p2p_nm": round(float(np.ptp(dyn)), 4),
            "dyn_max_nm": round(float(np.max(np.abs(dyn))), 4),
            "j_slope_kg_m2": round(j_slope, 4),
            "peak_iq_a": round(float(np.max(np.abs(iq))), 3),
        },
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--off", type=Path, required=True)
    ap.add_argument("--on", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--grav-amp", type=float, default=1.96)
    ap.add_argument("--label-on", default="ON (J=0.0661, K=5913, C_int=0, C_ext=30, d=4.6ms)")
    args = ap.parse_args()

    d_off = load_swing(args.off, args.grav_amp)
    d_on = load_swing(args.on, args.grav_amp)

    m0, m1 = d_off["metrics"], d_on["metrics"]
    summary = {
        "OFF": m0,
        "ON": m1,
        "dyn_rmse_reduction_pct": round((1.0 - m1["dyn_rmse_nm"] / max(m0["dyn_rmse_nm"], 1e-6)) * 100.0, 1),
        "dyn_p2p_reduction_pct": round((1.0 - m1["dyn_p2p_nm"] / max(m0["dyn_p2p_nm"], 1e-6)) * 100.0, 1),
        "j_slope_reduction_pct": round((1.0 - abs(m1["j_slope_kg_m2"]) / max(abs(m0["j_slope_kg_m2"]), 1e-6)) * 100.0, 1),
    }
    print(json.dumps(summary, indent=2, ensure_ascii=False))

    plt.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "DejaVu Sans"]
    plt.rcParams["axes.unicode_minus"] = False
    fig, axes = plt.subplots(3, 1, figsize=(11, 8.5))

    # Align first 5 s of steady swing
    w0 = d_off["t"] <= 5.0
    w1 = d_on["t"] <= 5.0
    axes[0].plot(d_off["t"][w0], d_off["grav"][w0], label="理论重力力矩 τ_grav = 1.96 sinθ", lw=1.6, ls="--", color="tab:green")
    axes[0].plot(d_off["t"][w0], d_off["ld"][w0], label=f"主动运行 OFF (0x6B01=0)  动态误差 RMSE={m0['dyn_rmse_nm']:.3f} Nm", lw=1.2, alpha=0.85, color="tab:red")
    axes[0].plot(d_on["t"][w1], d_on["ld"][w1], label=f"主动运行 {args.label_on}  RMSE={m1['dyn_rmse_nm']:.3f} Nm (-{summary['dyn_rmse_reduction_pct']:.1f}%)", lw=1.4, alpha=0.95, color="tab:blue")
    axes[0].set_ylabel("力矩反馈 τ_fb (Nm)")
    axes[0].set_title("NEO_75H_LD 主动往复摆动(±0.7 rad @ 1.0 Hz): 4 步动态惯量前馈 OFF vs ON 对比")
    axes[0].grid(True, alpha=0.3); axes[0].legend()

    axes[1].plot(d_off["t"][w0], d_off["dyn"][w0], label=f"OFF 动态惯量残留 (峰峰值 {m0['dyn_p2p_nm']:.2f} Nm)", lw=1.2, alpha=0.85, color="tab:red")
    axes[1].plot(d_on["t"][w1], d_on["dyn"][w1], label=f"ON  动态惯量残留 (峰峰值 {m1['dyn_p2p_nm']:.2f} Nm, -{summary['dyn_p2p_reduction_pct']:.1f}%)", lw=1.4, alpha=0.95, color="tab:blue")
    axes[1].set_ylabel("动态力矩波动 τ_fb - τ_grav (Nm)")
    axes[1].set_xlabel("时间 (s)")
    axes[1].grid(True, alpha=0.3); axes[1].legend()

    axes[2].scatter(d_off["acf"][::2], d_off["du"][::2], s=10, alpha=0.35, color="tab:red", label=f"OFF (拟合斜率 J = {m0['j_slope_kg_m2']:+.4f} kg·m²)")
    axes[2].scatter(d_on["acf"][::2], d_on["du"][::2], s=10, alpha=0.35, color="tab:blue", label=f"ON  (残留斜率 J = {m1['j_slope_kg_m2']:+.4f} kg·m², -{summary['j_slope_reduction_pct']:.1f}%)")
    axes[2].set_xlabel("角加速度 α (rad/s²)")
    axes[2].set_ylabel("动态力矩波动 (Nm)")
    axes[2].grid(True, alpha=0.3); axes[2].legend()

    plt.tight_layout()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    plt.savefig(args.out, dpi=150)
    print("Saved active swing comparison plot to", args.out)


if __name__ == "__main__":
    main()
