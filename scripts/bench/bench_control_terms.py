import argparse
import csv
import json
from pathlib import Path
import numpy as np


def fit(time_s, values, hz):
    phase = 2 * np.pi * hz * time_s
    basis = np.column_stack([np.ones(len(time_s)), time_s - time_s.mean(),
                             *[value for order in range(1, 6)
                               for value in (np.sin(order * phase), np.cos(order * phase))]])
    weights = np.gradient(time_s)
    coefficients = np.linalg.lstsq(basis * np.sqrt(weights[:, None]),
                                   values * np.sqrt(weights), rcond=None)[0]
    phasor = complex(coefficients[2], coefficients[3])
    return phasor, {
        "amplitude": abs(phasor),
        "phase_deg": float(np.angle(phasor, deg=True)),
        "residual_rms": float(np.sqrt(np.average((values - basis @ coefficients) ** 2, weights=weights)))
    }


def analyze(directory):
    config = json.loads((directory / "test_config.json").read_text(encoding="utf-8"))
    if not config.get("hss_watches"):
        raise ValueError("Requires HSS diagnostic watches")
    hz = config["sine_hz"]
    watches = json.loads((directory / "watches.json").read_text(encoding="utf-8"))
    names = [watch["name"] for watch in watches]
    entries = json.loads((directory / "parameters_after.json").read_text(encoding="utf-8"))["entries"]
    parameters = {entry["key"]["id"]: entry["value"].get("Float") for entry in entries}
    rows = [row for row in csv.DictReader((directory / "samples.csv").open(encoding="utf-8"))
            if row["phase"] == "sine" and int(row["statusword"]) & 0x6f == 0x27]
    counters = np.array([int(row["device_us"]) for row in rows], dtype=np.int64)
    time_s = np.r_[0, np.cumsum(np.diff(counters) & 0xffffffff) * 1e-6]
    values = np.array([[float(value) for value in row["watch_values"].split("|")] for row in rows])
    channels = {name: values[:, index] for index, name in enumerate(names)}
    diagnostic_counter = channels["drive.sample.frame.now_us"].astype(np.int64)
    difference_us = ((diagnostic_counter - counters + 2**31) % 2**32) - 2**31
    diagnostic_time_s = time_s + difference_us * 1e-6
    keep = time_s >= max(.5, 1 / hz)
    if keep.sum() < 80 or np.ptp(time_s[keep]) < 3 / hz:
        raise ValueError("Insufficient settled diagnostic data")
    regular = {name: np.array([float(row[name]) for row in rows])
               for name in ["command_nm", "load_nm", "iq_a"]}
    command, _ = fit(time_s[keep], regular["command_nm"][keep], hz)
    kt, ks, kv = (parameters[key] for key in [0x6001, 0x6002, 0x6003])
    motor_speed = channels["drive.torque.motor_speed"] / 51.0
    output_speed = channels["drive.torque.output_speed"]
    terms = {
        "reference_term_nm": (1 + kt) * channels["drive.torque.controller.reference_nm"],
        "torque_feedback_term_nm": -kt * channels["drive.torque.controller.measured_nm"],
        "rate_feedback_term_nm": -ks * channels["drive.torque.controller.measured_rate_nm_s"],
        "velocity_feedback_term_nm": -kv * (motor_speed - output_speed),
        "dob_term_nm": channels["drive.torque.compensation_nm"]
    }
    terms["reconstructed_unclamped_effort_nm"] = sum(terms.values())
    terms["motor_output_speed_rad_s"] = motor_speed
    terms["output_encoder_speed_rad_s"] = output_speed
    terms["motor_angle_rad"] = np.unwrap(channels["drive.sample.frame.motor_angle_rad"])
    terms["output_encoder_angle_rad"] = np.unwrap(channels["drive.sample.frame.output_angle_rad"])
    unique = np.r_[True, np.diff(diagnostic_time_s) > 0]
    diagnostic_keep = keep & unique
    fitted = {}
    for name, values in [*regular.items(), *terms.items()]:
        diagnostic = name in terms
        selected = diagnostic_keep if diagnostic else keep
        times = diagnostic_time_s if diagnostic else time_s
        phasor, result = fit(times[selected], values[selected], hz)
        result["phase_relative_to_command_deg"] = float(np.angle(phasor / command, deg=True))
        fitted[name] = result
    result = {
        "run": directory.name, "frequency_hz": hz,
        "completed": (directory / "result.json").exists(),
        "diagnostic_minus_feedback_us_min_median_p95_max": np.quantile(difference_us, [0, .5, .95, 1]).tolist(),
        "fit": fitted,
        "limitations": "Diagnostic blocks are not atomic with feedback or each other. Uses their captured frame timestamp; within-control-cycle ordering remains uncertain. Output encoder angle is raw; no stiffness or sensor-delay identification is claimed. Motor reduction is the verified NEO_75H_LD ratio 51."
    }
    (directory / "control_terms.json").write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    print(json.dumps(analyze(args.directory), indent=2))
