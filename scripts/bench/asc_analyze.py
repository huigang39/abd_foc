import json
import sys
import pandas as pd
import numpy as np
import matplotlib
matplotlib.use('Agg')
import matplotlib.pyplot as plt


def analyze(path, label):
    df = pd.read_csv(f'{path}/samples.csv')
    res = json.load(open(f'{path}/asc_test_result.json', encoding='utf-8'))
    tc = res['cutover_s']
    post = df[df['host_s'] >= tc].copy()
    post['dt'] = post['host_s'] - tc
    pos0 = post['position_rad'].iloc[0]
    spd0 = post['speed_rad_s'].iloc[0]
    post['dpos'] = post['position_rad'] - pos0
    below = post[post['speed_rad_s'].abs() < 0.1]
    t_stop_01 = below['dt'].iloc[0] if len(below) else np.nan
    zc = post[post['speed_rad_s'] <= 0.0]
    t_zc = zc['dt'].iloc[0] if len(zc) else np.nan
    max_overshoot = post['dpos'].max()
    max_rebound_spd = post['speed_rad_s'].min()
    max_iq = post['iq_a'].abs().max()
    max_load = post['load_nm'].abs().max()
    print(f'=== {label} ===')
    print(f"  cutover: pos0={pos0:.3f} rad, spd0={spd0:.3f} rad/s, confirmed_ms={res.get('asc_confirmed_latency_ms')}")
    print(f'  t_stop(|w|<0.1)={t_stop_01*1000:.1f} ms, t_zero_cross={t_zc*1000:.1f} ms')
    print(f"  stopping travel={max_overshoot:.4f} rad ({np.degrees(max_overshoot):.2f} deg), final_dpos={post['dpos'].iloc[-1]:.4f} rad")
    print(f'  max_rebound_speed={max_rebound_spd:.3f} rad/s, peak|iq|={max_iq:.2f} A, peak|load|={max_load:.2f} Nm')
    print(f"  bus_v=[{post['bus_v'].min():.2f}, {post['bus_v'].max():.2f}] V")
    return df, post, res


def main():
    p = json.load(open('project/NEO_75H_LD/bench/asc_swing_asc/parameters_before.json', encoding='utf-8'))
    print('=== Current Limit / Protection Params ===')
    for e in p['entries']:
        name = e['name'].lower()
        pid = e['key']['id']
        if 'current' in name or 'limit' in name or pid in (0x2004, 0x2005, 0x3001, 0x3004):
            print(f"  0x{pid:04X} {e['name']}: {e['value']} (range {e['minimum']}..{e['maximum']})")

    df_fw, post_fw, res_fw = analyze('project/NEO_75H_LD/bench/asc_swing_freewheel', 'FREEWHEEL')
    df_asc, post_asc, res_asc = analyze('project/NEO_75H_LD/bench/asc_swing_asc', 'ASC')

    fig, axes = plt.subplots(4, 1, figsize=(11, 10), sharex=True)
    w_fw = df_fw[(df_fw['host_s'] >= res_fw['cutover_s'] - 0.3) & (df_fw['host_s'] <= res_fw['cutover_s'] + 1.5)].copy()
    w_fw['t'] = (w_fw['host_s'] - res_fw['cutover_s']) * 1000.0
    w_fw['dpos_deg'] = np.degrees(w_fw['position_rad'] - post_fw['position_rad'].iloc[0])

    w_asc = df_asc[(df_asc['host_s'] >= res_asc['cutover_s'] - 0.3) & (df_asc['host_s'] <= res_asc['cutover_s'] + 1.5)].copy()
    w_asc['t'] = (w_asc['host_s'] - res_asc['cutover_s']) * 1000.0
    w_asc['dpos_deg'] = np.degrees(w_asc['position_rad'] - post_asc['position_rad'].iloc[0])

    axes[0].plot(w_fw['t'], w_fw['speed_rad_s'], label='Freewheel (OFF)', color='#d62728', lw=1.8)
    axes[0].plot(w_asc['t'], w_asc['speed_rad_s'], label='ASC Brake (3-phase low-side short)', color='#1f77b4', lw=2.0)
    axes[0].axvline(0, color='k', ls='--', lw=1, alpha=0.7)
    axes[0].axhline(0, color='gray', ls=':', lw=0.8)
    axes[0].set_ylabel('Speed (rad/s)')
    axes[0].set_title('NEO_75H_LD Emergency Cutover at 2.66 rad/s: Freewheel vs ASC Brake')
    axes[0].legend(loc='upper right')
    axes[0].grid(True, alpha=0.3)

    axes[1].plot(w_fw['t'], w_fw['dpos_deg'], label='Freewheel travel', color='#d62728', lw=1.8)
    axes[1].plot(w_asc['t'], w_asc['dpos_deg'], label='ASC braking travel', color='#1f77b4', lw=2.0)
    axes[1].axvline(0, color='k', ls='--', lw=1, alpha=0.7)
    axes[1].set_ylabel('Travel after cutover (deg)')
    axes[1].legend(loc='upper right')
    axes[1].grid(True, alpha=0.3)

    axes[2].plot(w_fw['t'], w_fw['iq_a'], label='Freewheel Iq (A)', color='#d62728', lw=1.5)
    axes[2].plot(w_asc['t'], w_asc['iq_a'], label='ASC Braking Iq (A)', color='#1f77b4', lw=1.8)
    axes[2].axvline(0, color='k', ls='--', lw=1, alpha=0.7)
    axes[2].set_ylabel('Iq Current (A)')
    axes[2].legend(loc='lower right')
    axes[2].grid(True, alpha=0.3)

    axes[3].plot(w_fw['t'], w_fw['bus_v'], label='Freewheel Bus (V)', color='#d62728', lw=1.5)
    axes[3].plot(w_asc['t'], w_asc['bus_v'], label='ASC Bus (V)', color='#1f77b4', lw=1.8)
    axes[3].axvline(0, color='k', ls='--', lw=1, alpha=0.7)
    axes[3].set_ylabel('Bus Voltage (V)')
    axes[3].set_xlabel('Time relative to cutover (ms)')
    axes[3].set_ylim(47.2, 48.6)
    axes[3].legend(loc='upper right')
    axes[3].grid(True, alpha=0.3)

    plt.tight_layout()
    out_png = 'project/NEO_75H_LD/bench/asc_swing_asc/asc_vs_freewheel_compare.png'
    plt.savefig(out_png, dpi=150)
    print('Saved plot:', out_png)


if __name__ == '__main__':
    main()
