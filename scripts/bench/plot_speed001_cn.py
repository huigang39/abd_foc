import pandas as pd
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from scipy.signal import butter, filtfilt

plt.rcParams['font.sans-serif'] = ['Microsoft YaHei', 'SimHei', 'Arial Unicode MS']
plt.rcParams['axes.unicode_minus'] = False


def load_run(path):
    df = pd.read_csv(path)
    d = df[df['phase'] == 'const_spin'].copy()
    t = d['host_s'].values
    d = d[(t >= t[0] + 1.5) & (t <= t[-1] - 0.5)].copy()
    t = d['host_s'].values - d['host_s'].values[0]
    dt = float(np.median(np.diff(t)))
    fs = 1.0 / dt
    th = d['output_position_rad'].values
    X = np.column_stack([np.sin(th), np.cos(th), np.ones_like(th)])
    load = d['load_nm'].values
    res = load - X @ np.linalg.lstsq(X, load, rcond=None)[0]
    b20, a20 = butter(2, 20.0 / (0.5 * fs), btype='low')
    res20 = filtfilt(b20, a20, res)
    w = d['speed_rad_s'].values
    return {
        't': t, 'fs': fs, 'w': w, 'w_target': float(d['target_rpm'].iloc[0]) * 2.0 * np.pi / 60.0,
        'res': res, 'res20': res20,
    }


def main():
    r_soft = load_run('project/NEO_75H_LD/bench/load2kg_v13_speed001_r1/samples.csv')
    r_stiff8 = load_run('project/NEO_75H_LD/bench/load2kg_v13_stiffspeed_001/samples.csv')
    r_stiff200 = load_run('project/NEO_75H_LD/bench/load2kg_v13_wb200_stiffspeed_001/samples.csv')

    fig, axes = plt.subplots(4, 1, figsize=(13, 14.0))

    # Panel 1: Speed fluctuation comparison (Soft vs Stiff)
    ax = axes[0]
    ax.plot(r_soft['t'], np.abs(r_soft['w']), color='#ff7f0e', lw=1.0, alpha=0.85,
            label=f"默认软速度环 (Kp=5, Ki=10): 均值 {abs(r_soft['w'].mean()):.5f}, 标准差 {r_soft['w'].std():.5f}, 峰峰值 {r_soft['w'].max()-r_soft['w'].min():.4f} rad/s")
    ax.plot(r_stiff8['t'], np.abs(r_stiff8['w']), color='#1f77b4', lw=1.15, alpha=0.9,
            label=f"调硬速度环 v13 8Hz (Kp=30, Ki=150): 均值 {abs(r_stiff8['w'].mean()):.5f}, 标准差 {r_stiff8['w'].std():.5f}, 峰峰值 {r_stiff8['w'].max()-r_stiff8['w'].min():.4f} rad/s")
    ax.plot(r_stiff200['t'], np.abs(r_stiff200['w']), color='#2ca02c', lw=1.1, alpha=0.85,
            label=f"调硬速度环 宽带200Hz (Kp=30, Ki=150): 均值 {abs(r_stiff200['w'].mean()):.5f}, 标准差 {r_stiff200['w'].std():.5f}, 峰峰值 {r_stiff200['w'].max()-r_stiff200['w'].min():.4f} rad/s")
    ax.axhline(0.01, color='#d62728', ls='--', lw=1.0, alpha=0.8, label='目标转速 |ω| = 0.010 rad/s')
    ax.set_title('2 kg 负载主动 0.01 rad/s — 速度波动对比(默认软速度环 vs 调硬速度环)')
    ax.set_ylabel('实测转速幅值 |ω| (rad/s)')
    ax.set_xlabel('时间 (s)')
    ax.legend(loc='upper right', fontsize=8.8)
    ax.grid(True, alpha=0.3)

    # Panel 2: Stiff speed v13 (0x6401=8Hz, 0x6B=0) torque ripple + speed
    ax = axes[1]
    p2p8 = r_stiff8['res20'].max() - r_stiff8['res20'].min()
    p2p8_raw = r_stiff8['res'].max() - r_stiff8['res'].min()
    ax.plot(r_stiff8['t'], r_stiff8['res'], color='#ff7f0e', lw=0.75, alpha=0.5,
            label=f"原始去重力波动: P2P = {p2p8_raw:.3f} Nm, RMS = {r_stiff8['res'].std():.4f} Nm")
    ax.plot(r_stiff8['t'], r_stiff8['res20'], color='#1f77b4', lw=1.3,
            label=f"20 Hz 低通后: P2P = {p2p8:.3f} Nm, RMS = {r_stiff8['res20'].std():.4f} Nm(较软速度环 0.285 Nm 降 {(1-p2p8/0.2846)*100:.1f}%)")
    ax.axhline(r_stiff8['res20'].max(), color='#d62728', ls=':', lw=1.0, alpha=0.8,
               label=f"实测 20 Hz 峰峰值边界(P2P = {p2p8:.3f} Nm)")
    ax.axhline(r_stiff8['res20'].min(), color='#d62728', ls=':', lw=1.0, alpha=0.8)
    ax.axhline(0, color='gray', ls='--', lw=0.7)
    ax.set_title('调硬速度环 + v13(力矩闭环开, 0x6401 = 8 Hz, 0x6B = 0): 力矩波动')
    ax.set_ylabel('力矩波动 (Nm)')
    ax.set_xlabel('时间 (s)')
    ax.legend(loc='upper right', fontsize=9)
    ax.grid(True, alpha=0.3)

    # Panel 3: Stiff speed wideband 200Hz (0x6401=200Hz, 0x6B=0) torque ripple
    ax = axes[2]
    p2p200 = r_stiff200['res20'].max() - r_stiff200['res20'].min()
    p2p200_raw = r_stiff200['res'].max() - r_stiff200['res'].min()
    ax.plot(r_stiff200['t'], r_stiff200['res'], color='#ff7f0e', lw=0.75, alpha=0.5,
            label=f"原始去重力波动: P2P = {p2p200_raw:.3f} Nm, RMS = {r_stiff200['res'].std():.4f} Nm")
    ax.plot(r_stiff200['t'], r_stiff200['res20'], color='#2ca02c', lw=1.3,
            label=f"20 Hz 低通后: P2P = {p2p200:.3f} Nm, RMS = {r_stiff200['res20'].std():.4f} Nm(无 8 Hz 低通延迟)")
    ax.axhline(r_stiff200['res20'].max(), color='#d62728', ls=':', lw=1.0, alpha=0.8,
               label=f"实测 20 Hz 峰峰值边界(P2P = {p2p200:.3f} Nm)")
    ax.axhline(r_stiff200['res20'].min(), color='#d62728', ls=':', lw=1.0, alpha=0.8)
    ax.axhline(0, color='gray', ls='--', lw=0.7)
    ax.set_title('调硬速度环 + 宽带对照(力矩闭环开, 0x6401 = 200 Hz, 0x6B = 0): 力矩波动')
    ax.set_ylabel('力矩波动 (Nm)')
    ax.set_xlabel('时间 (s)')
    ax.legend(loc='upper right', fontsize=9)
    ax.grid(True, alpha=0.3)

    # Panel 4: Spectrum 0.3..60 Hz
    ax = axes[3]
    for sig, fs_s, lbl, col in [
        (r_soft['res'], r_soft['fs'], '软速度环 v13 8Hz(Kp=5, Ki=10)', '#ff7f0e'),
        (r_stiff8['res'], r_stiff8['fs'], '硬速度环 v13 8Hz(Kp=30, Ki=150)', '#1f77b4'),
        (r_stiff200['res'], r_stiff200['fs'], '硬速度环 宽带200Hz(Kp=30, Ki=150)', '#2ca02c'),
    ]:
        y = sig - np.mean(sig)
        f = np.fft.rfftfreq(len(y), 1.0 / fs_s)
        psd = (np.abs(np.fft.rfft(y))**2) / (len(y) * fs_s) * 2.0
        win = max(3, int(round(0.5 / (f[1] - f[0]))))
        asd = np.sqrt(np.convolve(psd, np.ones(win) / win, mode='same'))
        m = (f >= 0.3) & (f <= 60.0)
        ax.plot(f[m], asd[m], color=col, lw=1.5, label=lbl)
    ax.set_title('主动 0.01 rad/s 力矩波动频谱密度(0.3–60 Hz): 软速度环 vs 硬速度环')
    ax.set_ylabel('幅值谱密度 (Nm/√Hz)')
    ax.set_xlabel('频率 (Hz)')
    ax.legend(loc='upper right', fontsize=9)
    ax.grid(True, alpha=0.3)

    plt.tight_layout()
    out = 'project/NEO_75H_LD/bench/load2kg_v13_stiffspeed_001/load2kg_speed001_stiff_compare_cn.png'
    plt.savefig(out, dpi=150)
    print('Saved:', out)
    for name, r in [('soft_8Hz', r_soft), ('stiff_8Hz', r_stiff8), ('stiff_200Hz', r_stiff200)]:
        print(f"{name:12s}: |w|_mean={abs(r['w'].mean()):.5f}, w_std={r['w'].std():.5f}, w_p2p={r['w'].max()-r['w'].min():.5f}, 20Hz_P2P={r['res20'].max()-r['res20'].min():.4f}, 20Hz_RMS={r['res20'].std():.4f}")


if __name__ == '__main__':
    main()
