import argparse
import pandas as pd
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from scipy.signal import butter, filtfilt

plt.rcParams['font.sans-serif'] = ['Microsoft YaHei', 'SimHei', 'Arial Unicode MS']
plt.rcParams['axes.unicode_minus'] = False


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--dir', default='project/NEO_75H_LD/bench/load2kg_v13_smooth001_30s')
    ap.add_argument('--out', default='project/NEO_75H_LD/bench/load2kg_v13_smooth001_30s/load2kg_smooth001_30s_cn.png')
    ap.add_argument('--title', default='2 kg 负载主动 0.01 rad/s 恒速运行(30 秒, v13 力矩闭环, 0x6B = 0)')
    ap.add_argument('--speed-title', default='稳态转速波动')
    args = ap.parse_args()

    df = pd.read_csv(f'{args.dir}/samples.csv')
    d = df[df['phase'] == 'const_spin'].copy()
    t_all = d['host_s'].values
    d = d[(t_all >= t_all[0] + 1.5) & (t_all <= t_all[-1] - 0.5)].copy()
    t = d['host_s'].values - d['host_s'].values[0]
    dt = float(np.median(np.diff(t)))
    fs = 1.0 / dt

    th = d['output_position_rad'].values
    pos_deg = np.degrees(th - th[0])
    load = d['load_nm'].values
    w = d['speed_rad_s'].values
    w_tgt = float(d['target_rpm'].iloc[0]) * 2.0 * np.pi / 60.0

    # Detrend smooth gravity curve sin/cos + const
    X = np.column_stack([np.sin(th), np.cos(th), np.ones_like(th)])
    grav_fit = X @ np.linalg.lstsq(X, load, rcond=None)[0]
    res = load - grav_fit

    b20, a20 = butter(2, 20.0 / (0.5 * fs), btype='low')
    res20 = filtfilt(b20, a20, res)

    p2p_raw = float(res.max() - res.min())
    p2p_20 = float(res20.max() - res20.min())
    w_p2p = float(w.max() - w.min())
    w_std = float(w.std())

    print(f'n={len(d)}, dur={t[-1]:.1f}s, fs={fs:.1f}Hz, faults={df.faults.max()}, span={pos_deg[-1]:+.2f}deg')
    print(f'speed: mean={w.mean():+.5f}, std={w_std:.5f}, P2P={w_p2p:.5f} rad/s (target={w_tgt:+.5f})')
    print(f'raw detrend:   P2P={p2p_raw:.4f} Nm, RMS={res.std():.4f} Nm')
    print(f'20Hz LP:       P2P={p2p_20:.4f} Nm, RMS={res20.std():.4f} Nm')

    fig, axes = plt.subplots(4, 1, figsize=(13, 13.5))

    # Panel 1: Output torque & angle overview
    ax = axes[0]
    ax.plot(t, load, color='#ff7f0e', lw=1.0, label='实测输出力矩 (Nm)')
    ax.plot(t, grav_fit, color='#1f77b4', lw=1.1, ls='--', alpha=0.85, label='重力拟合基准 (Nm)')
    axr = ax.twinx()
    axr.plot(t, pos_deg, color='#2ca02c', lw=1.0, alpha=0.7, label='累计转角 (°)')
    axr.set_ylabel('累计转角 (°)', color='#2ca02c')
    ax.set_title(args.title)
    ax.set_ylabel('输出力矩 (Nm)')
    ax.set_xlabel('时间 (s)')
    ax.legend(loc='upper left', fontsize=9)
    ax.grid(True, alpha=0.3)

    # Panel 2: Speed fluctuation
    ax = axes[1]
    ax.plot(t, w, color='#1f77b4', lw=1.0,
            label=f'实测转速: 均值 {w.mean():+.5f} rad/s, 标准差 {w_std:.5f} rad/s, 峰峰值 {w_p2p:.4f} rad/s')
    ax.axhline(w_tgt, color='#d62728', ls='--', lw=1.0, alpha=0.85, label=f'目标转速 {w_tgt:+.4f} rad/s')
    ax.set_title(args.speed_title)
    ax.set_ylabel('转速 (rad/s)')
    ax.set_xlabel('时间 (s)')
    ax.legend(loc='upper right', fontsize=9)
    ax.grid(True, alpha=0.3)

    # Panel 3: Detrended torque ripple (raw + 20Hz LP)
    ax = axes[2]
    ax.plot(t, res, color='#ff7f0e', lw=0.75, alpha=0.5,
            label=f'原始去重力波动: 峰峰值 = {p2p_raw:.3f} Nm, RMS = {res.std():.4f} Nm')
    ax.plot(t, res20, color='#1f77b4', lw=1.25,
            label=f'20 Hz 低通后: 峰峰值 = {p2p_20:.3f} Nm, RMS = {res20.std():.4f} Nm')
    ax.axhline(res20.max(), color='#d62728', ls=':', lw=1.1, alpha=0.85,
               label=f'实测 20 Hz 峰峰值边界(峰峰值 = {p2p_20:.3f} Nm)')
    ax.axhline(res20.min(), color='#d62728', ls=':', lw=1.1, alpha=0.85)
    ax.axhline(0, color='gray', ls='--', lw=0.7)
    ym = max(float(np.max(np.abs(res))), 0.02) * 1.25
    ax.set_ylim(-ym, ym)
    ax.set_title('去重力后输出力矩波动(原始 vs 20 Hz 低通)')
    ax.set_ylabel('力矩波动 (Nm)')
    ax.set_xlabel('时间 (s)')
    ax.legend(loc='upper right', fontsize=9)
    ax.grid(True, alpha=0.3)

    # Panel 4: Torque & speed fluctuation spectrum (0.3..100 Hz)
    ax = axes[3]
    y_t = res - np.mean(res)
    f = np.fft.rfftfreq(len(y_t), dt)
    psd_t = (np.abs(np.fft.rfft(y_t))**2) / (len(y_t) * fs) * 2.0
    win = max(3, int(round(0.4 / (f[1] - f[0]))))
    asd_t = np.sqrt(np.convolve(psd_t, np.ones(win) / win, mode='same'))
    m = (f >= 0.3) & (f <= 100.0)
    ax.plot(f[m], asd_t[m], color='#1f77b4', lw=1.5, label='输出力矩波动幅值谱 (Nm/√Hz)')
    ax.set_ylabel('力矩谱密度 (Nm/√Hz)', color='#1f77b4')
    axr4 = ax.twinx()
    y_w = w - np.mean(w)
    psd_w = (np.abs(np.fft.rfft(y_w))**2) / (len(y_w) * fs) * 2.0
    asd_w = np.sqrt(np.convolve(psd_w, np.ones(win) / win, mode='same'))
    axr4.plot(f[m], asd_w[m], color='#9467bd', lw=1.2, alpha=0.75, label='转速波动幅值谱 (rad/s/√Hz)')
    axr4.set_ylabel('转速谱密度 (rad/s/√Hz)', color='#9467bd')
    ax.set_title('力矩与转速波动频谱密度(0.3–100 Hz)')
    ax.set_xlabel('频率 (Hz)')
    lines1, lbls1 = ax.get_legend_handles_labels()
    lines2, lbls2 = axr4.get_legend_handles_labels()
    ax.legend(lines1 + lines2, lbls1 + lbls2, loc='upper right', fontsize=9)
    ax.grid(True, alpha=0.3)

    plt.tight_layout()
    plt.savefig(args.out, dpi=150)
    print('Saved:', args.out)


if __name__ == '__main__':
    main()
