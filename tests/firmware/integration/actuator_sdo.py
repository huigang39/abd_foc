"""Run with python tests/firmware/integration/actuator_sdo.py <rtcode build directory>."""
import argparse
from pathlib import Path
import subprocess
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("build", type=Path)
parser.add_argument("--cc", default="gcc")
parser.add_argument("--benchmark", action="store_true",
                    help="measure SDO staging and checksums on the host CPU")
args = parser.parse_args()
source = Path(__file__).with_name("benchmark_sdo.c" if args.benchmark else "actuator_sdo.c")
root = args.build.resolve() / "firmware"
if not (root / "sdo/runtime_parameters.h").is_file():
    parser.error("pass a generated firmware build with runtime_parameters.h")
headers = sorted({p.parent for p in root.rglob("*.h")})
units = [p for p in (root / "algorithms").rglob("*.c") if "runtime" not in p.parts]
units += list((root / "sdo").rglob("*.c"))
units += list((root / "hardware/board/drivers/torque_sensor").glob("*.c"))
units.append(root / "hardware/board/drivers/driver_project_config.c")
for name in ("project_config", "actuator", "temperature", "lifecycle", "control_mode", "drive_state",
             "byte_order", "checksum", "cia402", "fault", "host_feedback", "host_mailbox"):
    units.append(next(root.rglob(name + ".c")))
with tempfile.TemporaryDirectory() as tmp:
    binary = Path(tmp) / "actuator_sdo.exe"
    # Driver parsing runs on one host thread without an MCU interrupt controller.
    (Path(tmp) / "platform_port.h").write_text(
        "static inline uint32_t platform_irq_save(void) { return 0; }\n"
        "static inline void platform_irq_restore(uint32_t n) { (void)n; }\n"
        "static inline void platform_fence(void) {}\n", encoding="ascii")
    subprocess.run([args.cc, "-std=c11", "-O2" if args.benchmark else "-O1", "-flto", "-Wall", "-Wextra",
                    f"-I{tmp}", *(f"-I{d}" for d in headers), source,
                    *units, "-lm", "-o", binary], check=True)
    subprocess.run([binary], check=True)
