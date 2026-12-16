import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import time
from bench_readonly import Probe
from jlink_runtime import find_jlink


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--result", type=Path, required=True)
    parser.add_argument("--backup", type=Path, required=True)
    parser.add_argument("--serial", type=int, required=True)
    parser.add_argument("--max-torque-nm", type=float, choices=(5.0, 10.0, 55.0, 60.0), default=5.0)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--jlink-directory", type=Path)
    args = parser.parse_args()
    result = json.loads(args.result.read_text(encoding="utf-8-sig"))
    manifest = result["manifest"]
    images = manifest["images"]
    if len(images) != 1 or images[0]["core"] != "cm7" or images[0]["address"] != 0x08080000:
        raise RuntimeError("Expected only a CM7 image at 0x08080000")
    data = Path(images[0]["bin"]).read_bytes()
    if not 1024 <= len(data) <= 0x60000:
        raise RuntimeError("Image exceeds authorized CM7 sectors 4-6")
    artifact = next(a for a in result["artifacts"] if a["kind"] == "bin" and a["core"] == "cm7")
    if hashlib.sha256(data).hexdigest() != artifact["sha256"]:
        raise RuntimeError("CM7 artifact hash mismatch")
    configuration = json.loads((Path(result["root"]) / "build/reports/runtime-config.json").read_text(encoding="utf-8"))["config"]
    if configuration["torque"]["controller"]["limit_nm"] != args.max_torque_nm or configuration["command_timeout_us"] != 100000:
        raise RuntimeError("Bench torque limit and command timeout must be present")
    before = args.backup.read_bytes()
    if len(before) != 0x200000:
        raise RuntimeError("Full flash backup required")
    jlink = find_jlink(args.jlink_directory)
    args.output.mkdir(parents=True, exist_ok=False)
    firmware = (args.output / "cm7.bin").resolve()
    firmware.write_bytes(data)
    script = (args.output / "flash.jlink").resolve()
    flashed = (args.output / "flash_after.bin").resolve()
    script.write_text(f'exitonerror 1\nsi SWD\nspeed 4000\nconnect\nr\nh\nloadfile "{firmware}", 0x08080000\nverifybin "{firmware}", 0x08080000\nsavebin "{flashed}", 0x08000000, 0x200000\nr\ng\nexec Device = Cortex-M7\nexec SetSkipDebugDeInit=1\nexec SetDbgPowerDownOnClose=0\nqc\n')
    command = [jlink / "JLink.exe", "-device", "STM32H745II", "-if", "SWD", "-speed", "4000", "-autoconnect", "1", "-NoGui", "1", "-ExitOnError", "1", "-SelectEmuBySN", str(args.serial), "-CommandFile", str(script)]
    completed = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=90)
    (args.output / "flash.log").write_bytes(completed.stdout)
    if completed.returncode != 0:
        raise RuntimeError(f"J-Link failed: {completed.returncode}; inspect flash.log")
    time.sleep(2)
    probe = Probe(args.serial, args.output, jlink)
    try:
        after = flashed.read_bytes()
        checks = {
            "bootloader_and_parameter_sectors_preserved": before[:0x80000] == after[:0x80000],
            "cm4_and_bank2_preserved": before[0x100000:] == after[0x100000:],
            "sector7_preserved": before[0xE0000:0x100000] == after[0xE0000:0x100000],
            "cm7_verified": after[0x80000:0x80000+len(data)] == data,
        }
        identity = probe.read(0x2001FFC0, 64)
        (args.output / "identity.bin").write_bytes(identity)
        checks["running_build_matches"] = identity[16:48].hex() == manifest["identity"]["buildId"]
        report = {"build_id": manifest["identity"]["buildId"], "running_build_id": identity[16:48].hex(), "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest(), "checks": checks}
        (args.output / "verification.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(json.dumps(report, indent=2))
        if not all(checks.values()):
            raise RuntimeError("Flash verification failed")
    finally:
        probe.close()


if __name__ == "__main__":
    main()
