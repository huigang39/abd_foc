from __future__ import annotations

import argparse
import difflib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from typing import Any, Dict, List, Optional, Sequence


ROOT = Path(__file__).resolve().parents[2]
SNAPSHOT_DIR = ROOT / "test" / "t2_slave" / "snapshots"
EXE_SUFFIX = ".exe" if os.name == "nt" else ""
REPRESENTATIVE_PROJECTS = ("NEO_75H_LD", "YITA_100P_C")


def resolve_cc(explicit: Optional[str]) -> str:
    candidates: List[str] = []
    if explicit:
        candidates.append(explicit)
    if os.environ.get("CC"):
        candidates.append(os.environ["CC"])
    candidates.extend(["gcc", "clang", "cc"])
    for c in candidates:
        found = shutil.which(c)
        if found:
            return found
        if Path(c).is_file():
            return str(Path(c).resolve())
    if os.name == "nt":
        for p in (
            Path(r"C:\msys64\mingw64\bin\gcc.exe"),
            Path(r"C:\msys64\ucrt64\bin\gcc.exe"),
            Path(r"C:\mingw64\bin\gcc.exe"),
        ):
            if p.is_file():
                return str(p)
    raise RuntimeError("未找到主机 C 编译器 (gcc/clang), 无法提取 C 固件 ABI 契约")


def run_json_cmd(cmd: Sequence[object], env: Dict[str, str], timeout: int = 90) -> Any:
    proc = subprocess.run(
        [str(p) for p in cmd],
        cwd=ROOT,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"命令失败 (exit {proc.returncode}): {' '.join(str(p) for p in cmd)}\n"
            f"STDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
        )
    return json.loads(proc.stdout)


def extract_c_abi_contract(cc: str, env: Dict[str, str]) -> Dict[str, Any]:
    binary = ROOT / "target" / "firmware-tests" / f"test_test_interface{EXE_SUFFIX}"
    subprocess.run(
        [sys.executable, str(ROOT / "test" / "t2_slave" / "run.py"), "--cc", cc, "test_test_interface"],
        cwd=ROOT,
        env=env,
        check=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    return run_json_cmd([binary, "--dump-contracts"], env=env, timeout=30)


def build_snapshots(rtcode: Path, cc: str, env: Dict[str, str]) -> Dict[str, Any]:
    global_contracts = run_json_cmd([rtcode, "contracts", "--json"], env=env)
    c_abi = extract_c_abi_contract(cc, env)

    project_contracts: Dict[str, Any] = {}
    for name in REPRESENTATIVE_PROJECTS:
        proj_path = ROOT / "projects" / name / f"{name}.rtcode.json"
        if not proj_path.is_file():
            raise RuntimeError(f"缺少代表工程: {proj_path}")
        doc = run_json_cmd([rtcode, "contracts", "--project", proj_path, "--json"], env=env)
        project_contracts[name] = doc["project"]

    sdo_snapshot = {
        "schemaVersion": 1,
        "catalog": global_contracts["sdoCatalog"],
        "representativeProjects": {
            name: {
                "sdoMailboxAddress": proj["sdoMailboxAddress"],
                "sdo": proj["sdo"],
            }
            for name, proj in project_contracts.items()
        },
    }

    pdo_snapshot = {
        "schemaVersion": 1,
        "ethercatProtocol": global_contracts["ethercatProtocol"],
        "cAbi": {
            "hostMailbox": c_abi["hostMailbox"],
            "ethercatProtocol": c_abi["ethercatProtocol"],
        },
        "representativeProjects": {
            name: {
                "mailbox": proj["mailbox"],
                "canfd": proj["canfd"],
                "txpdo": proj["txpdo"],
                "rxpdo": proj["rxpdo"],
                "workflows": proj["workflows"],
            }
            for name, proj in project_contracts.items()
        },
    }

    flash_snapshot = {
        "schemaVersion": 1,
        "cSdoStorageAbi": c_abi["sdoStorage"],
        "representativeProjects": {
            name: {
                "mcu": proj["mcu"],
                "board": proj["board"],
                "flashLayout": proj["flashLayout"],
            }
            for name, proj in project_contracts.items()
        },
    }

    return {
        "sdo_dictionary.json": sdo_snapshot,
        "pdo_mapping.json": pdo_snapshot,
        "flash_storage_layout.json": flash_snapshot,
    }


def canonical_json(data: Any) -> str:
    return json.dumps(data, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass

    parser = argparse.ArgumentParser(description="固件层契约 Golden Snapshot 校验 (SDO 字典 / PDO 映射 / Flash 记录布局)")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--cc", help="主机 C 编译器路径")
    parser.add_argument("--update", action="store_true", help="将当前契约写入 test/t2_slave/snapshots/ 更新基线")
    args = parser.parse_args()

    rtcode = (args.bin_dir.resolve()) / f"rtcode{EXE_SUFFIX}"
    if not rtcode.is_file():
        print(f"ERROR: 未找到 {rtcode}", file=sys.stderr)
        return 1

    cc = resolve_cc(args.cc)
    env = os.environ.copy()
    env.setdefault("PYTHONUTF8", "1")
    env.setdefault("PYTHONIOENCODING", "utf-8")

    snapshots = build_snapshots(rtcode, cc, env)
    SNAPSHOT_DIR.mkdir(parents=True, exist_ok=True)

    if args.update:
        for filename, data in snapshots.items():
            path = SNAPSHOT_DIR / filename
            path.write_text(canonical_json(data), encoding="utf-8")
            print(f"UPDATED {path.relative_to(ROOT)}", flush=True)
        return 0

    mismatches = 0
    for filename, data in snapshots.items():
        path = SNAPSHOT_DIR / filename
        actual_text = canonical_json(data)
        if not path.is_file():
            print(f"FAIL {filename}: 缺少 Golden Snapshot ({path.relative_to(ROOT)}), 请先运行 --update 生成基线", file=sys.stderr)
            mismatches += 1
            continue
        expected_text = path.read_text(encoding="utf-8")
        if actual_text != expected_text:
            mismatches += 1
            diff = list(
                difflib.unified_diff(
                    expected_text.splitlines(),
                    actual_text.splitlines(),
                    fromfile=f"golden/{filename}",
                    tofile=f"actual/{filename}",
                    lineterm="",
                    n=3,
                )
            )
            print(f"FAIL {filename}: 契约与 Golden Snapshot 不一致 (若为有意变更请运行 python test/t2_slave/contracts.py --update)", file=sys.stderr)
            for line in diff[:120]:
                print(line, file=sys.stderr)
            if len(diff) > 120:
                print(f"... ({len(diff) - 120} more diff lines truncated)", file=sys.stderr)
        else:
            print(f"PASS {filename} ({len(actual_text)} bytes)", flush=True)

    if mismatches:
        return 1
    print(f"PASS: {len(snapshots)}/{len(snapshots)} 项契约 Golden Snapshot 校验通过", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
