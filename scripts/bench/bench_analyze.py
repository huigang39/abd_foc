import argparse
import csv
import json
import math
from pathlib import Path
import statistics


def analyze(directory, settle_s):
    rows = list(csv.DictReader((directory / "samples.csv").open(encoding="utf-8")))
    pulse = [row for row in rows if row["phase"] == "pulse" and int(row["statusword"]) & 0x6F == 0x27]
    report = {"directory": str(directory), "samples": len(rows), "faults": sorted(set(int(row["faults"]) for row in rows))}
    for key in ("load_nm", "iq_a", "speed_rad_s", "bus_v"):
        values = [float(row[key]) for row in rows if math.isfinite(float(row[key]))]
        if values:
            report[key] = {"minimum": min(values), "maximum": max(values), "mean": statistics.mean(values), "standard_deviation": statistics.pstdev(values)}
    if pulse:
        start = float(pulse[0]["host_s"])
        selected = [row for row in pulse if float(row["host_s"]) - start >= settle_s]
        errors = [float(row["command_nm"]) - float(row["load_nm"]) for row in selected]
        errors = [value for value in errors if math.isfinite(value)]
        if errors:
            absolute = sorted(abs(value) for value in errors)
            report["tracking"] = {"settle_excluded_s": settle_s, "evaluated_samples": len(errors), "evaluated_duration_s": float(selected[-1]["host_s"]) - float(selected[0]["host_s"]), "bias_nm": statistics.mean(errors), "rmse_nm": math.sqrt(statistics.mean(value*value for value in errors)), "maximum_absolute_error_nm": max(absolute), "p95_absolute_error_nm": absolute[min(len(absolute)-1, math.ceil(len(absolute)*0.95)-1)], "fraction_below_0_1_nm": sum(value < 0.1 for value in absolute)/len(absolute)}
    (directory / "analysis.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("directories", type=Path, nargs="+")
    parser.add_argument("--settle-s", type=float, default=0.1)
    args = parser.parse_args()
    print(json.dumps([analyze(path, args.settle_s) for path in args.directories], indent=2))
