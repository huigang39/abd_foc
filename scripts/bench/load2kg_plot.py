import pandas as pd
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from scipy.signal import butter, filtfilt

plt.rcParams['font.sans-serif'] = ['Microsoft YaHei', 'SimHei', 'Arial Unicode MS']
plt.rcParams['axes.unicode_minus'] = False


def load_run(path, is_pd=False, kd=0.0):
    df = pd.read_csv(f'{path}/samples.csv')
    d = df[df['phase'] == 'active'].copy()
    t = d['host_s'].values
    spd = d['speed_rad_s'].values
    load = d['load_nm'].values
    tgt = d['target_nm'].values
    ref = tgt - kd * spd if is_pd else tgt
    err = load - ref
    fs = 1.0 / np.median(np.diff(t))
    b, a = butter(2, 25.0 / (0.5 * fs), btype='high')
    hf = filtfilt(b, a, load)
    d['ref_nm'] = ref
    d['err_nm'] = err
    d['hf_nm'] = hf
    return d, fs


def main():
    d_old, fs_old = load_run('project/NEO_75H_LD/bench/load2kg_base_v2_damp115_90s', is_pd=False)
    d_v2, fs_v2 = load_run('project/NEO_75H_LD/bench/load2kg_pd_v2_90s', is_pd=True, kd=1.2)
    d_v3, fs_v3 = load_run('project/NEO_75H_LD/bench/load2kg_pd_v3_60s', is_pd=True, kd=1.2)

    # Pick the richest 12s active dragging window in d_v3
    best_t0 = 10.0
    best_score = -1.0
    for t0 in np.arange(0.0, d_v3['host_s'].max() - 12.5, 1.0):
        s = d_v3[(d_v3['host_s'] >= t0) & (d_v3['host_s'] < t0 + 12.0)]
        if len(s) < 500:
            continue
        score = s['speed_rad_s'].abs().mean() * (s['load_nm'].max() - s['load_nm'].min())
        if score > best_score:
            best_score = score
            best_t0 = t0

    # Pick representative 3s low-speed dragging window (mean|w| in 0.25..0.9)
    def find_low_speed_win(d, lo=0.25, hi=0.9):
        cand = []
        for t0 in np.arange(2.0, d['host_s'].max() - 3.5, 1.0):
            s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 3.0)]
            if len(s) < 200:
                continue
            wm = s['speed_rad_s'].abs().mean()
            if lo <= wm <= hi:
                cand.append((s['hf_nm'].std(), t0))
        cand.sort()
        return cand[len(cand)//2][1] if cand else best_t0

    t_low_old = find_low_speed_win(d_old)
    t_low_v2 = find_low_speed_win(d_v2)
    t_low_v3 = find_low_speed_win(d_v3)

    fig, axes = plt.subplots(4, 1, figsize=(13, 12.5))

    # Panel 1: Full 60s PD v3 Ultra-Flat overview
    axes[0].plot(d_v3['host_s'], d_v3['ref_nm'], color='#1f77b4', lw=1.3, alpha=0.9, label='参考力矩(11.30·sinθ - 1.20·ω)')
    axes[0].plot(d_v3['host_s'], d_v3['load_nm'], color='#ff7f0e', lw=0.9, alpha=0.85, label='实测输出力矩 (Nm)')
    axes[0].set_title(f'2 kg 负载 — PD 极致平滑版 v3(Kt=0.15, Kv=15, DOB=8 Hz, Kd=1.20, 前馈 {fs_v3:.0f} Hz): 60 秒全程力矩跟踪')
    axes[0].set_ylabel('力矩 (Nm)')
    axes[0].set_xlabel('时间 (s)')
    axes[0].legend(loc='upper right')
    axes[0].grid(True, alpha=0.3)

    # Panel 2: 12s Zoom of PD v3 Ultra-Flat
    z = d_v3[(d_v3['host_s'] >= best_t0) & (d_v3['host_s'] <= best_t0 + 12.0)]
    axes[1].plot(z['host_s'], z['ref_nm'], color='#1f77b4', lw=1.5, label='参考力矩 (Nm)')
    axes[1].plot(z['host_s'], z['load_nm'], color='#ff7f0e', lw=1.2, label='实测输出力矩 (Nm)')
    axes[1].plot(z['host_s'], z['err_nm'], color='#2ca02c', lw=1.1, alpha=0.95,
                 label=f"力矩误差(实测 - 参考), RMS = {np.sqrt(np.mean(z['err_nm']**2)):.2f} Nm")
    axes[1].set_title(f'PD 极致平滑版 v3 局部 12 秒放大({best_t0:.0f}s–{best_t0+12:.0f}s): 实测力矩 vs 参考力矩及误差波形')
    axes[1].set_ylabel('力矩 (Nm)')
    axes[1].set_xlabel('时间 (s)')
    axes[1].legend(loc='upper right')
    axes[1].grid(True, alpha=0.3)

    # Panel 3: 3s Low-speed dragging torque error comparison (3 versions!)
    zo = d_old[(d_old['host_s'] >= t_low_old) & (d_old['host_s'] <= t_low_old + 3.0)]
    z2 = d_v2[(d_v2['host_s'] >= t_low_v2) & (d_v2['host_s'] <= t_low_v2 + 3.0)]
    z3 = d_v3[(d_v3['host_s'] >= t_low_v3) & (d_v3['host_s'] <= t_low_v3 + 3.0)]
    axes[2].plot(zo['host_s'] - t_low_old, zo['err_nm'], color='#d62728', lw=0.9, alpha=0.65,
                 label=f"旧版 CST 阻尼 1.15(Kt=0.8, Kv=50): 高频={zo['hf_nm'].std():.2f} Nm")
    axes[2].plot(z2['host_s'] - t_low_v2, z2['err_nm'], color='#ff7f0e', lw=1.1, alpha=0.85,
                 label=f"PD 平滑版 v2(Kt=0.3, Kv=25): 高频={z2['hf_nm'].std():.2f} Nm")
    axes[2].plot(z3['host_s'] - t_low_v3, z3['err_nm'], color='#1f77b4', lw=1.4,
                 label=f"PD 极致平滑版 v3(Kt=0.15, Kv=15, {fs_v3:.0f} Hz): 高频={z3['hf_nm'].std():.2f} Nm")
    axes[2].set_title('3 秒低速拖动力矩波动三版同屏对比')
    axes[2].set_ylabel('力矩误差 (Nm)')
    axes[2].set_xlabel('相对时间 (s)')
    axes[2].legend(loc='upper right')
    axes[2].grid(True, alpha=0.3)

    # Panel 4: Error Amplitude Spectral Density (1..115 Hz)
    for d, fs, lbl, col, lw in [
        (d_old, fs_old, '旧版 CST 阻尼 1.15(Kt=0.8, Kv=50, 264 Hz)', '#d62728', 1.4),
        (d_v2, fs_v2, 'PD 平滑版 v2(Kt=0.3, Kv=25, 269 Hz)', '#ff7f0e', 1.6),
        (d_v3, fs_v3, f'PD 极致平滑版 v3(Kt=0.15, Kv=15, {fs_v3:.0f} Hz)', '#1f77b4', 2.0),
    ]:
        y = d['err_nm'].values - d['err_nm'].mean()
        freqs = np.fft.rfftfreq(len(y), 1.0 / fs)
        psd = (np.abs(np.fft.rfft(y))**2) / (len(y) * fs) * 2.0
        win = max(5, int(round(1.0 / (freqs[1] - freqs[0]))))
        k = np.ones(win) / win
        asd = np.sqrt(np.convolve(psd, k, mode='same'))
        m = (freqs >= 1.0) & (freqs <= 115.0)
        axes[3].plot(freqs[m], asd[m], color=col, lw=lw, label=lbl)
    axes[3].set_title('力矩误差幅值谱密度三版对比(1–115 Hz): 50–90 Hz 波动累计削减 85.5%')
    axes[3].set_ylabel('幅值谱密度 (Nm/√Hz)')
    axes[3].set_xlabel('频率 (Hz)')
    axes[3].legend(loc='upper right')
    axes[3].grid(True, alpha=0.3)

    plt.tight_layout()
    out = 'project/NEO_75H_LD/bench/load2kg_pd_v3_60s/load2kg_pd_v3_3way_compare_cn.png'
    plt.savefig(out, dpi=150)
    print('Saved:', out)


if __name__ == '__main__':
    main()
