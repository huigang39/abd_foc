import argparse
import json
from pathlib import Path
import subprocess
import sys
from bench_sine_analyze import analyze


parser = argparse.ArgumentParser()
parser.add_argument("prefix")
parser.add_argument("--profile", type=Path, required=True)
parser.add_argument("--verification", type=Path, required=True)
parser.add_argument("--elf", type=Path)
parser.add_argument("--swd-khz", type=int, choices=[4000, 8000, 12000, 15000, 20000], default=8000)
parser.add_argument("--command-hz", type=int, default=1500)
args = parser.parse_args()
verification = json.loads(args.verification.read_text())
if not all(verification["checks"].values()):
    raise SystemExit("Firmware verification must pass")
for suffix, amplitude, hz, cycles in (("a1_f05",1,.5,8),("a5_f01",5,.1,4),("a8_f005",8,.05,4)):
    name = f"{args.prefix}_{suffix}"
    command = [sys.executable,"scripts/bench_run.py",name,"--expected-build",verification["running_build_id"],
               "--apply",str(args.profile),"--sine-amplitude-nm",str(amplitude),"--sine-hz",str(hz),
               "--sine-cycles",str(cycles),"--sine-command-period-ms","2",
               "--max-torque-nm","10","--max-current-a","3.8"]
    if args.elf:
        command.extend(["--fast-sine","--fast-mailbox","--elf",str(args.elf),
                        "--hss-hz","750","--swd-khz",str(args.swd_khz),"--command-hz",str(args.command_hz)])
    result = subprocess.run(command)
    if result.returncode:
        raise SystemExit(result.returncode)
    report = analyze(Path("project/NEO_75H_LD/bench")/name)
    print(json.dumps({"run":name,"completed_cleanly":report["completed_cleanly"],
                      "settled":report["settled_cycles"]}),flush=True)
    if not report["settled_waveform_below_0_1_nm"]:
        raise SystemExit("Stable-cycle maximum error acceptance failed")
