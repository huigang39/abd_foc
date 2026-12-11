import pandas as pd
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from scipy.signal import butter, filtfilt

plt.rcParams['font.sans-serif'] = ['Microsoft YaHei', 'SimHei', 'Arial Unicode MS']
plt.rcParams['axes.unicode_minus'] = False


def main():
    df = pd.read_csv('project/NEO_75H_LD/bench/load2kg_pd_v4b_sin1100_60s/samples.csv')
    d = df[df['phase'] == 'active'].copy()
    t = d['host_s'].values
    fs = 1.0 / np.median(np.diff(t))
    spd = d['speed_rad_s'].values
    load = d['load_nm'].values
    tgt = d['target_nm'].values
    ref = tgt - 1.2 * spd
    err = load - ref
    b, a = butter(2, 25.0 / (0.5 * fs), btype='high')
    hf = filtfilt(b, a, load)
    d['ref_nm'] = ref
    d['err_nm'] = err
    d['hf_nm'] = hf

    # Old CST baseline for spectrum comparison
    df_old = pd.read_csv('project/NEO_75H_LD/bench/load2kg_base_v2_damp115_90s/samples.csv')
    d_old = df_old[df_old['phase'] == 'active'].copy()
    fs_old = 1.0 / np.median(np.diff(d_old['host_s'].values))
    err_old = d_old['load_nm'].values - d_old['target_nm'].values

    # Quantify moving vs horizontal hover (44..56s)
    mov = d[d['speed_rad_s'].abs() > 0.2]
    hov = d[(d['host_s'] >= 44.0) & (d['host_s'] <= 56.0)]

    # Band RMS on moving (20..40s active drag) and hover (44..56s)
    drag = d[(d['host_s'] >= 20.0) & (d['host_s'] <= 40.0)]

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
    print(f'=== v4b (957 Hz) Quantified Noise & Fluctuation ===')
    print(f"Active drag (20..40s): err_RMS={np.sqrt(np.mean(drag['err_nm']**2)):.3f} Nm, p95|err|={np.percentile(np.abs(drag['err_nm']),95):.3f} Nm, HF(>25Hz)_RMS={drag['hf_nm'].std():.3f} Nm, HF_p95={np.percentile(np.abs(drag['hf_nm']),95):.3f} Nm")
    print('  Drag err bands:', {k: round(v, 4) for k, v in bs_drag.items()})
    print(f"Horiz hover +90deg (44..56s): load_mean={hov['load_nm'].mean():.3f} Nm, load_std={hov['load_nm'].std():.4f} Nm, p2p={hov['load_nm'].max()-hov['load_nm'].min():.3f} Nm, HF(>25Hz)_RMS={hov['hf_nm'].std():.4f} Nm")
    print('  Hover noise bands:', {k: round(v, 4) for k, v in bs_hov.items()})

    fig, axes = plt.subplots(4, 1, figsize=(13, 12.5))

    # Panel 1: 60s full overview
    axes[0].plot(t, ref, color='#1f77b4', lw=1.2, alpha=0.9, label='参考力矩(11.00·sinθ - 1.20·ω)')
    axes[0].plot(t, load, color='#ff7f0e', lw=0.8, alpha=0.85, label='实测输出力矩 (Nm)')
    axes[0].axvspan(20, 40, color='#ffebcc', alpha=0.35, label='大幅拖动分析段 (20–40 s)')
    axes[0].axvspan(44, 56, color='#d9f2d9', alpha=0.45, label='水平 +90° 悬停段 (44–56 s, dp=0.0°)')
    axes[0].set_title(f'2 kg 负载 — PD 零蠕动版 v4b(DOB=0.85, sin=11.00, Kt=0.15, Kv=15, 采样/前馈 {fs:.0f} Hz): 60 秒全景')
    axes[0].set_ylabel('力矩 (Nm)')
    axes[0].set_xlabel('时间 (s)')
    axes[0].legend(loc='upper right', ncol=2)
    axes[0].grid(True, alpha=0.3)

    # Panel 2: 20..40s active drag zoom (error + HF >25Hz)
    axes[1].plot(drag['host_s'], drag['err_nm'], color='#2ca02c', lw=1.0, alpha=0.9,
                 label=f"总力矩误差(实测 - 参考): RMS = {np.sqrt(np.mean(drag['err_nm']**2)):.3f} Nm, 95%上界 = {np.percentile(np.abs(drag['err_nm']),95):.2f} Nm")
    axes[1].plot(drag['host_s'], drag['hf_nm'], color='#1f77b4', lw=0.8, alpha=0.85,
                 label=f"纯高频噪声(>25 Hz): RMS = {drag['hf_nm'].std():.3f} Nm, 95%上界 = {np.percentile(np.abs(drag['hf_nm']),95):.2f} Nm")
    axes[1].axhline(0, color='gray', ls='--', lw=0.8)
    axes[1].set_title('大幅往复拖动段(20–40 s, 速度最高 2.68 rad/s): 力矩跟踪误差与高频噪声波形')
    axes[1].set_ylabel('波动幅值 (Nm)')
    axes[1].set_xlabel('时间 (s)')
    axes[1].legend(loc='upper right')
    axes[1].grid(True, alpha=0.3)

    # Panel 3: 44..56s horizontal +90deg hover noise zoom
    h_zero = hov['load_nm'].values - hov['load_nm'].mean()
    axes[2].plot(hov['host_s'], h_zero, color='#ff7f0e', lw=0.9, alpha=0.9,
                 label=f"悬停力矩波动(均值 {hov['load_nm'].mean():.2f} Nm): 标准差 = {hov['load_nm'].std():.4f} Nm, 峰峰值 = {hov['load_nm'].max()-hov['load_nm'].min():.3f} Nm")
    axes[2].plot(hov['host_s'], hov['hf_nm'], color='#1f77b4', lw=0.8, alpha=0.8,
                 label=f"悬停高频噪声(>25 Hz): RMS = {hov['hf_nm'].std():.4f} Nm")
    axes[2].axhline(0, color='gray', ls='--', lw=0.8)
    axes[2].set_title('水平 +90° 松手悬停 12 秒(44–56 s, 位移 0.0°): 2 kg 满载静态力矩本底噪声')
    axes[2].set_ylabel('力矩波动 (Nm)')
    axes[2].set_xlabel('时间 (s)')
    axes[2].set_ylim(-0.35, 0.35)
    axes[2].legend(loc='upper right')
    axes[2].grid(True, alpha=0.3)

    # Panel 4: Spectrum 1..200 Hz (v4b Drag vs v4b Hover only)
    for sig, fs_s, lbl, col, lw in [
        (drag['err_nm'].values, fs, '大幅拖动段力矩误差(20–40 s, 957 Hz)', '#1f77b4', 1.8),
        (hov['load_nm'].values, fs, '水平 +90° 悬停段力矩噪声(44–56 s, 957 Hz)', '#2ca02c', 1.6),
    ]:
        y = sig - np.mean(sig)
        f = np.fft.rfftfreq(len(y), 1.0 / fs_s)
        psd = (np.abs(np.fft.rfft(y))**2) / (len(y) * fs_s) * 2.0
        win = max(3, int(round(1.0 / (f[1] - f[0]))))
        asd = np.sqrt(np.convolve(psd, np.ones(win) / win, mode='same'))
        fmax = min(195.0, fs_s * 0.45)
        m = (f >= 1.0) & (f <= fmax)
        axes[3].plot(f[m], asd[m], color=col, lw=lw, label=lbl)
    axes[3].set_title('当前 v4b 全频段力矩噪声频谱密度(1–195 Hz): 拖动段 vs 水平悬停段')
    axes[3].set_ylabel('幅值谱密度 (Nm/√Hz)')
    axes[3].set_xlabel('频率 (Hz)')
    axes[3].legend(loc='upper right')
    axes[3].grid(True, alpha=0.3)

    plt.tight_layout()
    out = 'project/NEO_75H_LD/bench/load2kg_pd_v4b_sin1100_60s/load2kg_v4b_noise_report_cn.png'
    plt.savefig(out, dpi=150)
    print('Saved:', out)


if __name__ == '__main__':
    main()
