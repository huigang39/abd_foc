import argparse
import pandas as pd
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt
from scipy.signal import butter, filtfilt

plt.rcParams['font.sans-serif'] = ['Microsoft YaHei', 'SimHei', 'Arial Unicode MS']
plt.rcParams['axes.unicode_minus'] = False


def band_stats(sig, fs_s):
    y = sig - np.mean(sig)
    f = np.fft.rfftfreq(len(y), 1.0 / fs_s)
    mag = np.abs(np.fft.rfft(y)) * 2.0 / len(y)
    out = {}
    for lo, hi in [(1, 10), (10, 25), (25, 50), (50, 90), (90, 200)]:
        m = (f >= lo) & (f < hi)
        out[f'{lo}-{hi}Hz'] = np.sqrt(np.sum(mag[m]**2) / 2.0) if m.sum() else 0.0
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--dir', default='project/NEO_75H_LD/bench/load2kg_pd_v6b_60s')
    ap.add_argument('--label', default='PD 消回弹版 v6b(DOB=0.94@8Hz, 0x6201=0.80, sin=11.08, Kt=0.08, Kv=8)')
    ap.add_argument('--out', default='project/NEO_75H_LD/bench/load2kg_pd_v6b_60s/load2kg_v6b_5panel_report_cn.png')
    ap.add_argument('--kd', type=float, default=1.20)
    args = ap.parse_args()

    df = pd.read_csv(f'{args.dir}/samples.csv')
    d = df[df['phase'] == 'active'].copy()
    t = d['host_s'].values
    fs = 1.0 / np.median(np.diff(t))
    spd = d['speed_rad_s'].values
    load = d['load_nm'].values
    tgt = d['target_nm'].values
    ref = tgt - args.kd * spd
    is_zero_torque = (args.kd == 0.0 and float(np.max(np.abs(tgt))) < 0.05)
    if is_zero_torque:
        fluct = load.copy()
    else:
        th = d['output_position_rad'].values
        Xg = np.column_stack([np.sin(th), np.cos(th), np.ones_like(th)])
        grav_fit = Xg @ np.linalg.lstsq(Xg, load, rcond=None)[0]
        fluct = load - grav_fit
    b, a = butter(2, 25.0 / (0.5 * fs), btype='high')
    hf = filtfilt(b, a, load)
    b20, a20 = butter(2, 20.0 / (0.5 * fs), btype='low')
    fluct20 = filtfilt(b20, a20, fluct)
    load20 = filtfilt(b20, a20, load)
    d['ref_nm'] = ref
    d['err_nm'] = fluct
    d['fluct20_nm'] = fluct20
    d['load20_nm'] = load20
    d['hf_nm'] = hf

    # 1. Pick best 8s HIGH-SPEED drag window (highest mean |speed| * speed_max)
    best_hi = (0.0, -1.0)
    for t0 in np.arange(0.0, t.max() - 8.5, 0.5):
        s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 8.0)]
        if len(s) < 300:
            continue
        sc = s['speed_rad_s'].abs().mean() * s['speed_rad_s'].abs().max()
        if sc > best_hi[1]:
            best_hi = (t0, sc)

    # 2. Pick best 8s LOW-SPEED drag window (mean |speed| in 0.2..0.9, max |speed| < 1.3, non-overlapping with high-speed)
    best_lo = (0.0, -1.0)
    for t0 in np.arange(0.0, t.max() - 8.5, 0.5):
        if abs(t0 - best_hi[0]) < 8.0:
            continue
        s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 8.0)]
        if len(s) < 300:
            continue
        wm = s['speed_rad_s'].abs().mean()
        wmx = s['speed_rad_s'].abs().max()
        if 0.15 <= wm <= 0.95 and wmx < 1.45:
            # Prefer sustained gentle dragging (high fraction of |w| in 0.15..1.0)
            frac = ((s['speed_rad_s'].abs() >= 0.15) & (s['speed_rad_s'].abs() <= 1.0)).mean()
            sc = frac * (s['load_nm'].max() - s['load_nm'].min() + 1.0)
            if sc > best_lo[1]:
                best_lo = (t0, sc)
    if best_lo[1] < 0:
        # fallback: any non-overlapping moving window with max speed > 0.20, else allow partial overlap
        for min_gap in (8.0, 4.0, 2.0):
            for t0 in np.arange(0.0, t.max() - 8.5, 0.5):
                if abs(t0 - best_hi[0]) < min_gap:
                    continue
                s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 8.0)]
                if len(s) < 300:
                    continue
                wm = s['speed_rad_s'].abs().mean()
                wmx = s['speed_rad_s'].abs().max()
                if wm >= 0.08 and wmx >= 0.20:
                    sc = wm / (wmx + 0.5)
                    if sc > best_lo[1]:
                        best_lo = (t0, sc)
            if best_lo[1] >= 0:
                break

    # 3. Pick best 6s HOVER window (highest |load_nm| with max|w| < 0.05, preferring 1s settled after stop)
    best_hov = None
    for settle in (1.0, 0.0):
        for t0 in np.arange(settle, t.max() - 6.0, 0.5):
            s_chk = d[(d['host_s'] >= t0 - settle) & (d['host_s'] < t0 + 6.0)]
            s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 6.0)]
            if len(s) < 300:
                continue
            if s_chk['speed_rad_s'].abs().max() < 0.05:
                if best_hov is None or abs(s['load_nm'].mean()) > abs(best_hov[1]):
                    best_hov = (t0, s['load_nm'].mean())
        if best_hov is not None:
            break
    if best_hov is None:
        best_hov = (0.0, 0.0)
        bw = 1e9
        for t0 in np.arange(0.0, t.max() - 6.0, 0.5):
            s = d[(d['host_s'] >= t0) & (d['host_s'] < t0 + 6.0)]
            wm = s['speed_rad_s'].abs().max()
            if wm < bw:
                bw = wm
                best_hov = (t0, s['load_nm'].mean())

    w_lo = d[(d['host_s'] >= best_lo[0]) & (d['host_s'] <= best_lo[0] + 8.0)]
    w_hi = d[(d['host_s'] >= best_hi[0]) & (d['host_s'] <= best_hi[0] + 8.0)]
    w_hov = d[(d['host_s'] >= best_hov[0]) & (d['host_s'] <= best_hov[0] + 6.0)]
    dp_hov = np.degrees(w_hov['position_rad'].iloc[-1] - w_hov['position_rad'].iloc[0])

    for name, seg, sig_col in [
        (f'低速拖动段 ({best_lo[0]:.1f}–{best_lo[0]+8:.1f}s)', w_lo, 'err_nm'),
        (f'高速拖动段 ({best_hi[0]:.1f}–{best_hi[0]+8:.1f}s)', w_hi, 'err_nm'),
        (f'悬停段 ({best_hov[0]:.1f}–{best_hov[0]+6:.1f}s, dp={dp_hov:+.2f}deg)', w_hov, 'load_nm'),
    ]:
        e = seg[sig_col].values - (seg[sig_col].mean() if sig_col == 'load_nm' else 0.0)
        bs = band_stats(e, fs)
        print(f"=== {name} | mean|w|={seg['speed_rad_s'].abs().mean():.2f}, max|w|={seg['speed_rad_s'].abs().max():.2f} rad/s ===")
        print(f"  RMS={np.sqrt(np.mean(e**2)):.4f} Nm, p95={np.percentile(np.abs(e),95):.3f} Nm, HF(>25Hz)_RMS={seg['hf_nm'].std():.4f} Nm")
        print('  bands:', {k: round(v, 4) for k, v in bs.items()})

    fig, axes = plt.subplots(5, 1, figsize=(13, 15.5))

    # Panel 1: 60s overview
    ref_lbl = '参考力矩(0.00 Nm)' if (args.kd == 0.0 and float(np.max(np.abs(tgt))) < 0.05) else f'参考力矩(重力前馈 - {args.kd:.2f}·ω)'
    axes[0].plot(t, ref, color='#1f77b4', lw=1.2, alpha=0.9, label=ref_lbl)
    axes[0].plot(t, load, color='#ff7f0e', lw=0.8, alpha=0.85, label='实测输出力矩 (Nm)')
    axes[0].axvspan(best_lo[0], best_lo[0] + 8, color='#cfe2ff', alpha=0.45, label=f'低速拖动段 ({best_lo[0]:.1f}–{best_lo[0]+8:.1f} s)')
    axes[0].axvspan(best_hi[0], best_hi[0] + 8, color='#ffebcc', alpha=0.45, label=f'高速拖动段 ({best_hi[0]:.1f}–{best_hi[0]+8:.1f} s)')
    axes[0].axvspan(best_hov[0], best_hov[0] + 6, color='#d9f2d9', alpha=0.50, label=f'悬停段 ({best_hov[0]:.1f}–{best_hov[0]+6:.1f} s, dp={dp_hov:+.2f}°)')
    axes[0].set_title(args.label)
    axes[0].set_ylabel('力矩 (Nm)')
    axes[0].set_xlabel('时间 (s)')
    axes[0].legend(loc='upper right', ncol=2, fontsize=9)
    axes[0].grid(True, alpha=0.3)

    # Panel 2: Low-speed drag (20 Hz LP torque reading fluctuation)
    fluct_name = '20 Hz 低通力矩读数' if is_zero_torque else '20 Hz 低通力矩波动(去重力)'
    raw_name = '原始力矩读数' if is_zero_torque else '原始力矩波动(去重力)'
    axes[1].plot(w_lo['host_s'], w_lo['err_nm'], color='#ffbb78', lw=0.75, alpha=0.6,
                 label=f"{raw_name}: RMS = {np.sqrt(np.mean(w_lo['err_nm']**2)):.3f} Nm")
    axes[1].plot(w_lo['host_s'], w_lo['fluct20_nm'], color='#1f77b4', lw=1.3, alpha=0.95,
                 label=f"{fluct_name}: RMS = {np.sqrt(np.mean(w_lo['fluct20_nm']**2)):.3f} Nm, 95%上界 = {np.percentile(np.abs(w_lo['fluct20_nm']),95):.2f} Nm, 峰峰值 = {w_lo['fluct20_nm'].max()-w_lo['fluct20_nm'].min():.2f} Nm")
    p95_lo = np.percentile(np.abs(w_lo['fluct20_nm']), 95)
    axes[1].axhline(p95_lo, color='#d62728', ls=':', lw=1.1, alpha=0.85, label=f'实测 20 Hz 95% 线 (±{p95_lo:.2f} Nm)')
    axes[1].axhline(-p95_lo, color='#d62728', ls=':', lw=1.1, alpha=0.85)
    axes[1].axhline(0, color='gray', ls='--', lw=0.7)
    ax1r = axes[1].twinx()
    ax1r.plot(w_lo['host_s'], w_lo['speed_rad_s'], color='#9467bd', lw=1.0, ls='--', alpha=0.65, label='速度 (rad/s)')
    ax1r.set_ylabel('速度 (rad/s)', color='#9467bd')
    axes[1].set_title(f"低速拖动段({best_lo[0]:.1f}–{best_lo[0]+8:.1f} s, 均速 {w_lo['speed_rad_s'].abs().mean():.2f} / 峰值 {w_lo['speed_rad_s'].abs().max():.2f} rad/s)")
    axes[1].set_ylabel('力矩波动 (Nm)')
    axes[1].set_xlabel('时间 (s)')
    h1, l1 = axes[1].get_legend_handles_labels()
    h1r, l1r = ax1r.get_legend_handles_labels()
    axes[1].legend(h1 + h1r, l1 + l1r, loc='upper right', fontsize=8.4)
    axes[1].grid(True, alpha=0.3)

    # Panel 3: High-speed drag (20 Hz LP torque reading fluctuation)
    axes[2].plot(w_hi['host_s'], w_hi['err_nm'], color='#ffbb78', lw=0.75, alpha=0.6,
                 label=f"{raw_name}: RMS = {np.sqrt(np.mean(w_hi['err_nm']**2)):.3f} Nm")
    axes[2].plot(w_hi['host_s'], w_hi['fluct20_nm'], color='#1f77b4', lw=1.3, alpha=0.95,
                 label=f"{fluct_name}: RMS = {np.sqrt(np.mean(w_hi['fluct20_nm']**2)):.3f} Nm, 95%上界 = {np.percentile(np.abs(w_hi['fluct20_nm']),95):.2f} Nm, 峰峰值 = {w_hi['fluct20_nm'].max()-w_hi['fluct20_nm'].min():.2f} Nm")
    p95_hi = np.percentile(np.abs(w_hi['fluct20_nm']), 95)
    axes[2].axhline(p95_hi, color='#d62728', ls=':', lw=1.1, alpha=0.85, label=f'实测 20 Hz 95% 线 (±{p95_hi:.2f} Nm)')
    axes[2].axhline(-p95_hi, color='#d62728', ls=':', lw=1.1, alpha=0.85)
    axes[2].axhline(0, color='gray', ls='--', lw=0.7)
    ax2r = axes[2].twinx()
    ax2r.plot(w_hi['host_s'], w_hi['speed_rad_s'], color='#9467bd', lw=1.0, ls='--', alpha=0.65, label='速度 (rad/s)')
    ax2r.set_ylabel('速度 (rad/s)', color='#9467bd')
    axes[2].set_title(f"高速拖动段({best_hi[0]:.1f}–{best_hi[0]+8:.1f} s, 均速 {w_hi['speed_rad_s'].abs().mean():.2f} / 峰值 {w_hi['speed_rad_s'].abs().max():.2f} rad/s)")
    axes[2].set_ylabel('力矩波动 (Nm)')
    axes[2].set_xlabel('时间 (s)')
    h2, l2 = axes[2].get_legend_handles_labels()
    h2r, l2r = ax2r.get_legend_handles_labels()
    axes[2].legend(h2 + h2r, l2 + l2r, loc='upper right', fontsize=8.4)
    axes[2].grid(True, alpha=0.3)

    # Panel 4: Hover noise (raw vs 20 Hz LP)
    hz = w_hov['load_nm'].values - w_hov['load_nm'].mean()
    hz20 = w_hov['load20_nm'].values - w_hov['load20_nm'].mean()
    axes[3].plot(w_hov['host_s'], hz, color='#ffbb78', lw=0.8, alpha=0.7,
                 label=f"原始悬停力矩波动(均值 {w_hov['load_nm'].mean():.2f} Nm): 标准差 = {hz.std():.4f} Nm, 峰峰值 = {hz.max()-hz.min():.3f} Nm")
    axes[3].plot(w_hov['host_s'], hz20, color='#1f77b4', lw=1.25, alpha=0.95,
                 label=f"20 Hz 低通悬停力矩波动: 标准差 = {hz20.std():.4f} Nm, 峰峰值 = {hz20.max()-hz20.min():.3f} Nm")
    axes[3].axhline(0, color='gray', ls='--', lw=0.7)
    axes[3].set_title(f'悬停段({best_hov[0]:.1f}–{best_hov[0]+6:.1f} s, 松手位移 {dp_hov:+.2f}°): 静态力矩读数波动')
    axes[3].set_ylabel('力矩波动 (Nm)')
    axes[3].set_xlabel('时间 (s)')
    ym = max(float(np.max(np.abs(hz))), float(np.max(np.abs(hz20))), 0.005) * 1.35
    axes[3].set_ylim(-ym, ym)
    axes[3].legend(loc='upper right', fontsize=8.8)
    axes[3].grid(True, alpha=0.3)

    # Panel 5: Spectrum 1..195 Hz (Low-speed vs High-speed vs Hover)
    for sig, lbl, col, lw in [
        (w_hi['err_nm'].values, f"高速拖动段(峰值 {w_hi['speed_rad_s'].abs().max():.2f} rad/s)", '#ff7f0e', 1.7),
        (w_lo['err_nm'].values, f"低速拖动段(峰值 {w_lo['speed_rad_s'].abs().max():.2f} rad/s)", '#1f77b4', 1.7),
        (w_hov['load_nm'].values, f"悬停段(均值 {w_hov['load_nm'].mean():.2f} Nm)", '#2ca02c', 1.5),
    ]:
        y = sig - np.mean(sig)
        f = np.fft.rfftfreq(len(y), 1.0 / fs)
        psd = (np.abs(np.fft.rfft(y))**2) / (len(y) * fs) * 2.0
        win = max(3, int(round(1.0 / (f[1] - f[0]))))
        asd = np.sqrt(np.convolve(psd, np.ones(win) / win, mode='same'))
        m = (f >= 1.0) & (f <= 195.0)
        axes[4].plot(f[m], asd[m], color=col, lw=lw, label=lbl)
    axes[4].set_title('全频段力矩噪声频谱密度(1–195 Hz): 高速拖动 vs 低速拖动 vs 悬停')
    axes[4].set_ylabel('幅值谱密度 (Nm/√Hz)')
    axes[4].set_xlabel('频率 (Hz)')
    axes[4].legend(loc='upper right', fontsize=9)
    axes[4].grid(True, alpha=0.3)

    plt.tight_layout()
    plt.savefig(args.out, dpi=150)
    print('Saved:', args.out)


if __name__ == '__main__':
    main()
