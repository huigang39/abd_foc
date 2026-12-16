"""Time RTScope inspection and FFT analysis on 100000 rows of 8 CSV columns."""

import argparse
import json
import subprocess
import tempfile
from pathlib import Path
from statistics import median
from time import perf_counter_ns


def write_capture(path):
    with path.open("w", encoding="utf-8", newline="") as capture:
        capture.write("time_s,target_rad,actual_rad,torque_nm,voltage_v,iq_a,id_a,mode\n")
        for n in range(100_000):
            position = (n % 200) - 100
            current = "" if n % 101 == 0 else "0.001"
            capture.write(
                f"{n / 20_000:.5f},{position / 100:.2f},{position / 110:.5f},"
                f"-0.12,48,1e-3,{current},4\n"
            )


def measure(exe, args):
    start = perf_counter_ns()
    output = subprocess.check_output([exe, *args, "--compact"])
    return (perf_counter_ns() - start) / 1e6, json.loads(output)


def compare(executables, args, rounds):
    # Exclude warmup, alternate launch order, and check every response.
    _, expected = measure(executables[0], args)
    if expected.get("rows", expected.get("windowSamples")) != 100_000:
        raise ValueError("Incomplete capture")
    if len(executables) == 2 and measure(executables[1], args)[1] != expected:
        raise ValueError(f"{args[0]} returned different JSON on warmup")
    elapsed = [[] for _ in executables]
    order = list(range(len(executables)))
    for _ in range(rounds):
        for i in order:
            ms, result = measure(executables[i], args)
            if result != expected:
                raise ValueError(f"{args[0]} returned different JSON for {executables[i]}")
            elapsed[i].append(ms)
        order.reverse()
    if len(elapsed) == 2:
        old, new = map(median, elapsed)
        print(f"{args[0]}  {old:.2f} ms -> {new:.2f} ms  {old / new:.2f}x  identical JSON")
    else:
        print(f"{args[0]}  {median(elapsed[0]):.2f} ms")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--rounds", type=int, default=7)
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("--rounds must be positive")
    binaries = [p.resolve(strict=True) for p in (args.before, args.binary) if p]
    print(f"RTScope | median wall time | {args.rounds} samples after warmup")
    with tempfile.TemporaryDirectory() as folder:
        capture = Path(folder) / "capture.csv"
        write_capture(capture)
        compare(binaries, ["inspect", "--input", capture], args.rounds)
        compare(binaries, [
            "analyze", "--input", capture, "--signals", "actual_rad,id_a", "--fft",
            "--reference", "target_rad", "--measured", "actual_rad",
        ], args.rounds)


if __name__ == "__main__":
    main()
