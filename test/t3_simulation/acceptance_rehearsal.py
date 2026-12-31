from __future__ import annotations

import argparse
from pathlib import Path
import sys
from typing import Optional, Sequence

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "test") not in sys.path:
    sys.path.insert(0, str(ROOT / "test"))

from t4_hardware import hil_smoke


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="T3 仿真联调: 复用 T4 实机验收脚本进行虚拟演练")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--boards", nargs="+", choices=sorted(hil_smoke.BOARD_PROFILES), default=["fftai", "yita"])
    parser.add_argument("--zero-hold-s", type=float)
    parser.add_argument("--motion-s", type=float)
    parser.add_argument("--stability-s", type=float)
    parser.add_argument("--report-dir", type=Path)
    args = parser.parse_args(argv)

    for board in args.boards:
        sub_argv = [
            "--board",
            board,
            "--transport",
            "virtual",
            "--bin-dir",
            str(args.bin_dir),
        ]
        for option, seconds in (
            ("--zero-hold-s", args.zero_hold_s),
            ("--motion-s", args.motion_s),
            ("--stability-s", args.stability_s),
        ):
            if seconds is not None:
                sub_argv.extend([option, str(seconds)])
        if args.report_dir:
            sub_argv.extend(["--report-dir", str(args.report_dir)])
        rc = hil_smoke.main(sub_argv)
        if rc != 0:
            return rc
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
