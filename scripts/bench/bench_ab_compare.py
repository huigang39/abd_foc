import csv
import json
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np

plt.rcParams["axes.unicode_minus"] = False

BENCH = Path("project/NEO_75H_LD/bench")
OUT = BENCH / "report_ab_20261208"
OUT.mkdir(parents=True, exist_ok=True)


def load_run(name: str):
    d = BENCH / name
    rows = list(csv.DictReader((d / "samples.csv").open(encoding="utf-8")))
    watches = [w["name"] for w in json.loads((d / "watches.json").read_text(encoding="utf-8"))]
    t = np.array([float(r["host_s"]) for r in rows])
    t = t - t[0]
    phase = np.array([r["phase"] for r in rows])
    target_rpm = np.array([float(r["target_rpm"]) for r in rows])
    target_rad_s = target_rpm * 2 * np.pi / 60.0
    load = np.array([float(r["load_nm"]) for r in rows])
    em = np.array([float(r["electromagnetic_nm"]) for r in rows])
    iq = np.array([float(r["iq_a"]) for r in rows])
    speed = np.array([float(r["speed_rad_s"]) for r in rows])
    bus_v = np.array([float(r["bus_v"]) for r in rows])
    w_arr = np.array([[float(x) for x in r["watch_values"].split("|")] for r in rows])
    w = {name: w_arr[:, i] for i, name in enumerate(watches)}
    return {
        "t": t, "phase": phase, "target_rad_s": target_rad_s, "load": load,
        "em": em, "iq": iq, "speed": speed, "bus_v": bus_v, "w": w,
    }


def analyze_zeroing():
    name = "ab_zero_bidir_fresh_20261208"
    d = load_run(name)
    pb = json.loads((BENCH / name / "parameters_before.json").read_text(encoding="utf-8"))["entries"]
    zero_bidir = next(e["value"]["Float"] for e in pb if e["key"]["id"] == 0x6102)
    raw = d["w"]["drive.sample.frame.raw_load_torque_nm"]
    gain = -1.22

    # Take settled second half of unpowered rests after + and - spin
    pos_rest = np.where(d["phase"] == "pos_rest")[0]
    neg_rest = np.where(d["phase"] == "neg_rest")[0]
    raw_pos = float(np.mean(raw[pos_rest[len(pos_rest)//2:]]))
    raw_neg = float(np.mean(raw[neg_rest[len(neg_rest)//2:]]))
    raw_mid = 0.5 * (raw_pos + raw_neg)

    # Torque readings under the 3 zeroing methods
    t_bidir = d["load"]
    t_dpos = (raw - raw_pos) * gain
    t_dneg = (raw - raw_neg) * gain

    err_dpos_nm = (zero_bidir - raw_pos) * gain
    err_dneg_nm = (zero_bidir - raw_neg) * gain
    spread_nm = abs(raw_pos - raw_neg) * abs(gain)

    # Symmetry during constant + and - spins
    pos_spin = np.where(d["phase"] == "pos_const")[0]
    neg_spin = np.where(d["phase"] == "neg_const")[0]
    pos_s = pos_spin[len(pos_spin)//3:]
    neg_s = neg_spin[len(neg_spin)//3:]
    def spin_asym(arr):
        return float(0.5 * (np.mean(arr[pos_s]) + np.mean(arr[neg_s])))

    fig, axes = plt.subplots(3, 1, figsize=(12, 10))

    # Panel 1: Time domain comparison across +spin / +rest / -spin / -rest
    mask = d["t"] <= 12.6
    axes[0].plot(d["t"][mask], t_bidir[mask], label=f"Bidirectional Zero (zero={zero_bidir:.4f}, rest mid={(np.mean(t_bidir[pos_rest[len(pos_rest)//2:]])+np.mean(t_bidir[neg_rest[len(neg_rest)//2:]]))/2:+.3f} Nm)", linewidth=1.4, color="tab:green")
    axes[0].plot(d["t"][mask], t_dpos[mask], "--", label=f"Direct Zero after +stop (zero={raw_pos:.4f}, offset={err_dpos_nm:+.3f} Nm)", linewidth=1.1, color="tab:red")
    axes[0].plot(d["t"][mask], t_dneg[mask], ":", label=f"Direct Zero after -stop (zero={raw_neg:.4f}, offset={err_dneg_nm:+.3f} Nm)", linewidth=1.2, color="tab:blue")
    axes[0].axhline(0, color="black", linewidth=0.7, alpha=0.5)
    axes[0].axvspan(4.5, 6.5, color="gray", alpha=0.12, label="Unpowered rest (+stop / -stop)")
    axes[0].axvspan(10.5, 12.5, color="gray", alpha=0.12)
    axes[0].set_ylabel("Measured Torque (Nm)")
    axes[0].set_title("Torque Zeroing Comparison: Bidirectional (+ / - Averaging) vs Direct Static Zero")
    axes[0].legend(loc="upper right", fontsize=8)
    axes[0].grid(alpha=0.3)

    # Panel 2: Quantitative bias bar chart (rest midpoint + spin midpoint asymmetry)
    labels = ["Bidirectional\n(+ / - Avg)", "Direct Static\n(after +stop)", "Direct Static\n(after -stop)"]
    zero_bias = [
        float(0.5 * (np.mean(t_bidir[pos_rest[len(pos_rest)//2:]]) + np.mean(t_bidir[neg_rest[len(neg_rest)//2:]]))),
        float(0.5 * (np.mean(t_dpos[pos_rest[len(pos_rest)//2:]]) + np.mean(t_dpos[neg_rest[len(neg_rest)//2:]]))),
        float(0.5 * (np.mean(t_dneg[pos_rest[len(pos_rest)//2:]]) + np.mean(t_dneg[neg_rest[len(neg_rest)//2:]]))),
    ]
    spin_bias = [spin_asym(t_bidir), spin_asym(t_dpos), spin_asym(t_dneg)]
    x = np.arange(len(labels))
    w = 0.35
    b1 = axes[1].bar(x - w/2, [abs(v) for v in zero_bias], w, label="|Static Midpoint Bias| (Nm)", color="tab:orange")
    b2 = axes[1].bar(x + w/2, [abs(v) for v in spin_bias], w, label="|+/- Spin Midpoint Asymmetry| (Nm)", color="tab:purple")
    for bars in (b1, b2):
        for bar in bars:
            h = bar.get_height()
            axes[1].text(bar.get_x() + bar.get_width()/2, h + 0.008, f"{h:.3f}", ha="center", va="bottom", fontsize=9)
    axes[1].axhline(0.1, color="green", linestyle="--", linewidth=0.9, label="0.1 Nm Target")
    axes[1].set_xticks(x)
    axes[1].set_xticklabels(labels)
    axes[1].set_ylabel("Zero Offset Error (Nm)")
    axes[1].set_title(f"Residual Stiction Spread between +stop and -stop = {spread_nm:.3f} Nm (Direct Static Zeroing Fails ±0.1 Nm)")
    axes[1].legend(fontsize=8)
    axes[1].grid(axis="y", alpha=0.3)

    # Panel 3: Bus voltage & 3-phase currents
    ax3 = axes[2]
    ax3.plot(d["t"][mask], d["w"]["drive.sample.phase_a[0]"][mask], label="Ia (A)", alpha=0.8, linewidth=0.8)
    ax3.plot(d["t"][mask], d["w"]["drive.sample.phase_a[1]"][mask], label="Ib (A)", alpha=0.8, linewidth=0.8)
    ax3.plot(d["t"][mask], d["w"]["drive.sample.phase_a[2]"][mask], label="Ic (A)", alpha=0.8, linewidth=0.8)
    ax3.set_ylabel("Phase Current (A)")
    ax3.set_xlabel("Time (s)")
    ax3.legend(loc="upper left", fontsize=8, ncol=3)
    ax3.grid(alpha=0.3)
    ax3b = ax3.twinx()
    ax3b.plot(d["t"][mask], d["bus_v"][mask], color="black", alpha=0.6, linewidth=0.9, label=f"Bus V ({d['bus_v'].min():.2f}-{d['bus_v'].max():.2f}V)")
    ax3b.set_ylabel("Bus Voltage (V)")
    ax3b.legend(loc="upper right", fontsize=8)

    fig.tight_layout()
    fig.savefig(OUT / "compare_torque_zero.png", dpi=160)
    plt.close(fig)

    return {
        "zero_bidir": zero_bidir,
        "raw_pos_rest": raw_pos,
        "raw_neg_rest": raw_neg,
        "raw_midpoint": raw_mid,
        "stiction_spread_nm": spread_nm,
        "direct_pos_offset_nm": err_dpos_nm,
        "direct_neg_offset_nm": err_dneg_nm,
        "static_midpoint_bias_nm": {"bidir": zero_bias[0], "direct_pos": zero_bias[1], "direct_neg": zero_bias[2]},
        "spin_asymmetry_nm": {"bidir": spin_bias[0], "direct_pos": spin_bias[1], "direct_neg": spin_bias[2]},
    }


def analyze_friction():
    off = load_run("ab_fric_off_v2_20261208")
    on = load_run("ab_fric_on_v2_20261208")

    def metrics(d):
        sine = d["phase"] == "sine_rev"
        const = (d["phase"] == "pos_const") | (d["phase"] == "neg_const")
        err_sine = d["speed"][sine] - d["target_rad_s"][sine]
        eff_const = d["w"]["drive.control_timing.effort"][const]
        eff_sine = d["w"]["drive.control_timing.effort"][sine]
        fric_out = d["w"]["drive.torque.friction.output_nm"][sine]
        return {
            "sine_speed_rmse_rad_s": float(np.sqrt(np.mean(err_sine**2))),
            "sine_speed_max_err_rad_s": float(np.max(np.abs(err_sine))),
            "const_pid_effort_rms_nm": float(np.sqrt(np.mean(eff_const**2))),
            "sine_pid_effort_rms_nm": float(np.sqrt(np.mean(eff_sine**2))),
            "sine_pid_effort_max_nm": float(np.max(np.abs(eff_sine))),
            "fric_ff_rms_nm": float(np.sqrt(np.mean(fric_out**2))),
            "bus_v_range": [float(d["bus_v"].min()), float(d["bus_v"].max())],
        }

    m_off, m_on = metrics(off), metrics(on)

    fig, axes = plt.subplots(4, 1, figsize=(12, 12), sharex=True)

    # Panel 1: Velocity tracking (full 20s)
    axes[0].plot(off["t"], off["target_rad_s"], "k--", label="Target Speed (rad/s)", linewidth=1.2)
    axes[0].plot(off["t"], off["speed"], label="Friction Comp OFF", alpha=0.85, linewidth=1.0, color="tab:red")
    axes[0].plot(on["t"], on["speed"], label="Friction Comp ON", alpha=0.85, linewidth=1.0, color="tab:blue")
    axes[0].set_ylabel("Speed (rad/s)")
    axes[0].set_title("Friction Compensation A/B Comparison (±3 RPM Step Reversal & 0.25 Hz Sine Reversal)")
    axes[0].legend(loc="upper right", fontsize=8)
    axes[0].grid(alpha=0.3)

    # Panel 2: Speed tracking error
    axes[1].plot(off["t"], off["speed"] - off["target_rad_s"], label=f"OFF (sine RMSE={m_off['sine_speed_rmse_rad_s']:.4f}, max={m_off['sine_speed_max_err_rad_s']:.4f} rad/s)", color="tab:red", alpha=0.85, linewidth=0.9)
    axes[1].plot(on["t"], on["speed"] - on["target_rad_s"], label=f"ON  (sine RMSE={m_on['sine_speed_rmse_rad_s']:.4f}, max={m_on['sine_speed_max_err_rad_s']:.4f} rad/s)", color="tab:blue", alpha=0.85, linewidth=0.9)
    axes[1].set_ylabel("Speed Error (rad/s)")
    axes[1].legend(loc="upper right", fontsize=8)
    axes[1].grid(alpha=0.3)

    # Panel 3: Speed-loop PID feedback effort vs Friction feedforward
    axes[2].plot(off["t"], off["w"]["drive.control_timing.effort"], label=f"PID Feedback Effort OFF (sine RMS={m_off['sine_pid_effort_rms_nm']:.3f} Nm)", color="tab:red", alpha=0.85, linewidth=1.0)
    axes[2].plot(on["t"], on["w"]["drive.control_timing.effort"], label=f"PID Feedback Effort ON  (sine RMS={m_on['sine_pid_effort_rms_nm']:.3f} Nm)", color="tab:blue", alpha=0.85, linewidth=1.0)
    axes[2].plot(on["t"], on["w"]["drive.torque.friction.output_nm"], "--", label=f"Friction Feedforward ON (RMS={m_on['fric_ff_rms_nm']:.3f} Nm)", color="tab:green", linewidth=1.1)
    axes[2].set_ylabel("Torque Effort (Nm)")
    axes[2].legend(loc="upper right", fontsize=8)
    axes[2].grid(alpha=0.3)

    # Panel 4: Phase currents & bus voltage (ON run)
    axes[3].plot(on["t"], on["w"]["drive.sample.phase_a[0]"], label="Ia (ON)", alpha=0.8, linewidth=0.8)
    axes[3].plot(on["t"], on["w"]["drive.sample.phase_a[1]"], label="Ib (ON)", alpha=0.8, linewidth=0.8)
    axes[3].plot(on["t"], on["w"]["drive.sample.phase_a[2]"], label="Ic (ON)", alpha=0.8, linewidth=0.8)
    axes[3].set_ylabel("Phase Current (A)")
    axes[3].set_xlabel("Time (s)")
    axes[3].legend(loc="upper left", fontsize=8, ncol=3)
    axes[3].grid(alpha=0.3)
    ax4b = axes[3].twinx()
    ax4b.plot(on["t"], on["bus_v"], color="black", alpha=0.6, linewidth=0.9, label=f"Bus V ({m_on['bus_v_range'][0]:.2f}-{m_on['bus_v_range'][1]:.2f}V)")
    ax4b.set_ylabel("Bus Voltage (V)")
    ax4b.legend(loc="upper right", fontsize=8)

    fig.tight_layout()
    fig.savefig(OUT / "compare_friction_comp.png", dpi=160)
    plt.close(fig)

    return {"off": m_off, "on": m_on}


def analyze_harmonic():
    off = load_run("ab_harm_off_v2_20261208")
    on = load_run("ab_harm_on_v2_20261208")

    def prep(d):
        # Steady constant spin segment (skip first 1.5s ramp)
        m = (d["phase"] == "const_spin") & (d["t"] >= 2.0) & (d["t"] <= 12.0)
        t = d["t"][m] - d["t"][m][0]
        load = d["load"][m]
        load_ac = load - np.mean(load)
        ang = np.unwrap(d["w"]["drive.sample.frame.motor_angle_rad"][m])
        ang = np.abs(ang - ang[0])
        # Ensure monotonically increasing for interpolation
        order_idx = np.argsort(ang)
        ang_s, load_s = ang[order_idx], load_ac[order_idx]
        n_pts = 4096
        ang_u = np.linspace(0, ang_s[-1], n_pts)
        load_u = np.interp(ang_u, ang_s, load_s)
        d_rev = (ang_u[1] - ang_u[0]) / (2 * np.pi)
        orders = np.fft.rfftfreq(n_pts, d=d_rev)
        spec = np.abs(np.fft.rfft(load_u * np.hanning(n_pts))) * 4.0 / n_pts  # amplitude in Nm

        # Phase-fold into 0..360 deg (72 bins)
        deg = np.rad2deg(ang % (2 * np.pi))
        bins = np.linspace(0, 360, 73)
        centers = 0.5 * (bins[:-1] + bins[1:])
        folded = np.array([np.mean(load_ac[(deg >= bins[i]) & (deg < bins[i+1])]) for i in range(72)])

        def peak_near(order_target):
            idx = (orders >= order_target - 0.25) & (orders <= order_target + 0.25)
            return float(np.max(spec[idx])) if np.any(idx) else 0.0

        return {
            "t": t, "load_ac": load_ac, "centers": centers, "folded": folded,
            "orders": orders, "spec": spec,
            "revs": float(ang[-1] / (2 * np.pi)),
            "rms_nm": float(np.sqrt(np.mean(load_ac**2))),
            "p2p_nm": float(np.ptp(load_ac)),
            "folded_p2p_nm": float(np.ptp(folded)),
            "order_1x_nm": peak_near(1.0),
            "order_2x_nm": peak_near(2.0),
            "order_4x_nm": peak_near(4.0),
            "bus_v": d["bus_v"][m],
            "ia": d["w"]["drive.sample.phase_a[0]"][m],
            "ib": d["w"]["drive.sample.phase_a[1]"][m],
            "ic": d["w"]["drive.sample.phase_a[2]"][m],
        }

    p_off, p_on = prep(off), prep(on)

    fig, axes = plt.subplots(4, 1, figsize=(12, 12))

    # Panel 1: Time-domain AC torque ripple
    axes[0].plot(p_off["t"], p_off["load_ac"], label=f"Harmonic Comp OFF (RMS={p_off['rms_nm']:.4f} Nm, P2P={p_off['p2p_nm']:.4f} Nm)", color="tab:red", alpha=0.8, linewidth=0.9)
    axes[0].plot(p_on["t"], p_on["load_ac"], label=f"Harmonic Comp ON  (RMS={p_on['rms_nm']:.4f} Nm, P2P={p_on['p2p_nm']:.4f} Nm)", color="tab:blue", alpha=0.85, linewidth=0.9)
    axes[0].set_ylabel("Torque Ripple AC (Nm)")
    axes[0].set_xlabel("Time (s)")
    axes[0].set_title(f"Harmonic / Torque Ripple Compensation A/B Comparison (1.5 RPM, ~{p_off['revs']:.1f} Motor Revs)")
    axes[0].legend(loc="upper right", fontsize=8)
    axes[0].grid(alpha=0.3)

    # Panel 2: Phase-folded vs motor angle (0..360 deg)
    axes[1].plot(p_off["centers"], p_off["folded"], "o-", markersize=3, label=f"OFF (Folded P2P={p_off['folded_p2p_nm']:.4f} Nm)", color="tab:red")
    axes[1].plot(p_on["centers"], p_on["folded"], "s-", markersize=3, label=f"ON  (Folded P2P={p_on['folded_p2p_nm']:.4f} Nm)", color="tab:blue")
    axes[1].set_ylabel("Mean Ripple (Nm)")
    axes[1].set_xlabel("Motor Mechanical Angle (deg)")
    axes[1].set_xlim(0, 360)
    axes[1].legend(loc="upper right", fontsize=8)
    axes[1].grid(alpha=0.3)

    # Panel 3: Motor-revolution order spectrum (0..10x)
    om = p_off["orders"] <= 10.0
    axes[2].plot(p_off["orders"][om], p_off["spec"][om], label=f"OFF (2x={p_off['order_2x_nm']:.4f} Nm, 1x={p_off['order_1x_nm']:.4f} Nm)", color="tab:red", linewidth=1.2)
    axes[2].plot(p_on["orders"][om], p_on["spec"][om], label=f"ON  (2x={p_on['order_2x_nm']:.4f} Nm, 1x={p_on['order_1x_nm']:.4f} Nm)", color="tab:blue", linewidth=1.2)
    axes[2].set_ylabel("Harmonic Amplitude (Nm)")
    axes[2].set_xlabel("Order (cycles per motor revolution)")
    axes[2].set_xlim(0, 10)
    axes[2].legend(loc="upper right", fontsize=8)
    axes[2].grid(alpha=0.3)

    # Panel 4: Phase currents & bus voltage
    axes[3].plot(p_on["t"], p_on["ia"], label="Ia (ON)", alpha=0.8, linewidth=0.8)
    axes[3].plot(p_on["t"], p_on["ib"], label="Ib (ON)", alpha=0.8, linewidth=0.8)
    axes[3].plot(p_on["t"], p_on["ic"], label="Ic (ON)", alpha=0.8, linewidth=0.8)
    axes[3].set_ylabel("Phase Current (A)")
    axes[3].set_xlabel("Time (s)")
    axes[3].legend(loc="upper left", fontsize=8, ncol=3)
    axes[3].grid(alpha=0.3)
    ax4b = axes[3].twinx()
    ax4b.plot(p_on["t"], p_on["bus_v"], color="black", alpha=0.6, linewidth=0.9, label=f"Bus V ({p_on['bus_v'].min():.2f}-{p_on['bus_v'].max():.2f}V)")
    ax4b.set_ylabel("Bus Voltage (V)")
    ax4b.legend(loc="upper right", fontsize=8)

    fig.tight_layout()
    fig.savefig(OUT / "compare_harmonic_comp.png", dpi=160)
    plt.close(fig)

    return {
        "off": {k: p_off[k] for k in ("revs", "rms_nm", "p2p_nm", "folded_p2p_nm", "order_1x_nm", "order_2x_nm", "order_4x_nm")},
        "on": {k: p_on[k] for k in ("revs", "rms_nm", "p2p_nm", "folded_p2p_nm", "order_1x_nm", "order_2x_nm", "order_4x_nm")},
    }


def main():
    summary = {
        "zeroing": analyze_zeroing(),
        "friction": analyze_friction(),
        "harmonic": analyze_harmonic(),
    }
    (OUT / "ab_summary.json").write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
