import argparse
import os
from pathlib import Path
import subprocess
import tempfile

parser = argparse.ArgumentParser()
parser.add_argument("build", type=Path)
parser.add_argument("--cc", default="gcc")
args = parser.parse_args()
source = Path(__file__).with_name("actuator_sdo.c")
root = args.build.resolve() / "firmware"
sdo_dir = root / "s4_application" / "sdo"
if not (sdo_dir / "runtime_sdo.h").is_file():
    parser.error("pass a generated firmware build with s4_application/sdo/runtime_sdo.h")
headers = sorted({p.parent for p in root.rglob("*.h")})
units = [p for p in (root / "s3_algorithms").rglob("*.c") if "runtime" not in p.parts]
units += list(sdo_dir.rglob("*.c"))
units += list((root / "s2_hardware/board/drivers/torque_sensor").glob("*.c"))
units.append(root / "s2_hardware/board/drivers/driver_project_config.c")
for name in ("project_config", "actuator", "temperature", "lifecycle", "control_mode", "drive_state",
             "checksum", "fault", "runtime_detection_limits", "profiler",
             "event_log", "host_feedback", "host_mailbox"):
    units.append(next(root.rglob(name + ".c")))
with tempfile.TemporaryDirectory() as tmp:
    binary = Path(tmp) / ("actuator_sdo.exe" if os.name == "nt" else "actuator_sdo")
    (Path(tmp) / "platform_port.h").write_text(
        "static inline uint32_t platform_irq_save(void) { return 0; }\n"
        "static inline void platform_irq_restore(uint32_t n) { (void)n; }\n"
        "static inline void platform_fence(void) {}\n"
        "static inline uint32_t platform_counter_hz(void) { return 100000000u; }\n"
        "static inline uint32_t platform_counter_read(void) { return 0u; }\n",
        encoding="ascii",
    )
    subprocess.run([args.cc, "-std=c11", "-O1", "-flto", "-Wall", "-Wextra",
                    f"-I{tmp}", *(f"-I{d}" for d in headers), source,
                    *units, "-lm", "-o", binary], check=True)
    subprocess.run([binary], check=True)
