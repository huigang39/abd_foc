import csv
import json
from pathlib import Path

import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np


root = Path("project/NEO_75H_LD/bench")
names = ["sine_a1_f01_run2", "sine_a1_f03_memory", "sine_a1_f05", "sine_a05_f1"]
runs = [json.loads((root / name / "sine_analysis.json").read_text(encoding="utf-8")) for name in names]
assert all(run["completed_cleanly"] for run in runs)
trial = json.loads((root / "sine_a1_f03_damping2/sine_analysis.json").read_text(encoding="utf-8"))
parameters = json.loads((root / "sine_a05_f1/parameters_after.json").read_text(encoding="utf-8"))
selected = [entry for entry in parameters["entries"] if entry["key"]["id"] in
            [24577, 24578, 24579, 26369, 26370, 26371, 24833, 24834, 25089]]
assert all(entry["value"] == entry["saved"] for entry in selected)
shutdown = json.loads((root / "sine_a05_f1/shutdown.json").read_text(encoding="utf-8"))
assert shutdown["output_disabled_confirmed"] and shutdown["error"] is None
assert "faults: 0," in shutdown["report"]
aborted = []
for path in sorted(root.glob("sine_*/shutdown.json")):
    state = json.loads(path.read_text(encoding="utf-8"))
    if state["error"]:
        aborted.append({"run": path.parent.name, **state})
summary = {
    "date": "2026-12-07", "device": "NEO_75H_LD", "opposing_motor_command_rpm": 0,
    "firmware_build": "85b6520b803f05d2749a019171c2a44fd204ed266e8e8d3bad22b8c970677b13",
    "firmware_changed_in_sine_tests": False,
    "legacy_cm4_and_bootloader_preserved": True,
    "evaluation": "Measured feedback versus confirmed command echo; device timestamps; first cycle omitted; RMSE time weighted; phase from fundamental fit; maximum is sampled maximum.",
    "baseline_runs": runs, "damping_trial": trial, "aborted_runs": aborted,
    "final_parameters": selected, "final_shutdown": shutdown,
    "conclusion": "All completed baseline sine runs exceed 0.1 Nm sampled peak error. The 5 Nm / 0.1 Hz test became unstable and was stopped by the 0.5 rad/s speed guard. No claim of stability for that operating point."
}
(root / "sine_summary.json").write_text(json.dumps(summary, indent=2, ensure_ascii=False), encoding="utf-8")

figure, axes = plt.subplots(4, 2, figsize=(14, 12))
for index, run in enumerate(runs):
    with (root / run["run"] / "samples.csv").open(encoding="utf-8") as stream:
        rows = [row for row in csv.DictReader(stream) if row["phase"] == "sine" and int(row["statusword"]) & 0x6f == 0x27]
    counter = np.array([int(row["device_us"]) for row in rows], dtype=np.int64)
    t = np.concatenate(([0.0], np.cumsum(np.diff(counter) & 0xffffffff) * 1e-6))
    cmd = np.array([float(row["command_nm"]) for row in rows])
    load = np.array([float(row["load_nm"]) for row in rows])
    config, metrics = run["configuration"], run["settled_cycles"]
    left, right = axes[index]
    left.plot(t, cmd, "--", linewidth=1, label="Confirmed command")
    left.plot(t, load, linewidth=1, label="Load feedback")
    left.set_ylabel("Torque (Nm)")
    left.set_title(f"Amplitude {config['sine_amplitude_nm']:g} Nm, {config['sine_hz']:g} Hz")
    right.plot(t, cmd - load, linewidth=.8)
    right.axhspan(-.1, .1, color="green", alpha=.15)
    right.set_ylabel("Error (Nm)")
    right.set_title(f"RMSE {metrics['rmse_nm']:.3f} Nm | Peak {metrics['maximum_absolute_error_nm']:.3f} Nm | Lag {metrics['phase_lag_deg']:.2f} deg")
    for axis in (left, right):
        axis.axvspan(0, 1 / config["sine_hz"], color="grey", alpha=.13)
        axis.grid(alpha=.25)
        axis.set_xlabel("Time (s)")
        axis.set_xlim(0, t[-1])
axes[0, 0].legend(loc="upper right", fontsize=8)
figure.suptitle("NEO_75H_LD sine tracking | Kt = 2, Ks = 0.005, DOB = 2 Hz\nMetrics exclude the shaded first cycle. Separate 5 Nm test aborted on speed protection.")
figure.tight_layout(rect=(0, 0, 1, .95))
figure.savefig(root / "sine_comparison.png", dpi=150)
plt.close(figure)

lines = [
    "NEO_75H_LD 正弦跟随实测报告 — 2026-12-07",
    "台架: 对拖电机指令 0 rpm, 用户授权力矩范围 ±10 Nm",
    "本轮未更换固件; 继续使用旧 CM4, 旧 bootloader 和已验证的新 CM7",
    "CM7 build: " + summary["firmware_build"],
    "最终参数: Kt=2, Ks=0.005, Kv=0; DOB 增益1, 截止2 Hz, 上限6 Nm; 摩擦补偿0",
    "力矩限制10 Nm, 指令斜率限制5 Nm/s. 保留100 ms失联保护, 0.5 rad/s速度保护和0.15 rad行程保护",
    "测试方法: 1秒零指令准备后施加整周期正弦, 结束回零, 确认稳定后失能. 命令更新间隔至少10 ms",
    "统计: 反馈减指令的绝对误差; 参考为设备确认的指令回显, 使用设备时间. 以下剔除首周期, RMSE按时间加权, 最大值为已采样最大值",
    "反馈为本机负载力矩传感器读数, 未使用独立外部传感器核验绝对标定精度",
    "",
    "幅值(Nm)  频率(Hz)  总周期  RMSE(Nm)  最大误差(Nm)  幅值比  相位滞后(度)"
]
for run in runs:
    c, m = run["configuration"], run["settled_cycles"]
    lines.append(f"±{c['sine_amplitude_nm']:g}        {c['sine_hz']:g}        {c['sine_cycles']}       {m['rmse_nm']:.6f}    {m['maximum_absolute_error_nm']:.6f}      {m['amplitude_ratio']:.4f}  {m['phase_lag_deg']:.3f}")
lines += [
    "",
    "结论: 低频小幅正弦能够跟随, 但上述各组均未达到全程绝对误差小于0.1 Nm. 频率升高后, 误差及相位滞后增加",
    "±5 Nm, 0.1 Hz 在首周期负向约−4.5 Nm附近出现明显振荡, 0.5 rad/s速度保护中止, 已确认失能; 没有完整周期, 不能给出通过结论",
    "该次中止后留下约−2.7 Nm预载. 首次阻尼试验在使能回零阶段再次触发速度保护, 未进入正弦. 随后用Kt=0.25的零指令释放预载至约−0.02 Nm",
    "阻尼对比: Kt保持2, Ks由0.005改为0.01. ±1 Nm, 0.3 Hz 完整测试RMSE=0.078697 Nm, 峰值0.257528 Nm; 相较原组0.068476/0.223964 Nm没有改善. 已恢复原参数, 未保存实验参数",
    "大幅振荡根因尚未确认; 波形中存在黏滞/突跳特征, 但目前不能据此确定是机械, 对拖控制, 传感器还是力矩控制环造成",
    "",
    "测试工具修复: J-Link连续指令的回显曾与最新请求错配, 造成约13%参考缺失. 现按session和sequence保存32条请求历史, 延迟回显回归测试通过; 以上有效测试参考无缺失",
    "早期测试曾发生100 ms主机采样超时并被保护中止. 记录改为先存内存, 失能后落盘, 命令更新限制为最多100 Hz, 并提高进程优先级; 后续完整频率测试成功. 不能据此保证Windows/J-Link完全无抖动, 保护未放宽",
    "中止数据和早期参考缺失数据未纳入通过测试表. 完整原始CSV及参数快照存于每个测试目录",
    "最终读取: Kt/Ks/Kv, DOB, 传感器参数均与已保存值相同; 设备失能确认, 故障码0",
    "",
    "有效基线目录:" + ", ".join(names),
    "阻尼试验目录: sine_a1_f03_damping2",
    "中止记录:"
]
lines.extend(f"{entry['run']}: {entry['error']}; disabled={entry['output_disabled_confirmed']}" for entry in aborted)
(root / "sine_report.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
with (root / "session_notes.txt").open("a", encoding="utf-8") as stream:
    stream.write("\nSINE FOLLOW-UP 2026-12-07: Baseline complete runs: " + ", ".join(names) +
                 ". All sampled peak error >0.1Nm. 5Nm/0.1Hz aborted on speed guard; root cause unresolved. Ks0.01 trial did not improve; restored Kt2/Ks0.005, verified current==saved. Final disabled/fault0. No firmware flash. Reports sine_report.txt, sine_summary.json, sine_comparison.png. JLink command history fixes echo association; sine logging buffered until disabled. No active hardware process.\n")
print(json.dumps({"reports": ["sine_report.txt", "sine_summary.json", "sine_comparison.png"], "final_disabled": True, "parameters_restored": True, "aborted_runs": len(aborted)}, indent=2))
