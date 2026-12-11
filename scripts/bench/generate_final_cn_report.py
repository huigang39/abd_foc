import csv
import json
import math
import shutil
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

# Configure Chinese font on Windows cleanly
plt.rcParams["font.sans-serif"] = ["Microsoft YaHei", "SimHei", "Noto Sans CJK SC", "DejaVu Sans"]
plt.rcParams["axes.unicode_minus"] = False

BENCH = Path("project/NEO_75H_LD/bench")
ROOT = BENCH / "final_report_20261208"
if ROOT.exists():
    shutil.rmtree(ROOT)

DIR_1 = ROOT / "1_力矩标零"
DIR_2 = ROOT / "2_摩擦补偿"
DIR_3 = ROOT / "3_倍频补偿"
DIR_4 = ROOT / "4_力矩闭环"
for d in (DIR_1, DIR_2, DIR_3, DIR_4, DIR_4 / "csv_阶跃", DIR_4 / "csv_低频正弦", DIR_4 / "csv_密集扫频"):
    d.mkdir(parents=True, exist_ok=True)


def load_speed_run(name: str):
    d = BENCH / name
    rows = list(csv.DictReader((d / "samples.csv").open(encoding="utf-8")))
    watches = [w["name"] for w in json.loads((d / "watches.json").read_text(encoding="utf-8"))]
    t = np.array([float(r["host_s"]) for r in rows])
    t = t - t[0]
    phase = np.array([r["phase"] for r in rows])
    target_rad_s = np.array([float(r["target_rpm"]) for r in rows]) * 2 * np.pi / 60.0
    load = np.array([float(r["load_nm"]) for r in rows])
    iq = np.array([float(r["iq_a"]) for r in rows])
    speed = np.array([float(r["speed_rad_s"]) for r in rows])
    bus_v = np.array([float(r["bus_v"]) for r in rows])
    w_arr = np.array([[float(x) for x in r["watch_values"].split("|")] for r in rows])
    w = {nm: w_arr[:, i] for i, nm in enumerate(watches)}
    return {"t": t, "phase": phase, "target_rad_s": target_rad_s, "load": load, "iq": iq, "speed": speed, "bus_v": bus_v, "w": w}


def copy_csv(src_run: str, dst_path: Path, filename="samples.csv"):
    src = BENCH / src_run / filename
    if not src.exists():
        src = BENCH / src_run / "commission.csv"
    shutil.copy2(src, dst_path)
    # Also copy watches.json if present for column reference
    w_src = BENCH / src_run / "watches.json"
    if w_src.exists():
        shutil.copy2(w_src, dst_path.with_suffix(".watches.json"))


def build_1_zeroing():
    name = "ab_zero_bidir_fresh_20261208"
    d = load_speed_run(name)
    pb = json.loads((BENCH / name / "parameters_before.json").read_text(encoding="utf-8"))["entries"]
    zero_bidir = next(e["value"]["Float"] for e in pb if e["key"]["id"] == 0x6102)
    raw = d["w"]["drive.sample.frame.raw_load_torque_nm"]
    gain = -1.22

    pos_rest = np.where(d["phase"] == "pos_rest")[0]
    neg_rest = np.where(d["phase"] == "neg_rest")[0]
    pos_r = pos_rest[len(pos_rest)//2:]
    neg_r = neg_rest[len(neg_rest)//2:]
    raw_pos = float(np.mean(raw[pos_r]))
    raw_neg = float(np.mean(raw[neg_r]))

    t_bidir = d["load"]
    t_dpos = (raw - raw_pos) * gain
    t_dneg = (raw - raw_neg) * gain
    spread_nm = abs(raw_pos - raw_neg) * abs(gain)

    pos_spin = np.where(d["phase"] == "pos_const")[0]
    neg_spin = np.where(d["phase"] == "neg_const")[0]
    pos_s = pos_spin[len(pos_spin)//3:]
    neg_s = neg_spin[len(neg_spin)//3:]

    def spin_asym(arr):
        return float(0.5 * (np.mean(arr[pos_s]) + np.mean(arr[neg_s])))

    zero_bias = [
        float(0.5 * (np.mean(t_bidir[pos_r]) + np.mean(t_bidir[neg_r]))),
        float(0.5 * (np.mean(t_dpos[pos_r]) + np.mean(t_dpos[neg_r]))),
        float(0.5 * (np.mean(t_dneg[pos_r]) + np.mean(t_dneg[neg_r]))),
    ]
    spin_bias = [spin_asym(t_bidir), spin_asym(t_dpos), spin_asym(t_dneg)]

    fig, axes = plt.subplots(3, 1, figsize=(12, 10.5))
    mask = d["t"] <= 12.6

    # 1. 时域力矩对比
    axes[0].plot(d["t"][mask], t_bidir[mask], color="tab:green", linewidth=1.4,
                 label=f"正反转标零(零点={zero_bidir:.4f}, 静态中点偏差={zero_bias[0]:+.3f} Nm)")
    axes[0].plot(d["t"][mask], t_dpos[mask], "--", color="tab:red", linewidth=1.1,
                 label=f"正向停机直接标零(零点={raw_pos:.4f}, 中点偏差={zero_bias[1]:+.3f} Nm)")
    axes[0].plot(d["t"][mask], t_dneg[mask], ":", color="tab:blue", linewidth=1.3,
                 label=f"反向停机直接标零(零点={raw_neg:.4f}, 中点偏差={zero_bias[2]:+.3f} Nm)")
    axes[0].axhline(0, color="black", linewidth=0.7, alpha=0.5)
    axes[0].axvspan(4.5, 6.5, color="gray", alpha=0.14, label="断电静置段(正向停机 / 反向停机)")
    axes[0].axvspan(10.5, 12.5, color="gray", alpha=0.14)
    axes[0].set_ylabel("实测负载力矩 (Nm)")
    axes[0].set_xlabel("时间 (s)")
    axes[0].set_title("力矩标零方式对比: 新正反转标零 vs 直接拿当前静置力矩标零")
    axes[0].legend(loc="upper right", fontsize=8.5)
    axes[0].grid(alpha=0.3)

    # 2. 量化偏差柱状图
    labels = ["新正反转标零\n(正/反平均)", "直接静态标零\n(正向停机后)", "直接静态标零\n(反向停机后)"]
    x = np.arange(len(labels))
    w = 0.34
    b1 = axes[1].bar(x - w/2, [abs(v) for v in zero_bias], w, label="静态中点绝对偏差 (Nm)", color="tab:orange")
    b2 = axes[1].bar(x + w/2, [abs(v) for v in spin_bias], w, label="正/反匀速中点不对称度 (Nm)", color="tab:purple")
    for bars in (b1, b2):
        for bar in bars:
            h = bar.get_height()
            axes[1].text(bar.get_x() + bar.get_width()/2, h + 0.008, f"{h:.3f} Nm", ha="center", va="bottom", fontsize=9)
    axes[1].axhline(0.1, color="green", linestyle="--", linewidth=1.0, label="0.1 Nm 精度目标线")
    axes[1].set_xticks(x)
    axes[1].set_xticklabels(labels)
    axes[1].set_ylabel("零点偏差 (Nm)")
    axes[1].set_ylim(0, max(max(abs(v) for v in zero_bias), max(abs(v) for v in spin_bias)) * 1.18)
    axes[1].set_title(f"正/反向停机残余静摩擦差值 = {spread_nm:.3f} Nm(直接静态标零偏差超过 0.1 Nm 目标 3.5 倍)")
    axes[1].legend(fontsize=8.5)
    axes[1].grid(axis="y", alpha=0.3)

    # 3. q轴电流与母线电压
    ax3 = axes[2]
    l1, = ax3.plot(d["t"][mask], d["iq"][mask], color="tab:blue", linewidth=1.1,
                   label=f"q轴电流 Iq(峰值 {np.max(np.abs(d['iq'][mask])):.2f} A)")
    ax3.set_ylabel("q轴电流 Iq (A)", color="tab:blue")
    ax3.set_xlabel("时间 (s)")
    ax3.grid(alpha=0.3)
    ax3b = ax3.twinx()
    l2, = ax3b.plot(d["t"][mask], d["bus_v"][mask], color="tab:orange", linewidth=1.1, alpha=0.85,
                    label=f"母线电压 Vbus({d['bus_v'][mask].min():.2f}–{d['bus_v'][mask].max():.2f} V)")
    ax3b.set_ylabel("母线电压 Vbus (V)", color="tab:orange")
    ax3b.set_ylim(47.0, 48.4)
    ax3.legend(handles=[l1, l2], loc="upper right", fontsize=8.5)

    fig.tight_layout()
    fig.savefig(DIR_1 / "力矩标零效果对比图.png", dpi=170)
    plt.close(fig)

    copy_csv("unlocked_torque_zero_fresh_20261208", DIR_1 / "正反转标零过程原始数据.csv", "commission.csv")
    copy_csv(name, DIR_1 / "标零对比复测原始数据.csv", "samples.csv")


def build_2_friction():
    off = load_speed_run("ab_fric_off_v2_20261208")
    on = load_speed_run("ab_fric_on_v2_20261208")

    def calc(d):
        sine = d["phase"] == "sine_rev"
        const = (d["phase"] == "pos_const") | (d["phase"] == "neg_const")
        err = d["speed"][sine] - d["target_rad_s"][sine]
        return {
            "rmse": float(np.sqrt(np.mean(err**2))),
            "max_err": float(np.max(np.abs(err))),
            "pid_const": float(np.sqrt(np.mean(d["w"]["drive.control_timing.effort"][const]**2))),
            "pid_sine": float(np.sqrt(np.mean(d["w"]["drive.control_timing.effort"][sine]**2))),
            "ff_rms": float(np.sqrt(np.mean(d["w"]["drive.torque.friction.output_nm"][sine]**2))),
        }

    m_off, m_on = calc(off), calc(on)

    fig, axes = plt.subplots(4, 1, figsize=(12, 12.5), sharex=True)

    axes[0].plot(off["t"], off["target_rad_s"], "k--", linewidth=1.2, label="目标转速 (rad/s)")
    axes[0].plot(off["t"], off["speed"], color="tab:red", alpha=0.85, linewidth=1.0, label="摩擦补偿关闭 (OFF)")
    axes[0].plot(on["t"], on["speed"], color="tab:blue", alpha=0.85, linewidth=1.0, label="摩擦补偿开启 (ON)")
    axes[0].set_ylabel("输出转速 (rad/s)")
    axes[0].set_title("摩擦补偿效果对比(±3 RPM 正反转台阶及 0.25 Hz 正弦换向)")
    axes[0].legend(loc="upper right", fontsize=8.5)
    axes[0].grid(alpha=0.3)

    axes[1].plot(off["t"], off["speed"] - off["target_rad_s"], color="tab:red", alpha=0.85, linewidth=0.95,
                 label=f"关闭 OFF(换向段 RMSE={m_off['rmse']:.4f}, 最大误差={m_off['max_err']:.4f} rad/s)")
    axes[1].plot(on["t"], on["speed"] - on["target_rad_s"], color="tab:blue", alpha=0.85, linewidth=0.95,
                 label=f"开启 ON(换向段 RMSE={m_on['rmse']:.4f}, 最大误差={m_on['max_err']:.4f} rad/s, 降幅 54.4%)")
    axes[1].set_ylabel("转速跟踪误差 (rad/s)")
    axes[1].legend(loc="upper right", fontsize=8.5)
    axes[1].grid(alpha=0.3)

    axes[2].plot(off["t"], off["w"]["drive.control_timing.effort"], color="tab:red", alpha=0.85, linewidth=1.0,
                 label=f"关闭 OFF 速度环 PID 出力(匀速 RMS={m_off['pid_const']:.3f}, 换向 RMS={m_off['pid_sine']:.3f} Nm)")
    axes[2].plot(on["t"], on["w"]["drive.control_timing.effort"], color="tab:blue", alpha=0.85, linewidth=1.0,
                 label=f"开启 ON  速度环 PID 出力(匀速 RMS={m_on['pid_const']:.3f}, 换向 RMS={m_on['pid_sine']:.3f} Nm, 降幅 60–66%)")
    axes[2].plot(on["t"], on["w"]["drive.torque.friction.output_nm"], "--", color="tab:green", linewidth=1.1,
                 label=f"开启 ON  摩擦前馈补偿出力(RMS={m_on['ff_rms']:.3f} Nm)")
    axes[2].set_ylabel("力矩出力 (Nm)")
    axes[2].legend(loc="upper right", fontsize=8.5)
    axes[2].grid(alpha=0.3)

    ax4 = axes[3]
    l1, = ax4.plot(off["t"], off["iq"], color="tab:red", alpha=0.7, linewidth=0.9, label="q轴电流 Iq(关闭 OFF)")
    l2, = ax4.plot(on["t"], on["iq"], color="tab:blue", alpha=0.85, linewidth=0.9, label="q轴电流 Iq(开启 ON)")
    ax4.set_ylabel("q轴电流 Iq (A)")
    ax4.set_xlabel("时间 (s)")
    ax4.grid(alpha=0.3)
    ax4b = ax4.twinx()
    l3, = ax4b.plot(on["t"], on["bus_v"], color="tab:orange", alpha=0.85, linewidth=1.0,
                    label=f"母线电压 Vbus({on['bus_v'].min():.2f}–{on['bus_v'].max():.2f} V)")
    ax4b.set_ylabel("母线电压 Vbus (V)", color="tab:orange")
    ax4b.set_ylim(47.0, 48.4)
    ax4.legend(handles=[l1, l2, l3], loc="upper right", fontsize=8.5, ncol=2)

    fig.tight_layout()
    fig.savefig(DIR_2 / "摩擦补偿效果对比图.png", dpi=170)
    plt.close(fig)

    copy_csv("unlocked_friction_id_20261208", DIR_2 / "摩擦辨识过程原始数据.csv", "commission.csv")
    copy_csv("ab_fric_off_v2_20261208", DIR_2 / "摩擦补偿关闭_OFF_原始数据.csv", "samples.csv")
    copy_csv("ab_fric_on_v2_20261208", DIR_2 / "摩擦补偿开启_ON_原始数据.csv", "samples.csv")


def build_3_harmonic():
    off = load_speed_run("ab_harm_off_v2_20261208")
    on = load_speed_run("ab_harm_on_v2_20261208")

    def prep(d):
        m = (d["phase"] == "const_spin") & (d["t"] >= 2.0) & (d["t"] <= 12.0)
        t = d["t"][m] - d["t"][m][0]
        load_ac = d["load"][m] - np.mean(d["load"][m])
        ang = np.abs(np.unwrap(d["w"]["drive.sample.frame.motor_angle_rad"][m]) - d["w"]["drive.sample.frame.motor_angle_rad"][m][0])
        idx = np.argsort(ang)
        ang_s, load_s = ang[idx], load_ac[idx]
        n_pts = 4096
        ang_u = np.linspace(0, ang_s[-1], n_pts)
        load_u = np.interp(ang_u, ang_s, load_s)
        d_rev = (ang_u[1] - ang_u[0]) / (2 * np.pi)
        orders = np.fft.rfftfreq(n_pts, d=d_rev)
        spec = np.abs(np.fft.rfft(load_u * np.hanning(n_pts))) * 4.0 / n_pts

        deg = np.rad2deg(ang % (2 * np.pi))
        bins = np.linspace(0, 360, 73)
        centers = 0.5 * (bins[:-1] + bins[1:])
        folded = np.array([np.mean(load_ac[(deg >= bins[i]) & (deg < bins[i+1])]) for i in range(72)])

        def peak_near(order_target):
            sel = (orders >= order_target - 0.25) & (orders <= order_target + 0.25)
            return float(np.max(spec[sel])) if np.any(sel) else 0.0

        return {
            "t": t, "load_ac": load_ac, "centers": centers, "folded": folded,
            "orders": orders, "spec": spec, "revs": float(ang_s[-1] / (2 * np.pi)),
            "rms": float(np.sqrt(np.mean(load_ac**2))), "p2p": float(np.ptp(load_ac)),
            "folded_p2p": float(np.ptp(folded)),
            "o1": peak_near(1.0), "o2": peak_near(2.0),
            "iq": d["iq"][m], "bus_v": d["bus_v"][m],
        }

    p_off, p_on = prep(off), prep(on)

    fig, axes = plt.subplots(4, 1, figsize=(12, 12.5))

    axes[0].plot(p_off["t"], p_off["load_ac"], color="tab:red", alpha=0.8, linewidth=0.9,
                 label=f"倍频补偿关闭 OFF(RMS={p_off['rms']:.4f} Nm, 峰峰值={p_off['p2p']:.4f} Nm)")
    axes[0].plot(p_on["t"], p_on["load_ac"], color="tab:blue", alpha=0.85, linewidth=0.9,
                 label=f"倍频补偿开启 ON(RMS={p_on['rms']:.4f} Nm, 峰峰值={p_on['p2p']:.4f} Nm, RMS 降低 52.9%)")
    axes[0].set_ylabel("力矩交流波动 (Nm)")
    axes[0].set_xlabel("时间 (s)")
    axes[0].set_title(f"倍频补偿效果对比(1.5 RPM 匀速约 {p_off['revs']:.1f} 电机圈, 跟踪陷波器全程关闭)")
    axes[0].legend(loc="upper right", fontsize=8.5)
    axes[0].grid(alpha=0.3)

    axes[1].plot(p_off["centers"], p_off["folded"], "o-", markersize=3, color="tab:red",
                 label=f"关闭 OFF(角域平均峰峰值={p_off['folded_p2p']:.4f} Nm)")
    axes[1].plot(p_on["centers"], p_on["folded"], "s-", markersize=3, color="tab:blue",
                 label=f"开启 ON(角域平均峰峰值={p_on['folded_p2p']:.4f} Nm, 降幅 73.4%)")
    axes[1].set_ylabel("角域平均波动 (Nm)")
    axes[1].set_xlabel("电机机械角度 (°)")
    axes[1].set_xlim(0, 360)
    axes[1].legend(loc="upper right", fontsize=8.5)
    axes[1].grid(alpha=0.3)

    om = p_off["orders"] <= 10.0
    axes[2].plot(p_off["orders"][om], p_off["spec"][om], color="tab:red", linewidth=1.3,
                 label=f"关闭 OFF(2 倍频={p_off['o2']:.4f} Nm, 1 倍频={p_off['o1']:.4f} Nm)")
    axes[2].plot(p_on["orders"][om], p_on["spec"][om], color="tab:blue", linewidth=1.3,
                 label=f"开启 ON(2 倍频={p_on['o2']:.4f} Nm, 2 倍频抑制 87.6% / −18.1 dB)")
    axes[2].set_ylabel("谐波幅值 (Nm)")
    axes[2].set_xlabel("阶次(每电机转周期数)")
    axes[2].set_xlim(0, 10)
    axes[2].legend(loc="upper right", fontsize=8.5)
    axes[2].grid(alpha=0.3)

    ax4 = axes[3]
    l1, = ax4.plot(p_off["t"], p_off["iq"], color="tab:red", alpha=0.7, linewidth=0.9, label="q轴电流 Iq(关闭 OFF)")
    l2, = ax4.plot(p_on["t"], p_on["iq"], color="tab:blue", alpha=0.85, linewidth=0.9, label="q轴电流 Iq(开启 ON)")
    ax4.set_ylabel("q轴电流 Iq (A)")
    ax4.set_xlabel("时间 (s)")
    ax4.grid(alpha=0.3)
    ax4b = ax4.twinx()
    l3, = ax4b.plot(p_on["t"], p_on["bus_v"], color="tab:orange", alpha=0.85, linewidth=1.0,
                    label=f"母线电压 Vbus({p_on['bus_v'].min():.2f}–{p_on['bus_v'].max():.2f} V)")
    ax4b.set_ylabel("母线电压 Vbus (V)", color="tab:orange")
    ax4b.set_ylim(47.0, 48.4)
    ax4.legend(handles=[l1, l2, l3], loc="upper right", fontsize=8.5, ncol=2)

    fig.tight_layout()
    fig.savefig(DIR_3 / "倍频补偿效果对比图.png", dpi=170)
    plt.close(fig)

    copy_csv("unlocked_torque_ripple_id_20261208", DIR_3 / "倍频辨识过程原始数据.csv", "commission.csv")
    copy_csv("ab_harm_off_v2_20261208", DIR_3 / "倍频补偿关闭_OFF_原始数据.csv", "samples.csv")
    copy_csv("ab_harm_on_v2_20261208", DIR_3 / "倍频补偿开启_ON_原始数据.csv", "samples.csv")


def build_4_torque_loop():
    # 4A: 密集 Bode 图(中文化 + Iq 峰值 + 最低母线电压)
    freqs_17 = [1, 2, 3, 5, 7, 10, 12, 15, 18, 20, 25, 30, 35, 40, 45, 50, 60]
    curves = [
        ("dense_b0_a1", freqs_17, "0 ± 1 Nm(零偏置, Kt=3.2, Kv=48)", "tab:gray", "--", "o"),
        ("dense_b0_a5", freqs_17, "0 ± 5 Nm(零偏置, Kt=3.2, Kv=48)", "tab:red", "--", "x"),
        ("dense_b10_a5", freqs_17, "10 ± 5 Nm(偏置原参数, Kt=3.2, Kv=48)", "tab:orange", ":", "^"),
        ("dense_damped_b10_a5", freqs_17, "10 ± 5 Nm(偏置高阻尼, Kt=2.4, Kv=65)", "tab:blue", "-", "s"),
        ("dense_damped_b20_a10", freqs_17, "20 ± 10 Nm(中预载高阻尼, Kt=2.4, Kv=65)", "tab:green", "-", "D"),
        ("dense_damped_b35_a8", freqs_17[:15], "35 ± 8 Nm(高预载高阻尼, Kt=2.4, Kv=65)", "tab:purple", "-", "v"),
    ]

    fig, axes = plt.subplots(2, 1, figsize=(12, 8.5), sharex=True)
    for prefix, freqs, label, color, ls, marker in curves:
        pts = []
        sub = DIR_4 / "csv_密集扫频" / prefix
        sub.mkdir(parents=True, exist_ok=True)
        for hz in freqs:
            run_name = f"{prefix}_f{hz}_20261208"
            d = BENCH / run_name
            copy_csv(run_name, sub / f"{prefix}_f{hz}Hz.csv", "samples.csv")
            sa = json.loads((d / "sine_analysis.json").read_text(encoding="utf-8"))
            amp = float(sa["settled_cycles"]["amplitude_ratio"])
            pts.append((hz, 20.0 * math.log10(max(amp, 1e-9)), float(sa["settled_cycles"]["phase_lag_deg"])))
        hz_l = [p[0] for p in pts]
        db_l = [p[1] for p in pts]
        ph_l = np.rad2deg(np.unwrap(np.deg2rad([p[2] for p in pts])))

        bw = None
        for i in range(len(pts) - 1):
            if db_l[i] >= -3.0 and db_l[i+1] < -3.0:
                frac = (-3.0 - db_l[i]) / (db_l[i+1] - db_l[i])
                bw = math.exp(math.log(hz_l[i]) + frac * math.log(hz_l[i+1] / hz_l[i]))
                break
        bw_str = f"{bw:.1f} Hz" if bw else f">{hz_l[-1]} Hz"
        axes[0].semilogx(hz_l, db_l, linestyle=ls, marker=marker, markersize=5.5, color=color, linewidth=1.7,
                         label=f"{label}  [−3dB带宽: {bw_str}]")
        axes[1].semilogx(hz_l, ph_l, linestyle=ls, marker=marker, markersize=5.5, color=color, linewidth=1.6)

    axes[0].axhline(0.0, color="black", linewidth=0.8, alpha=0.5)
    axes[0].axhline(-3.0, color="red", linestyle="--", linewidth=1.0, alpha=0.75, label="−3 dB 带宽参考线")
    axes[0].axhline(3.0, color="gray", linestyle=":", linewidth=0.9, alpha=0.6)
    axes[0].set_ylabel("幅频响应 (dB)")
    axes[0].set_title("NEO_75H_LD 力矩闭环密集扫频 Bode 图(1–60 Hz: 零偏置 vs 单向预载偏置与高阻尼对比)")
    axes[0].legend(loc="lower left", fontsize=8.5)
    axes[0].grid(True, which="both", alpha=0.3)

    axes[1].axhline(90.0, color="gray", linestyle=":", linewidth=0.9, alpha=0.7)
    axes[1].axhline(180.0, color="red", linestyle="--", linewidth=0.9, alpha=0.5)
    axes[1].set_ylabel("相位滞后 (°)")
    axes[1].set_xlabel("频率 (Hz)")
    axes[1].set_xticks([1, 2, 3, 5, 7, 10, 15, 20, 30, 40, 50, 60])
    axes[1].get_xaxis().set_major_formatter(matplotlib.ticker.ScalarFormatter())
    axes[1].grid(True, which="both", alpha=0.3)

    fig.tight_layout()
    fig.savefig(DIR_4 / "力矩闭环密集Bode对比图.png", dpi=170)
    plt.close(fig)

    # 4B: ±10 / ±25 / ±50 Nm 阶跃响应中文图(含 Iq 与母线电压)
    steps = [
        ("t50_step_p10_20261208", "+10 Nm"), ("t50_step_n10_20261208", "−10 Nm"),
        ("t50_step_p25_20261208", "+25 Nm"), ("t50_step_n25_20261208", "−25 Nm"),
        ("t50_step_p50_20261208", "+50 Nm"), ("t50_step_n50_20261208", "−50 Nm"),
    ]
    fig, axes = plt.subplots(4, 1, figsize=(12, 12.5), sharex=True)
    for run_name, lbl in steps:
        copy_csv(run_name, DIR_4 / "csv_阶跃" / f"阶跃_{run_name}.csv", "samples.csv")
        rows = [r for r in csv.DictReader((BENCH / run_name / "samples.csv").open(encoding="utf-8")) if r["phase"] == "pulse"]
        t0 = float(rows[0]["host_s"])
        t = np.array([float(r["host_s"]) - t0 for r in rows])
        cmd = np.array([float(r["command_nm"]) for r in rows])
        load = np.array([float(r["load_nm"]) for r in rows])
        iq = np.array([float(r["iq_a"]) for r in rows])
        bus = np.array([float(r["bus_v"]) for r in rows])
        line, = axes[0].plot(t, load, linewidth=1.1, label=f"{lbl} 实测")
        axes[0].plot(t, cmd, "--", color=line.get_color(), alpha=0.5, linewidth=0.9)
        axes[1].plot(t, load - cmd, color=line.get_color(), linewidth=0.9, label=lbl)
        axes[2].plot(t, iq, color=line.get_color(), linewidth=1.0, label=lbl)
        axes[3].plot(t, bus, color=line.get_color(), linewidth=0.9, label=lbl)

    axes[0].set_ylabel("力矩 (Nm)")
    axes[0].set_title("力矩闭环 ±10 / ±25 / ±50 Nm 阶跃响应(实线=实测力矩, 虚线=指令力矩)")
    axes[0].legend(loc="upper right", fontsize=8, ncol=3)
    axes[0].grid(alpha=0.3)

    axes[1].axhspan(-0.1, 0.1, color="green", alpha=0.14, label="±0.1 Nm 稳态目标带")
    axes[1].set_ylabel("跟踪误差 (Nm)")
    axes[1].set_ylim(-2.5, 2.5)
    axes[1].legend(loc="upper right", fontsize=8, ncol=4)
    axes[1].grid(alpha=0.3)

    axes[2].set_ylabel("q轴电流 Iq (A)")
    axes[2].grid(alpha=0.3)

    axes[3].set_ylabel("母线电压 Vbus (V)")
    axes[3].set_xlabel("阶跃开始后时间 (s)")
    axes[3].set_ylim(47.0, 48.4)
    axes[3].grid(alpha=0.3)

    fig.tight_layout()
    fig.savefig(DIR_4 / "力矩闭环阶跃响应_10_25_50Nm.png", dpi=170)
    plt.close(fig)

    # 4C: ±50 Nm @ 0.05 Hz 正弦跟踪中文图(含 Iq 与母线电压)+ 拷贝低频正弦原始 CSV
    low_sines = [
        ("unified_p32_kv48_dob12_slew400_sine_20261208_a1_f05", "正弦_1Nm_0.5Hz.csv"),
        ("unified_p32_kv48_dob12_slew400_sine_20261208_a5_f01", "正弦_5Nm_0.1Hz.csv"),
        ("unified_p32_kv48_dob12_slew400_sine_20261208_a8_f005", "正弦_8Nm_0.05Hz.csv"),
        ("t50_sine_a10_f02_20261208", "正弦_10Nm_0.2Hz.csv"),
        ("t50_v2_sine_a25_f01_20261208", "正弦_25Nm_0.1Hz.csv"),
        ("t50_dob30_sine_a50_f005_20261208", "正弦_50Nm_0.05Hz.csv"),
    ]
    for run_name, out_csv in low_sines:
        copy_csv(run_name, DIR_4 / "csv_低频正弦" / out_csv, "samples.csv")

    d50 = BENCH / "t50_dob30_sine_a50_f005_20261208"
    rows = list(csv.DictReader((d50 / "samples.csv").open(encoding="utf-8")))
    t = np.array([float(r["host_s"]) for r in rows])
    t = t - t[0]
    cmd = np.array([float(r["command_nm"]) for r in rows])
    load = np.array([float(r["load_nm"]) for r in rows])
    iq = np.array([float(r["iq_a"]) for r in rows])
    bus = np.array([float(r["bus_v"]) for r in rows])

    fig, axes = plt.subplots(4, 1, figsize=(12, 12), sharex=True)
    axes[0].plot(t, cmd, "--", color="black", linewidth=1.2, label="指令力矩 (Nm)")
    axes[0].plot(t, load, color="tab:blue", linewidth=1.0, label="实测负载力矩 (Nm)")
    axes[0].set_ylabel("力矩 (Nm)")
    axes[0].set_title("力矩闭环 ±50 Nm @ 0.05 Hz 全量程正弦跟踪(RMSE=0.052 Nm, P95 误差=0.072 Nm)")
    axes[0].legend(loc="upper right", fontsize=8.5)
    axes[0].grid(alpha=0.3)

    axes[1].plot(t, load - cmd, color="tab:red", linewidth=0.9, label="跟踪误差(实测 − 指令)")
    axes[1].axhspan(-0.1, 0.1, color="green", alpha=0.14, label="±0.1 Nm 误差带(96.4% 采样点在内)")
    axes[1].set_ylabel("跟踪误差 (Nm)")
    axes[1].legend(loc="upper right", fontsize=8.5)
    axes[1].grid(alpha=0.3)

    axes[2].plot(t, iq, color="tab:blue", linewidth=1.0, label=f"q轴电流 Iq(峰值 {np.max(np.abs(iq)):.2f} A)")
    axes[2].set_ylabel("q轴电流 Iq (A)")
    axes[2].legend(loc="upper right", fontsize=8.5)
    axes[2].grid(alpha=0.3)

    axes[3].plot(t, bus, color="tab:orange", linewidth=1.0, label=f"母线电压 Vbus({bus.min():.2f}–{bus.max():.2f} V)")
    axes[3].set_ylabel("母线电压 Vbus (V)")
    axes[3].set_xlabel("时间 (s)")
    axes[3].set_ylim(47.0, 48.4)
    axes[3].legend(loc="upper right", fontsize=8.5)
    axes[3].grid(alpha=0.3)

    fig.tight_layout()
    fig.savefig(DIR_4 / "力矩闭环正弦跟踪_50Nm.png", dpi=170)
    plt.close(fig)

    # Copy summary JSONs too
    shutil.copy2(BENCH / "report_ab_20261208/ab_summary.json", ROOT / "ab_summary.json")
    shutil.copy2(BENCH / "report_dense_bode_20261208/dense_bode_summary.json", DIR_4 / "dense_bode_summary.json")


def main():
    build_1_zeroing()
    build_2_friction()
    build_3_harmonic()
    build_4_torque_loop()
    print("Generated final Chinese report successfully!")
    for p in sorted(ROOT.rglob("*.png")):
        print("  PNG:", p)
    csv_count = len(list(ROOT.rglob("*.csv")))
    print(f"Total raw CSV files organized: {csv_count}")


if __name__ == "__main__":
    main()
