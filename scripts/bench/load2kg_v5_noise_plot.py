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
    ap.add_argument('--dir', required=True)
    ap.add_argument('--sin-nm', type=float, default=11.20)
    ap.add_argument('--kd', type=float, default=1.20)
    ap.add_argument('--label', required=True)
    ap.add_argument('--out', required=True)
    args = ap.parse_args()

    df = pd.read_csv(f'{args.dir}/samples.csv')
    d = df[df['phase'] == 'active'].copy()
    t = d['host_s'].values
    dt = np.diff(t)
    fs = 1.0 / np.median(dt)
    spd = d['speed_rad_s'].values
    load = d['load_nm'].values
    tgt = d['target_nm'].values
    ref = tgt - args.kd * spd
    err = load - ref
    b, a = butter(2, 25.0 / (0.5 * fs), btype='high')
    hf = filtfilt(b, a, load)
    d['ref_nm'] = ref
    d['err_nm'] = err
    d['hf_nm'] = hf

    mov = d[d['speed_rad_s'].abs() > 0.2]

    best_drag_t0, best_drag_score = 5.0, -1.0
    for t0 in np.arange(0.0, t.max() - 20.5, 1.0):
        s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 20.0)]
        if len(s) < 500:
            continue
        sc = (s['speed_rad_s'].abs() > 0.2).mean() * (s['load_nm'].max() - s['load_nm'].min())
        if sc > best_drag_score:
            best_drag_score = sc
            best_drag_t0 = t0

    best_hov = None
    for t0 in np.arange(0.0, t.max() - 6.0, 1.0):
        s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 6.0)]
        if len(s) < 500:
            continue
        if s['speed_rad_s'].abs().max() < 0.05:
            if best_hov is None or abs(s['load_nm'].mean()) > abs(best_hov[1]):
                best_hov = (t0, s['load_nm'].mean())
    if best_hov is None:
        best_hov = (0.0, 0.0)
        best_w = 1e9
        for t0 in np.arange(0.0, t.max() - 6.0, 1.0):
            s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 6.0)]
            wm = s['speed_rad_s'].abs().max()
            if wm < best_w:
                best_w = wm
                best_hov = (t0, s['load_nm'].mean())

    drag = d[(d['host_s'] >= best_drag_t0) & (d['host_s'] <= best_drag_t0 + 20.0)]
    hov = d[(d['host_s'] >= best_hov[0]) & (d['host_s'] <= best_hov[0] + 6.0)]

    def band_stats(sig, fs_s):
        y = sig - np.mean(sig)
        f = np.fft.rfftfreq(len(y), 1.0 / fs_s)
        mag = np.abs(np.fft.rfft(y)) * 2.0 / len(y)
        out = {}
        for lo, hi in [(1, 10), (10, 25), (25, 50), (50, 90), (90, 200)]:
            m = (f >= lo) & (f < hi)
            out[f'{lo}-{hi}Hz'] = np.sqrt(np.sum(mag[m]**2) / 2.0) if m.sum() else 0.0
        return out

    bs_drag = band_stats(drag['err_nm'].values, fs)
    bs_hov = band_stats(hov['load_nm'].values, fs)
    dp_hov = np.degrees(hov['position_rad'].iloc[-1] - hov['position_rad'].iloc[0])
    print(f'=== {args.label} (fs={fs:.0f} Hz) ===')
    print(f"All moving ({len(mov)} pts, {len(mov)/len(d)*100:.1f}%): err_RMS={np.sqrt(np.mean(mov['err_nm']**2)):.3f} Nm, p95|err|={np.percentile(np.abs(mov['err_nm']),95):.3f} Nm, max|err|={mov['err_nm'].abs().max():.2f} Nm, HF(>25Hz)_RMS={mov['hf_nm'].std():.3f} Nm, HF_p95={np.percentile(np.abs(mov['hf_nm']),95):.3f} Nm")
    print(f"Drag window ({best_drag_t0:.0f}..{best_drag_t0+20:.0f}s): err_RMS={np.sqrt(np.mean(drag['err_nm']**2)):.3f} Nm, p95|err|={np.percentile(np.abs(drag['err_nm']),95):.3f} Nm, HF(>25Hz)_RMS={drag['hf_nm'].std():.3f} Nm")
    print('  Drag err bands:', {k: round(v, 4) for k, v in bs_drag.items()})
    print(f"Hover window ({best_hov[0]:.0f}..{best_hov[0]+6:.0f}s, dp={dp_hov:+.2f}deg): load_mean={hov['load_nm'].mean():.3f} Nm, load_std={hov['load_nm'].std():.4f} Nm, p2p={hov['load_nm'].max()-hov['load_nm'].min():.3f} Nm, HF(>25Hz)_RMS={hov['hf_nm'].std():.4f} Nm")
    print('  Hover noise bands:', {k: round(v, 4) for k, v in bs_hov.items()})

    fig, axes = plt.subplots(4, 1, figsize=(13, 12.5))

    axes[0].plot(t, ref, color='#1f77b4', lw=1.2, alpha=0.9, label=f'参考力矩({args.sin_nm:.2f}·sinθ - {args.kd:.2f}·ω)')
    axes[0].plot(t, load, color='#ff7f0e', lw=0.8, alpha=0.85, label='实测输出力矩 (Nm)')
    axes[0].axvspan(best_drag_t0, best_drag_t0 + 20, color='#ffebcc', alpha=0.35, label=f'拖动分析段 ({best_drag_t0:.0f}–{best_drag_t0+20:.0f} s)')
    axes[0].axvspan(best_hov[0], best_hov[0] + 6, color='#d9f2d9', alpha=0.45, label=f'悬停分析段 ({best_hov[0]:.0f}–{best_hov[0]+6:.0f} s, dp={dp_hov:+.2f} deg)')
    axes[0].set_title(f'2 kg 负载 — {args.label}(采样/前馈 {fs:.0f} Hz): 60 秒全景')
    axes[0].set_ylabel('力矩 (Nm)')
    axes[0].set_xlabel('时间 (s)')
    axes[0].legend(loc='upper right', ncol=2)
    axes[0].grid(True, alpha=0.3)

    axes[1].plot(drag['host_s'], drag['err_nm'], color='#2ca02c', lw=1.0, alpha=0.9,
                 label=f"总力矩误差(实测 - 参考): RMS = {np.sqrt(np.mean(drag['err_nm']**2)):.3f} Nm, 95%上界 = {np.percentile(np.abs(drag['err_nm']),95):.2f} Nm")
    axes[1].plot(drag['host_s'], drag['hf_nm'], color='#1f77b4', lw=0.85, alpha=0.85,
                 label=f"纯高频噪声(>25 Hz): RMS = {drag['hf_nm'].std():.3f} Nm, 95%上界 = {np.percentile(np.abs(drag['hf_nm']),95):.2f} Nm")
    axes[1].axhline(0.5, color='#d62728', ls=':', lw=1.0, alpha=0.7, label='±0.5 Nm 目标线')
    axes[1].axhline(-0.5, color='#d62728', ls=':', lw=1.0, alpha=0.7)
    axes[1].axhline(0, color='gray', ls='--', lw=0.7)
    axes[1].set_title(f'拖动段({best_drag_t0:.0f}–{best_drag_t0+20:.0f} s, 最高速度 {drag["speed_rad_s"].abs().max():.2f} rad/s): 力矩误差与高频噪声波形')
    axes[1].set_ylabel('波动幅值 (Nm)')
    axes[1].set_xlabel('时间 (s)')
    axes[1].legend(loc='upper right')
    axes[1].grid(True, alpha=0.3)

    h_zero = hov['load_nm'].values - hov['load_nm'].mean()
    axes[2].plot(hov['host_s'], h_zero, color='#ff7f0e', lw=0.9, alpha=0.9,
                 label=f"悬停力矩波动(均值 {hov['load_nm'].mean():.2f} Nm): 标准差 = {hov['load_nm'].std():.4f} Nm, 峰峰值 = {hov['load_nm'].max()-hov['load_nm'].min():.3f} Nm")
    axes[2].plot(hov['host_s'], hov['hf_nm'], color='#1f77b4', lw=0.8, alpha=0.8,
                 label=f"悬停高频噪声(>25 Hz): RMS = {hov['hf_nm'].std():.4f} Nm")
    axes[2].axhline(0, color='gray', ls='--', lw=0.7)
    axes[2].set_title(f'悬停段({best_hov[0]:.0f}–{best_hov[0]+6:.0f} s, 位移 {dp_hov:+.2f} deg): 静态力矩本底噪声')
    axes[2].set_ylabel('力矩波动 (Nm)')
    axes[2].set_xlabel('时间 (s)')
    axes[2].set_ylim(-0.35, 0.35)
    axes[2].legend(loc='upper right')
    axes[2].grid(True, alpha=0.3)

    for sig, fs_s, lbl, col, lw in [
        (drag['err_nm'].values, fs, f'拖动段力矩误差({best_drag_t0:.0f}–{best_drag_t0+20:.0f} s)', '#1f77b4', 1.8),
        (hov['load_nm'].values, fs, f'悬停段力矩噪声({best_hov[0]:.0f}–{best_hov[0]+6:.0f} s)', '#2ca02c', 1.6),
    ]:
        y = sig - np.mean(sig)
        f = np.fft.rfftfreq(len(y), 1.0 / fs_s)
        psd = (np.abs(np.fft.rfft(y))**2) / (len(y) * fs_s) * 2.0
        win = max(3, int(round(1.0 / (f[1] - f[0]))))
        asd = np.sqrt(np.convolve(psd, np.ones(win) / win, mode='same'))
        m = (f >= 1.0) & (f <= 195.0)
        axes[3].plot(f[m], asd[m], color=col, lw=lw, label=lbl)
    axes[3].set_title('全频段力矩噪声频谱密度(1–195 Hz): 拖动段 vs 悬停段')
    axes[3].set_ylabel('幅值谱密度 (Nm/√Hz)')
    axes[3].set_xlabel('频率 (Hz)')
    axes[3].legend(loc='upper right')
    axes[3].grid(True, alpha=0.3)

    plt.tight_layout()
    plt.savefig(args.out, dpi=150)
    print('Saved:', args.out)


if __name__ == '__main__':
    main()
