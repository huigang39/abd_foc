import argparse
from pathlib import Path
import subprocess
import sys


parser = argparse.ArgumentParser()
parser.add_argument("name")
parser.add_argument("arguments", nargs=argparse.REMAINDER)
args = parser.parse_args()
if not args.name or any(character not in "abcdefghijklmnopqrstuvwxyz0123456789_" for character in args.name):
    raise SystemExit("Use a snake_case run name")
output = Path("project/NEO_75H_LD/bench") / args.name
stdout_path = output.with_suffix(".log")
stderr_path = output.with_suffix(".err")
if output.exists() or stdout_path.exists() or stderr_path.exists():
    raise SystemExit("Run already exists")
if any(argument in ("--serial", "--output") for argument in args.arguments):
    raise SystemExit("Serial and output are fixed by this launcher")
command = ["target/bench_tools/debug/examples/bench_session.exe", "--serial", "175070275",
           "--output", str(output), *args.arguments]
with stdout_path.open("wb") as stdout, stderr_path.open("wb") as stderr:
    result = subprocess.run(command, stdout=stdout, stderr=stderr,
                            creationflags=subprocess.CREATE_NO_WINDOW | subprocess.HIGH_PRIORITY_CLASS)
print(stdout_path.read_text(encoding="utf-8", errors="replace"))
print(stderr_path.read_text(encoding="utf-8", errors="replace"), file=sys.stderr)
raise SystemExit(result.returncode)
