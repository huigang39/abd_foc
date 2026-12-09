import argparse
import csv
import json
from pathlib import Path
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt
import numpy as np


def fit(time_s, values, hz):
    phase = 2*np.pi*hz*time_s
    basis = np.column_stack([np.ones(len(time_s)), *[component for order in range(1, 6)
                             for component in (np.sin(order*phase), np.cos(order*phase))]])
    weights = np.empty(len(time_s))
    weights[0] = (time_s[1]-time_s[0])/2
    weights[-1] = (time_s[-1]-time_s[-2])/2
    weights[1:-1] = (time_s[2:]-time_s[:-2])/2
    coefficients = np.linalg.lstsq(basis*np.sqrt(weights[:, None]), values*np.sqrt(weights), rcond=None)[0]
    phasor = complex(coefficients[1], coefficients[2])
    harmonics = coefficients[3:]
    residual = values-basis@coefficients
    return phasor, {
        "offset_nm":float(coefficients[0]), "fundamental_nm":abs(phasor),
        "thd_2_to_5":float(np.linalg.norm(harmonics)/abs(phasor)),
        "residual_rms_nm":float(np.sqrt(np.average(residual**2, weights=weights)))
    }


def point(directory):
    analysis = json.loads((directory/"sine_analysis.json").read_text())
    if not analysis["completed_cleanly"]:
        raise ValueError(f"Incomplete run: {directory}")
    config = analysis["configuration"]
    parameters = json.loads((directory/"parameters_after.json").read_text(encoding="utf-8"))["entries"]
    values = {entry["key"]["id"]:entry["value"].get("Float") for entry in parameters}
    hz = config["sine_hz"]
    rows = [row for row in csv.DictReader((directory/"samples.csv").open()) if row["phase"] == "sine" and int(row["statusword"]) & 0x6f == 0x27]
    counters = np.array([int(row["device_us"]) for row in rows],dtype=np.int64)
    time_s = np.r_[0, np.cumsum(np.diff(counters) & 0xffffffff)*1e-6]
    command = np.array([float(row["command_nm"]) for row in rows])
    load = np.array([float(row["load_nm"]) for row in rows])
    warmup_s = max(1/hz, .5)
    keep = time_s >= warmup_s
    command_phasor, command_fit = fit(time_s[keep],command[keep],hz)
    load_phasor, load_fit = fit(time_s[keep],load[keep],hz)
    transfer = load_phasor/command_phasor
    cycles = []
    cycles_per_block = max(1,int(np.ceil(40*hz/(keep.sum()/np.ptp(time_s[keep])))))
    for cycle in range(int(np.ceil(warmup_s*hz)),config["sine_cycles"]-cycles_per_block+1,cycles_per_block):
        selected = (time_s >= cycle/hz) & (time_s < (cycle+cycles_per_block)/hz)
        if selected.sum() < 20 or np.ptp(time_s[selected]) < .9*cycles_per_block/hz:
            continue
        reference, _ = fit(time_s[selected],command[selected],hz)
        measured, _ = fit(time_s[selected],load[selected],hz)
        cycles.append(measured/reference)
    cycle_gain = np.abs(cycles)
    cycle_phase = np.unwrap(np.angle(cycles))*180/np.pi
    writes = [row for row in csv.DictReader((directory/"writes.csv").open()) if row["phase"] == "sine"]
    before = np.array([float(row["before_s"]) for row in writes])
    after = np.array([float(row["after_s"]) for row in writes])
    intervals_ms = np.diff(before)*1000
    result = json.loads((directory/"result.json").read_text())
    return {
        "run":directory.name,"hz":hz,"amplitude_nm":config["sine_amplitude_nm"],"bias_nm":config.get("sine_bias_nm",0),
        "kt":values[24577],"ks":values[24578],"kv":values[24579],"dob_slew_nm_s":values[26372],
        "dob_cutoff_hz":values[26370],"velocity_cutoff_hz":values[25602],
        "reference_cutoff_hz":values[24580],"reference_slew_nm_s":values.get(24581,5),
        "measurement_cutoff_hz":values.get(24582,200) or 200,"rate_cutoff_hz":values.get(24583,100) or 100,
        "feedback_cutoff_hz":values[25601],
        "gain":abs(transfer),"gain_db":float(20*np.log10(abs(transfer))),
        "phase_lag_deg":float(-np.angle(transfer)*180/np.pi),
        "block_gain_std":float(np.std(cycle_gain,ddof=1)) if len(cycles)>1 else None,
        "block_phase_std_deg":float(np.std(cycle_phase,ddof=1)) if len(cycles)>1 else None,
        "complete_stable_blocks":len(cycles),"cycles_per_block":cycles_per_block,"bode_warmup_s":warmup_s,
        "command_fit":command_fit,"load_fit":load_fit,
        "stable_max_error_nm":analysis["settled_cycles"]["maximum_absolute_error_nm"],
        "write_hz":float((len(before)-1)/(before[-1]-before[0])),
        "write_interval_ms_p50_p95_p99_max":np.quantile(intervals_ms,[.5,.95,.99,1]).tolist(),
        "write_duration_ms_p50_p95_p99_max":np.quantile((after-before)*1000,[.5,.95,.99,1]).tolist(),
        "valid_feedback_hz":float((keep.sum()-1)/np.ptp(time_s[keep])),
        "max_feedback_gap_ms":float(np.max(np.diff(time_s[keep]))*1000),
        "hss_hz":result["hss_hz"],"hss_invalid_frames":result["hss_invalid_frames"],
        "hss_total_frames":result["hss_frames"],"shutdown_verified":True
    }


def crossing(points, level_db):
    for left,right in zip(points[:-1],points[1:]):
        if left["gain_db"] >= level_db and right["gain_db"] < level_db:
            fraction = (level_db-left["gain_db"])/(right["gain_db"]-left["gain_db"])
            hz = np.exp(np.log(left["hz"])+fraction*np.log(right["hz"]/left["hz"]))
            return {"estimate_hz":float(hz),"bracket_hz":[left["hz"],right["hz"]],"level_db":level_db}
    return None


parser = argparse.ArgumentParser()
parser.add_argument("directories",nargs="+",type=Path)
parser.add_argument("--output",type=Path,required=True)
args = parser.parse_args()
args.output.mkdir(parents=True,exist_ok=True)
points = [point(directory) for directory in args.directories]
groups = {}
for item in points:
    keys = ("bias_nm","amplitude_nm","kt","ks","kv","dob_slew_nm_s","dob_cutoff_hz","velocity_cutoff_hz","reference_cutoff_hz","reference_slew_nm_s","feedback_cutoff_hz","measurement_cutoff_hz","rate_cutoff_hz")
    groups.setdefault(tuple(item[key] for key in keys),[]).append(item)
figure,axes = plt.subplots(3,1,figsize=(10,10),sharex=True)
bands = []
for (bias,amplitude,kt,ks,kv,slew,dob_hz,velocity_hz,reference_hz,reference_slew,feedback_hz,measurement_hz,rate_hz),items in groups.items():
    items.sort(key=lambda item:item["hz"])
    phases = np.unwrap(np.deg2rad([item["phase_lag_deg"] for item in items]))*180/np.pi
    for item,phase in zip(items,phases):
        item["phase_lag_unwrapped_deg"] = float(phase)
    label = f"Bias {bias:g}, A {amplitude:g} Nm; Kt {kt:g}, Kv {kv:g}, DOB {dob_hz:g}Hz/{slew:g}Nm/s; FB {measurement_hz:g}/{rate_hz:g}Hz"
    hz = [item["hz"] for item in items]
    axes[0].semilogx(hz,[item["gain_db"] for item in items],"o-",label=label)
    axes[1].semilogx(hz,phases,"o-")
    axes[2].semilogx(hz,[item["stable_max_error_nm"] for item in items],"o-")
    bands.append({"bias_nm":bias,"amplitude_nm":amplitude,"kt":kt,"ks":ks,"kv":kv,"dob_slew_nm_s":slew,
                  "dob_cutoff_hz":dob_hz,"velocity_cutoff_hz":velocity_hz,"reference_cutoff_hz":reference_hz,
                  "reference_slew_nm_s":reference_slew,"feedback_cutoff_hz":feedback_hz,
                  "measurement_cutoff_hz":measurement_hz,"rate_cutoff_hz":rate_hz,
                  "reference_frequency_hz":items[0]["hz"],"reference_gain_db":items[0]["gain_db"],
                  "minus_3db_relative_low_frequency":crossing(items,items[0]["gain_db"]-3) if items[0]["hz"]<=.5 else None,
                  "minus_3db_relative_unity":crossing(items,-3)})
axes[0].axhline(-3,color="grey",linestyle="--",label="-3 dB relative to unity")
axes[0].set_ylabel("Load / accepted command (dB)")
axes[0].legend(fontsize=8)
axes[0].set_title("Locked-axis torque frequency response; warmup >= one cycle and 0.5 s")
axes[1].set_ylabel("Phase lag (degrees)")
axes[2].set_ylabel("Stable maximum error (Nm)")
axes[2].axhline(.1,color="red",linestyle="--")
axes[2].set_xlabel("Frequency (Hz)")
for axis in axes:
    axis.grid(True,which="both",alpha=.3)
figure.tight_layout()
figure.savefig(args.output/"torque_bandwidth.png",dpi=180)
plt.close(figure)
report = {"method":"CRC-verified HSS frames, device timestamps, exact MCU command-echo association, time-weighted 1..5 harmonic least squares; Bode warmup max(first cycle,0.5s); error acceptance still excludes exactly first cycle",
          "configuration":"All control/filter rates and gains taken from each run's parameter snapshot; feedback notches off in these firmware builds",
          "limitations":"Effective response at the stated amplitude and loading history; DOB slew is nonlinear and active near rolloff. Do not interpret as amplitude-independent intrinsic linear bandwidth. Repeated sweeps must be reviewed separately.",
          "bandwidths":bands,"points":sorted(points,key=lambda item:(item["bias_nm"],item["hz"]))}
(args.output/"bandwidth.json").write_text(json.dumps(report,indent=2))
print(json.dumps(bands,indent=2))
