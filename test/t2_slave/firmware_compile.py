from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import sys
import tempfile
import time
from typing import Dict, List, Optional, Sequence, Tuple


ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "test") not in sys.path:
    sys.path.append(str(ROOT / "test"))

from t2_slave.matrix import EXE_SUFFIX, RtcodeShmWorker, discover_projects, run_json


DEFAULT_PROJECTS = (
    "NEO_80E_GaN_FLYROUN_5010",
    "NEO_75H_LD",
    "YITA_100P_C",
)
OPTIMIZATION_RUN_ORDER = ("O2", "O0", "Og", "O1", "O3", "Os", "Oz")


@dataclass
class CompileCaseResult:
    project: str
    mcu: str
    toolchain_id: str
    toolchain_label: str
    driver: str
    version: str
    optimization: str
    ok: bool = False
    binary_sizes: Dict[str, int] = field(default_factory=dict)
    seconds: float = 0.0
    error: str = ""

    def report(self) -> dict:
        return {
            "project": self.project,
            "mcu": self.mcu,
            "toolchainId": self.toolchain_id,
            "toolchainLabel": self.toolchain_label,
            "driver": self.driver,
            "version": self.version,
            "optimization": self.optimization,
            "ok": self.ok,
            "binarySizes": self.binary_sizes,
            "seconds": self.seconds,
            "error": self.error,
        }


def parse_version_key(version: str) -> Tuple[int, ...]:
    parts: List[int] = []
    for token in str(version).strip().split("."):
        digits = "".join(ch for ch in token if ch.isdigit())
        if digits:
            parts.append(int(digits))
        else:
            parts.append(0)
    return tuple(parts)


def select_latest_toolchains(toolchains: Sequence[dict]) -> List[dict]:
    best_by_family: Dict[str, dict] = {}
    for tc in toolchains:
        if not isinstance(tc, dict):
            continue
        if not (
            tc.get("matchesTarget") is True
            and tc.get("firmwareReady") is True
            and tc.get("supported") is True
        ):
            continue
        family = str(tc.get("driver") or tc.get("compiler") or "").strip()
        if not family:
            continue
        cand_key = (
            parse_version_key(str(tc.get("version", ""))),
            str(tc.get("id", "")),
        )
        prev = best_by_family.get(family)
        if prev is None:
            best_by_family[family] = tc
            continue
        prev_key = (
            parse_version_key(str(prev.get("version", ""))),
            str(prev.get("id", "")),
        )
        if cand_key > prev_key:
            best_by_family[family] = tc
    return [best_by_family[k] for k in sorted(best_by_family)]


def ordered_optimizations(tc: dict, filter_levels: Optional[Sequence[str]] = None) -> List[str]:
    supported = [str(x) for x in (tc.get("optimizationLevels") or OPTIMIZATION_RUN_ORDER)]
    if filter_levels:
        wanted = set(filter_levels)
        supported = [lvl for lvl in supported if lvl in wanted]
    ordered = [lvl for lvl in OPTIMIZATION_RUN_ORDER if lvl in supported]
    for lvl in supported:
        if lvl not in ordered:
            ordered.append(lvl)
    return ordered


def run_worker_cli(
    worker: RtcodeShmWorker,
    rtcode: Path,
    env: Dict[str, str],
    cli_args: Sequence[object],
    timeout: int = 300,
) -> Tuple[int, str, Optional[dict]]:
    shm_res = worker.call_cli(cli_args)
    if shm_res is not None:
        return shm_res
    return run_json([rtcode, *cli_args, "--json"], env=env, timeout=timeout)


def set_project_build_options(doc: dict, tc: dict, optimization: str) -> None:
    if isinstance(doc.get("firmware"), dict) and isinstance(doc["firmware"].get("build"), dict):
        build = doc["firmware"]["build"]
    else:
        build = doc.setdefault("build", {})
    build["compiler"] = tc["compiler"]
    build["version"] = tc["version"]
    build["toolchainId"] = tc["id"]
    build["optimization"] = optimization


def collect_binary_sizes(out_dir: Path, build_doc: Optional[dict]) -> Dict[str, int]:
    sizes: Dict[str, int] = {}
    build_dir = out_dir / "build"
    if build_dir.is_dir():
        for bin_file in sorted(build_dir.glob("*.bin")):
            sizes[bin_file.name] = bin_file.stat().st_size
    if isinstance(build_doc, dict):
        for artifact in build_doc.get("artifacts", []) or []:
            if isinstance(artifact, dict) and artifact.get("kind") in {"bin", "slave-image"}:
                p = Path(str(artifact.get("path", "")))
                if p.is_file():
                    sizes[p.name] = p.stat().st_size
    return sizes


def compile_project_matrix(
    worker: RtcodeShmWorker,
    rtcode: Path,
    env: Dict[str, str],
    project_file: Path,
    toolchains: Sequence[dict],
    filter_levels: Optional[Sequence[str]],
) -> List[CompileCaseResult]:
    name = project_file.parent.name
    base_doc = json.loads(project_file.read_text(encoding="utf-8"))
    mcu = str(base_doc.get("board", {}).get("mcu", base_doc.get("mcu", "")))
    results: List[CompileCaseResult] = []
    for tc in toolchains:
        driver = str(tc.get("driver") or tc.get("compiler") or "")
        version = str(tc.get("version") or "")
        label = str(tc.get("label") or f"{driver} {version}").strip()
        tc_id = str(tc.get("id") or "")
        levels = ordered_optimizations(tc, filter_levels)
        with tempfile.TemporaryDirectory(prefix=f"fw-compile-{name}-{driver}-") as tmp:
            out_dir = Path(tmp)
            tmp_project = out_dir / project_file.name
            for opt in levels:
                started = time.monotonic()
                case = CompileCaseResult(
                    project=name,
                    mcu=mcu,
                    toolchain_id=tc_id,
                    toolchain_label=label,
                    driver=driver,
                    version=version,
                    optimization=opt,
                )
                doc = json.loads(json.dumps(base_doc))
                set_project_build_options(doc, tc, opt)
                tmp_project.write_text(json.dumps(doc, ensure_ascii=False), encoding="utf-8")
                code, out, build_doc = run_worker_cli(
                    worker,
                    rtcode,
                    env,
                    ["build", "--project", tmp_project, "--output", out_dir],
                    timeout=300,
                )
                case.seconds = round(time.monotonic() - started, 2)
                if code != 0:
                    flat = " | ".join(line.strip() for line in out.splitlines() if line.strip())
                    case.error = f"编译失败 (exit {code}): {flat[-600:]}"
                    results.append(case)
                    continue
                sizes = collect_binary_sizes(out_dir, build_doc)
                if not sizes:
                    case.error = "编译未生成任何 .bin 固件镜像"
                    results.append(case)
                    continue
                too_small = [f"{k}={v}B" for k, v in sizes.items() if v < 1024]
                if too_small:
                    case.error = f"固件镜像体积异常过小: {', '.join(too_small)}"
                    results.append(case)
                    continue
                case.binary_sizes = sizes
                case.ok = True
                results.append(case)
                detail = ", ".join(f"{k}={v // 1024}KiB" for k, v in case.binary_sizes.items())
                print(
                    f"  PASS  {case.project:<25}  {case.toolchain_label:<22}  "
                    f"-{case.optimization:<3}  {case.seconds:>5.2f}s  {detail}",
                    flush=True,
                )
            for item in results:
                if not item.ok and item.project == name and item.toolchain_id == tc_id:
                    print(
                        f"  FAIL  {item.project:<25}  {item.toolchain_label:<22}  "
                        f"-{item.optimization:<3}  {item.seconds:>5.2f}s  {item.error}",
                        flush=True,
                    )
    return results


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass

    parser = argparse.ArgumentParser(
        description="固件全优化等级与本机各类型最新编译器实编回归测试"
    )
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument(
        "--projects",
        nargs="*",
        help="指定测试工程名 (默认覆盖 STM32H745 单镜像/分层与 HPM5E3Y 代表工程)",
    )
    parser.add_argument(
        "--optimizations",
        nargs="*",
        help="仅测试指定优化等级 (默认测试各编译器支持的全部优化等级)",
    )
    parser.add_argument(
        "--require-toolchains",
        action="store_true",
        help="若本机未检测到任何可用交叉编译器则直接报错失败",
    )
    parser.add_argument("--json-report", type=Path, help="输出 JSON 报告路径")
    args = parser.parse_args(argv)

    rtcode = args.bin_dir.resolve() / f"rtcode{EXE_SUFFIX}"
    if not rtcode.is_file():
        print(f"ERROR: 未找到 {rtcode}", file=sys.stderr)
        return 1

    project_names = args.projects if args.projects else DEFAULT_PROJECTS
    projects = discover_projects(project_names)
    env = os.environ.copy()
    env.setdefault("PYTHONUTF8", "1")
    env.setdefault("PYTHONIOENCODING", "utf-8")

    started_all = time.monotonic()
    all_results: List[CompileCaseResult] = []
    skipped_projects: List[str] = []

    with tempfile.TemporaryDirectory(prefix="abd-fw-worker-") as worker_tmp:
        worker = RtcodeShmWorker(rtcode, env, Path(worker_tmp) / "rtcode-fw.shm")
        try:
            run_worker_cli(worker, rtcode, env, ["toolchains"], timeout=60)
            for proj in projects:
                code, out, data = run_worker_cli(
                    worker,
                    rtcode,
                    env,
                    ["toolchains", "--cached", "--project", proj],
                    timeout=60,
                )
                if code != 0 or not isinstance(data, dict):
                    print(
                        f"ERROR: 探测工程 {proj.parent.name} 可用编译器失败: {out.strip()[-300:]}",
                        file=sys.stderr,
                    )
                    return 1
                selected = select_latest_toolchains(data.get("toolchains") or [])
                if not selected:
                    skipped_projects.append(proj.parent.name)
                    continue
                proj_results = compile_project_matrix(
                    worker,
                    rtcode,
                    env,
                    proj,
                    selected,
                    args.optimizations,
                )
                all_results.extend(proj_results)
        finally:
            worker.close()

    total_s = round(time.monotonic() - started_all, 2)
    failed = [r for r in all_results if not r.ok]

    if args.json_report:
        report = {
            "ok": len(failed) == 0 and (bool(all_results) or not args.require_toolchains),
            "totalBuilds": len(all_results),
            "passed": len(all_results) - len(failed),
            "failed": len(failed),
            "skippedProjects": skipped_projects,
            "totalSeconds": total_s,
            "cases": [r.report() for r in all_results],
        }
        args.json_report.parent.mkdir(parents=True, exist_ok=True)
        args.json_report.write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )

    if not all_results:
        if args.require_toolchains:
            print("FAIL: 本机未检测到任何匹配的交叉编译器", file=sys.stderr, flush=True)
            return 1
        print("SKIP: 本机未安装交叉编译器, 跳过固件实编矩阵", flush=True)
        return 0

    if failed:
        print(
            f"FAIL: {len(failed)}/{len(all_results)} 组固件编译失败 (总耗时 {total_s:.2f}s)",
            file=sys.stderr,
            flush=True,
        )
        return 1

    families = sorted({r.toolchain_label for r in all_results})
    levels = sorted({r.optimization for r in all_results})
    print(
        f"PASS: {len(all_results)}/{len(all_results)} 组固件全优化等级编译通过 "
        f"({', '.join(families)} | {', '.join(levels)} | {total_s:.2f}s)",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
