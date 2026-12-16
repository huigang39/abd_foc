"""Measure RTCode commands and stdio RPCs in an isolated temporary session."""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_PROJECT = ROOT / "projects/NEO_75H_LD/NEO_75H_LD.rtcode.json"


def record_fields(digests, result):
    # Include every response, even if the last iteration happens to undo a change.
    for key, value in result.items():
        encoded = json.dumps(value, sort_keys=True, separators=(",", ":")).encode()
        if key not in digests:
            digests[key] = sha256()
        digests[key].update(encoded + b"\n")


def command(binary, args, rounds, env, output_root=None):
    """Include process startup and JSON output for a single CLI command."""
    times, digests = [], {}
    for iteration in range(rounds + 1):
        cmd = [binary, *args, "--quiet", "--compact"]
        if output_root:
            output_dir = output_root / str(iteration)
            cmd.extend(["--output", output_dir])
        start = perf_counter_ns()
        output = subprocess.check_output(cmd, cwd=ROOT, env=env, timeout=60)
        times.append((perf_counter_ns() - start) / 1e6)
        result = json.loads(output)
        if output_root:
            if result.get("status") != "emitted":
                raise RuntimeError(result)
            # Output directories differ, so compare all four generated documents.
            result = {
                suffix: json.loads((output_dir / f"Bench.{suffix}.json").read_bytes())
                for suffix in ("rtcode", "rtlink", "rtstudio", "rtscope")
            }
        record_fields(digests, result)
    return median(times[1:]), {k: h.digest() for k, h in digests.items()}


def measure(binary, project, rounds, sandbox):
    calls = {
        "project.open": {"path": str(project), "syncProfiles": False},
        "project.state": {},
        "project.profile": {},
        "project.scope_profile": {},
        "project.mutate": {
            "op": "set_pointer",
            "pointer": "/instances/hw-peripherals/parameters/currentLoopDivider",
        },
        "recheck": {"op": "recheck"},
    }
    env = dict(os.environ, TMPDIR=sandbox, TEMP=sandbox, TMP=sandbox)
    init = ["init", "--name", "Bench", "--board", "neo_75h_ld", "--actuator", "neo_75h_ld"]
    with tempfile.TemporaryDirectory(dir=sandbox) as output:
        results = {
            "inspect (CLI)": command(binary, ["inspect", "--project", project], rounds, env),
            "init NEO_75H_LD (CLI)": command(binary, init, rounds, env, Path(output)),
        }
    requests = [
        (label, "project.mutate" if label == "recheck" else label, params)
        for label, params in calls.items()
    ]
    results.update(measure_rpc(binary, env, requests, rounds))
    return results


def measure_rpc(binary, env, requests, rounds):
    results = {}
    with subprocess.Popen(
        [binary, "serve", "--stdio"], cwd=ROOT, stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env,
    ) as process:
        try:
            for label, method, params in requests:
                times = []
                digests = {}
                for iteration in range(rounds + 1):
                    if params.get("op") == "set_pointer":
                        params["value"] = 1 + iteration % 2
                    request = json.dumps(dict(jsonrpc="2.0", id=1, method=method, params=params))
                    payload = request.encode() + b"\n"
                    start = perf_counter_ns()
                    process.stdin.write(payload)
                    process.stdin.flush()
                    line = process.stdout.readline()
                    times.append((perf_counter_ns() - start) / 1e6)
                    response = json.loads(line)
                    if "error" in response or not response.get("result"):
                        raise RuntimeError(response)
                    record_fields(digests, response["result"])
                results[label] = median(times[1:]), {k: h.digest() for k, h in digests.items()}
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                process.kill()
                raise
    if process.returncode:
        raise RuntimeError(f"{binary} exited with {process.returncode}")
    return results


def workspace_responses(binary, sandbox):
    env = dict(os.environ, TMPDIR=sandbox, TEMP=sandbox, TMP=sandbox)
    requests = []
    for directory in sorted((ROOT / "projects").iterdir()):
        project = directory / f"{directory.name}.rtcode.json"
        if not project.is_file():
            continue
        for method in ("project.open", "project.profile", "project.scope_profile"):
            params = {"path": str(project), "syncProfiles": False} if method == "project.open" else {}
            requests.append((f"{directory.name} {method}", method, params))
    if not requests:
        raise ValueError("No workspace projects found")
    return measure_rpc(binary, env, requests, 1)


def verify(method, expected, result):
    if result != expected:
        changed = [k for k in result.keys() | expected.keys() if result.get(k) != expected.get(k)]
        raise ValueError(f"{method}: response changed in {changed}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--project", type=Path, default=DEFAULT_PROJECT)
    parser.add_argument("--rounds", type=int, default=11)
    parser.add_argument("--verify-workspace", action="store_true",
                        help="also compare all named project states and companion profiles")
    args = parser.parse_args()
    if args.verify_workspace and not args.before:
        parser.error("--verify-workspace requires --before")
    if args.rounds < 1:
        parser.error("--rounds must be positive")
    project = args.project.resolve(strict=True)
    # Daemon discovery uses the OS temp directory. Never update an existing session.
    with tempfile.TemporaryDirectory() as sandbox:
        before = measure(args.before.resolve(), project, args.rounds, sandbox) if args.before else {}
        after = measure(args.binary.resolve(), project, args.rounds, sandbox)
        if args.verify_workspace:
            expected = workspace_responses(args.before.resolve(), sandbox)
            actual = workspace_responses(args.binary.resolve(), sandbox)
            for label, (_, value) in expected.items():
                verify(label, value, actual[label][1])
            print(f"Verified project states and profiles for {len(expected) // 3} projects")
    print(f"{project.name} | median round trip in ms | {args.rounds} samples after warmup")
    for method, (elapsed, result) in after.items():
        if before:
            original, expected = before[method]
            verify(method, expected, result)
            print(f"{method:24} {original:8.3f} -> {elapsed:8.3f}  {original / elapsed:.2f}x")
        else:
            print(f"{method:24} {elapsed:8.3f}")


if __name__ == "__main__":
    main()
