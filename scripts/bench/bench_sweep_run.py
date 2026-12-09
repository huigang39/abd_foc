import argparse
import json
from pathlib import Path
import subprocess
import sys
from bench_sine_analyze import analyze


parser = argparse.ArgumentParser()
parser.add_argument("points", type=Path)
parser.add_argument("--profile", type=Path, required=True)
parser.add_argument("--verification", type=Path, required=True)
parser.add_argument("--torque-limit-nm", type=float, default=10)
parser.add_argument("--max-current-a", type=float, default=3.8)
parser.add_argument("--max-speed-rad-s", type=float, default=0.5)
parser.add_argument("--max-travel-rad", type=float, default=0.15)
parser.add_argument("--fast-mailbox", action="store_true")
parser.add_argument("--plant-probe", action="store_true")
parser.add_argument("--elf", type=Path)
parser.add_argument("--command-hz", type=int, default=1000)
parser.add_argument("--hss-hz", type=int, default=750)
parser.add_argument("--swd-khz", type=int, default=8000)
parser.add_argument("--hss-watches", action="store_true")
parser.add_argument("--watch")
args = parser.parse_args()
if args.fast_mailbox and not args.elf:
    raise SystemExit("Fast mailbox requires matching --elf")
if args.hss_watches and (not args.fast_mailbox or not args.watch):
    raise SystemExit("HSS watches require fast mailbox, matching ELF and selected watches")
verification = json.loads(args.verification.read_text())
if not all(verification["checks"].values()):
    raise SystemExit("Firmware verification must pass")
build = verification["running_build_id"]
for point in json.loads(args.points.read_text()):
    command = [sys.executable, "scripts/bench_run.py", point["name"],
               "--expected-build", build, "--apply", str(args.profile), "--fast-sine",
               "--sine-amplitude-nm", str(point["amplitude_nm"]),
               "--sine-bias-nm", str(point.get("bias_nm", 0)),
               "--sine-hz", str(point["hz"]), "--sine-cycles", str(point["cycles"]),
               "--hss-hz", str(args.hss_hz), "--swd-khz", str(args.swd_khz),
               "--max-torque-nm", str(args.torque_limit_nm), "--max-current-a", str(args.max_current_a),
               "--max-speed-rad-s", str(args.max_speed_rad_s), "--max-travel-rad", str(args.max_travel_rad),
               "--command-hz", str(args.command_hz)]
    if args.fast_mailbox:
        command.extend(["--fast-mailbox","--elf",str(args.elf)])
    if args.plant_probe:
        command.append("--plant-probe")
    if args.hss_watches:
        command.extend(["--hss-watches", "--watch", args.watch])
    result = subprocess.run(command)
    if result.returncode:
        raise SystemExit(result.returncode)
    report = analyze(Path("project/NEO_75H_LD/bench") / point["name"])
    if not report["completed_cleanly"]:
        raise SystemExit("Sweep point did not complete cleanly")
    print(json.dumps({"run":point["name"], "settled":report["settled_cycles"]}), flush=True)
