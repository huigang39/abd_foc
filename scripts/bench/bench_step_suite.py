import argparse
import json
from pathlib import Path
import subprocess
import sys
from bench_step_analyze import analyze


parser = argparse.ArgumentParser()
parser.add_argument("prefix")
parser.add_argument("--profile",type=Path,required=True)
parser.add_argument("--verification",type=Path,required=True)
args = parser.parse_args()
verification = json.loads(args.verification.read_text())
if not all(verification["checks"].values()):
    raise SystemExit("Firmware verification must pass")
for target in (2,-2,5,-5,8,-8):
    name = f"{args.prefix}_{'p' if target > 0 else 'n'}{abs(target)}"
    command = [sys.executable,"scripts/bench_run.py",name,"--expected-build",verification["running_build_id"],
               "--apply",str(args.profile),"--pulse-nm",str(target),"--pulse-ms","5000",
               "--max-torque-nm","10","--max-current-a","3.8"]
    result = subprocess.run(command)
    if result.returncode:
        raise SystemExit(result.returncode)
    report = analyze(Path("project/NEO_75H_LD/bench")/name,{2:1,5:2,8:2.5}[abs(target)])
    print(json.dumps({key:report[key] for key in ("run","completed_cleanly","settling_to_0_1_nm_s","steady_maximum_absolute_error_nm","overshoot_nm")}),flush=True)
    if not report["completed_cleanly"] or report["steady_maximum_absolute_error_nm"] >= .1:
        raise SystemExit("Step acceptance failed")
