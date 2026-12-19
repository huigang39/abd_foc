from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
import datetime as dt
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
import time
from typing import Callable, Dict, List, Optional, Sequence


ROOT = Path(__file__).resolve().parents[1]
EXE_SUFFIX = ".exe" if os.name == "nt" else ""
CORE_BINS = ("rtstudio", "rtcode", "rtlink", "rtscope")
DEFAULT_SDO_PROJECT = ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json"

QUICK_STEPS = ("architecture", "firmware", "rust")
LEVEL_STEPS = {
    "l1": ("architecture", "firmware", "rust", "build-bins", "sdo-integration", "cli-smoke"),
    "l2": ("build-bins", "project-matrix", "contracts"),
    "l3": ("build-bins", "sil-e2e", "rtstudio-gui"),
    "l4-dryrun": ("build-bins", "hil-dryrun"),
}
ALL_STEPS = (
    "architecture",
    "firmware",
    "rust",
    "build-bins",
    "project-matrix",
    "contracts",
    "sdo-integration",
    "cli-smoke",
    "sil-e2e",
    "hil-dryrun",
    "rtstudio-gui",
)
STEP_DESCRIPTIONS = {
    "architecture": "[L1] 依赖边界与 codebase/library.json 清单检查",
    "firmware": "[L1] 主机侧 C 固件单元测试与源码测试探针自检",
    "rust": "[L1] Rust 工作区全部单元测试",
    "build-bins": "[L1] 构建或校验 rtstudio/rtcode/rtlink/rtscope 二进制",
    "project-matrix": "[L2] 17 个执行器工程配置校验 + 描述包 + 代码生成 (+ 可选交叉编译)",
    "contracts": "[L2] SDO 字典 / PDO 映射 / Flash 布局 Golden Snapshot 契约比对",
    "sdo-integration": "[L1] 固件代码生成 + SDO/Flash 集成回归",
    "cli-smoke": "[L1] rtcode CLI/JSON-RPC 与 rtscope 10 万点波形分析回归",
    "sil-e2e": "[L3] 无头虚拟执行器全链路 SIL E2E (连接/SDO/标定/故障/示波器联动)",
    "hil-dryrun": "[L4] 实板台架冒烟脚本虚拟执行器自检 (NEO + YITA)",
    "rtstudio-gui": "[L3] RTStudio 隔离桌面回归 (示波器/热重载/虚拟执行器全流程 E2E)",
}


@dataclass
class StepResult:
    name: str
    status: str
    seconds: float
    detail: str = ""


class StepFailure(RuntimeError):
    def __init__(self, message: str, output: str = "") -> None:
        super().__init__(message)
        self.output = output


def build_env(cc_path: Optional[str]) -> Dict[str, str]:
    env = os.environ.copy()
    env.setdefault("PYTHONUTF8", "1")
    env.setdefault("PYTHONIOENCODING", "utf-8")
    path_entries: List[str] = []
    if not shutil.which("cargo", path=env.get("PATH")):
        local_cargo_bin = ROOT / ".tools" / "cargo" / "bin"
        local_cargo = local_cargo_bin / f"cargo{EXE_SUFFIX}"
        if local_cargo.is_file():
            env["CARGO_HOME"] = str(ROOT / ".tools" / "cargo")
            env["RUSTUP_HOME"] = str(ROOT / ".tools" / "rustup")
            path_entries.append(str(local_cargo_bin))
    if cc_path:
        cc_parent = Path(cc_path).parent
        if cc_parent.is_dir():
            path_entries.append(str(cc_parent))
    if path_entries:
        existing = env.get("PATH", "")
        env["PATH"] = os.pathsep.join([*path_entries, existing]) if existing else os.pathsep.join(path_entries)
    return env


def resolve_cc(explicit: Optional[str]) -> str:
    candidates: List[str] = []
    if explicit:
        candidates.append(explicit)
    if os.environ.get("CC"):
        candidates.append(os.environ["CC"])
    candidates.extend(["gcc", "clang", "cc"])
    for candidate in candidates:
        found = shutil.which(candidate)
        if found:
            return found
        if Path(candidate).is_file():
            return str(Path(candidate).resolve())
    if os.name == "nt":
        for win_path in (
            Path(r"C:\msys64\mingw64\bin\gcc.exe"),
            Path(r"C:\msys64\ucrt64\bin\gcc.exe"),
            Path(r"C:\mingw64\bin\gcc.exe"),
        ):
            if win_path.is_file():
                return str(win_path)
    raise StepFailure("未找到可用的主机 C 编译器（gcc/clang），可通过 --cc 指定路径")


def resolve_cargo(env: Dict[str, str]) -> str:
    found = shutil.which("cargo", path=env.get("PATH"))
    if not found:
        raise StepFailure("未找到 cargo，请确认 Rust 工具链已加入 PATH")
    return found


def run_cmd(
    cmd: Sequence[object],
    *,
    env: Dict[str, str],
    cwd: Path = ROOT,
    verbose: bool = False,
    timeout: Optional[int] = None,
) -> subprocess.CompletedProcess:
    argv = [str(part) for part in cmd]
    if verbose:
        print(f"    $ {' '.join(argv)}", flush=True)
        proc = subprocess.run(argv, cwd=cwd, env=env, timeout=timeout)
        if proc.returncode != 0:
            raise StepFailure(f"命令退出码 {proc.returncode}: {' '.join(argv)}")
        return proc
    proc = subprocess.run(
        argv,
        cwd=cwd,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )
    if proc.returncode != 0:
        raise StepFailure(f"命令退出码 {proc.returncode}: {' '.join(argv)}", proc.stdout or "")
    return proc


def git_head() -> str:
    try:
        out = subprocess.check_output(
            ["git", "rev-parse", "--short", "HEAD"],
            cwd=ROOT,
            stderr=subprocess.DEVNULL,
            text=True,
        ).strip()
        dirty = subprocess.check_output(
            ["git", "status", "--porcelain"],
            cwd=ROOT,
            stderr=subprocess.DEVNULL,
            text=True,
        ).strip()
        return f"{out}{'-dirty' if dirty else ''}"
    except Exception:
        return "unknown"


def verify_bin_dir(bin_dir: Path, env: Dict[str, str], verbose: bool) -> str:
    missing = [name for name in CORE_BINS if not (bin_dir / f"{name}{EXE_SUFFIX}").is_file()]
    if missing:
        raise StepFailure(f"目录 {bin_dir} 缺少可执行文件: {', '.join(missing)}")
    rtstudio = bin_dir / f"rtstudio{EXE_SUFFIX}"
    proc = run_cmd([rtstudio, "--version", "--json"], env=env, verbose=False, timeout=15)
    try:
        version = json.loads(proc.stdout)["version"]
    except Exception:
        version = proc.stdout.strip()
    if verbose:
        print(f"    bin_dir={bin_dir} (rtstudio {version})", flush=True)
    return f"{bin_dir.relative_to(ROOT) if bin_dir.is_relative_to(ROOT) else bin_dir} (v{version})"


def last_line(proc: subprocess.CompletedProcess, fallback: str) -> str:
    if proc.stdout:
        lines = [line.strip() for line in proc.stdout.splitlines() if line.strip()]
        if lines:
            return lines[-1]
    return fallback


def step_architecture(ctx: "RunContext") -> str:
    run_cmd([sys.executable, ROOT / "tests" / "l1" / "architecture.py"], env=ctx.env, verbose=ctx.verbose)
    return "4 项边界与清单检查通过"


def step_firmware(ctx: "RunContext") -> str:
    proc = run_cmd(
        [sys.executable, ROOT / "tests" / "l1" / "firmware" / "run.py", "--cc", ctx.cc, "-j", str(ctx.jobs)],
        env=ctx.env,
        verbose=ctx.verbose,
    )
    return last_line(proc, "主机侧 C 固件测试通过")


def step_rust(ctx: "RunContext") -> str:
    cmd = [ctx.cargo, "test", "--workspace", "--locked"]
    if ctx.offline:
        cmd.append("--offline")
    proc = run_cmd(cmd, env=ctx.env, verbose=ctx.verbose)
    if not ctx.verbose and proc.stdout:
        passed = 0
        ignored = 0
        for line in proc.stdout.splitlines():
            if line.startswith("test result: ok."):
                parts = line.split()
                for idx, token in enumerate(parts):
                    if token == "passed;" and idx > 0 and parts[idx - 1].isdigit():
                        passed += int(parts[idx - 1])
                    elif token == "ignored;" and idx > 0 and parts[idx - 1].isdigit():
                        ignored += int(parts[idx - 1])
        if passed:
            return f"{passed} passed, {ignored} ignored"
    return "Rust 工作区测试通过"


def step_build_bins(ctx: "RunContext") -> str:
    if ctx.explicit_bin_dir:
        return verify_bin_dir(ctx.bin_dir, ctx.env, ctx.verbose)
    cmd = [
        ctx.cargo,
        "build",
        "--locked",
        "--bins",
        "-p",
        "rtstudio",
        "-p",
        "rtcode",
        "-p",
        "rtlink",
        "-p",
        "rtscope",
    ]
    if ctx.profile == "release":
        cmd.append("--release")
    if ctx.offline:
        cmd.append("--offline")
    run_cmd(cmd, env=ctx.env, verbose=ctx.verbose)
    return verify_bin_dir(ctx.bin_dir, ctx.env, ctx.verbose)


def step_project_matrix(ctx: "RunContext") -> str:
    proc = run_cmd(
        [
            sys.executable,
            ROOT / "tests" / "l2" / "matrix.py",
            "--bin-dir",
            ctx.bin_dir,
            "--cross-build",
            ctx.cross_build,
            "-j",
            str(ctx.jobs),
        ],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=900 if ctx.cross_build != "never" else 300,
    )
    return last_line(proc, "全工程矩阵校验通过")


def step_contracts(ctx: "RunContext") -> str:
    cmd: List[object] = [
        sys.executable,
        ROOT / "tests" / "l2" / "contracts.py",
        "--bin-dir",
        ctx.bin_dir,
        "--cc",
        ctx.cc,
    ]
    if ctx.update_snapshots:
        cmd.append("--update")
    proc = run_cmd(cmd, env=ctx.env, verbose=ctx.verbose, timeout=120)
    return last_line(proc, "Golden Snapshot 契约校验通过")


def step_sdo_integration(ctx: "RunContext") -> str:
    rtcode = ctx.bin_dir / f"rtcode{EXE_SUFFIX}"
    if not rtcode.is_file():
        raise StepFailure(f"未找到 {rtcode}，请先运行 build-bins 或通过 --bin-dir 指定目录")
    if not DEFAULT_SDO_PROJECT.is_file():
        raise StepFailure(f"未找到 SDO 集成基准工程: {DEFAULT_SDO_PROJECT}")
    with tempfile.TemporaryDirectory(prefix="abd-sdo-integration-") as tmp:
        out_dir = Path(tmp)
        run_cmd(
            [rtcode, "generate", "--project", DEFAULT_SDO_PROJECT, "--output", out_dir, "--quiet"],
            env=ctx.env,
            verbose=ctx.verbose,
            timeout=120,
        )
        proc = run_cmd(
            [
                sys.executable,
                ROOT / "tests" / "l1" / "firmware" / "integration" / "actuator_sdo.py",
                out_dir,
                "--cc",
                ctx.cc,
            ],
            env=ctx.env,
            verbose=ctx.verbose,
            timeout=120,
        )
    return last_line(proc, "NEO_75H_LD 代码生成与 SDO 集成测试通过")


def step_cli_smoke(ctx: "RunContext") -> str:
    rtcode = ctx.bin_dir / f"rtcode{EXE_SUFFIX}"
    rtscope = ctx.bin_dir / f"rtscope{EXE_SUFFIX}"
    for binary in (rtcode, rtscope):
        if not binary.is_file():
            raise StepFailure(f"未找到 {binary}，请先运行 build-bins 或通过 --bin-dir 指定目录")
    with tempfile.TemporaryDirectory(prefix="abd-cli-smoke-") as tmp:
        work = Path(tmp)
        proc = run_cmd(
            [rtcode, "inspect", "--project", DEFAULT_SDO_PROJECT, "--quiet", "--compact"],
            env=ctx.env,
            verbose=False,
            timeout=60,
        )
        json.loads(proc.stdout)
        reqs = [
            {"jsonrpc": "2.0", "id": 1, "method": "project.open", "params": {"path": str(DEFAULT_SDO_PROJECT), "syncProfiles": False, "allowMissingSdk": True}},
            {"jsonrpc": "2.0", "id": 2, "method": "project.state", "params": {}},
            {"jsonrpc": "2.0", "id": 3, "method": "test.contracts", "params": {}},
        ]
        rpc_in = "".join(json.dumps(r) + "\n" for r in reqs)
        rpc_proc = subprocess.run(
            [str(rtcode), "serve", "--stdio"],
            cwd=ROOT,
            env=ctx.env,
            input=rpc_in,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=60,
        )
        if rpc_proc.returncode != 0:
            raise StepFailure(f"rtcode serve --stdio 失败 ({rpc_proc.returncode})", rpc_proc.stderr or "")
        replies = [json.loads(line) for line in rpc_proc.stdout.splitlines() if line.strip().startswith("{")]
        if len(replies) != len(reqs) or any(r.get("error") is not None for r in replies):
            raise StepFailure("rtcode serve --stdio 返回异常", rpc_proc.stdout)

        csv_path = work / "capture.csv"
        with csv_path.open("w", encoding="utf-8", newline="") as fh:
            fh.write("time_s,target_rad,actual_rad,iq_a\n")
            for n in range(4096):
                t = n / 2000.0
                fh.write(f"{t:.5f},{((n % 200) - 100) / 100:.3f},{((n % 200) - 100) / 110:.4f},0.25\n")
        inspect_out = run_cmd([rtscope, "inspect", "--input", csv_path, "--compact"], env=ctx.env, verbose=False, timeout=60)
        if json.loads(inspect_out.stdout).get("rows") != 4096:
            raise StepFailure("rtscope inspect 行数异常", inspect_out.stdout)
        analyze_out = run_cmd(
            [
                rtscope,
                "analyze",
                "--input",
                csv_path,
                "--signals",
                "actual_rad,iq_a",
                "--fft",
                "--reference",
                "target_rad",
                "--measured",
                "actual_rad",
                "--compact",
            ],
            env=ctx.env,
            verbose=False,
            timeout=60,
        )
        if json.loads(analyze_out.stdout).get("windowSamples") != 4096:
            raise StepFailure("rtscope analyze 样本数异常", analyze_out.stdout)
    return "rtcode CLI/RPC 与 rtscope 波形分析回归通过"


def step_sil_e2e(ctx: "RunContext") -> str:
    proc = run_cmd(
        [sys.executable, ROOT / "tests" / "l3" / "virtual_e2e.py", "--bin-dir", ctx.bin_dir],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=120,
    )
    return last_line(proc, "无头虚拟执行器全链路 SIL E2E 通过")


def step_hil_dryrun(ctx: "RunContext") -> str:
    for board in ("neo", "yita"):
        run_cmd(
            [
                sys.executable,
                ROOT / "tests" / "l4" / "hil_smoke.py",
                "--board",
                board,
                "--transport",
                "virtual",
                "--bin-dir",
                ctx.bin_dir,
                "--zero-hold-s",
                "0.3",
                "--motion-s",
                "0.3",
                "--stability-s",
                "0.3",
            ],
            env=ctx.env,
            verbose=ctx.verbose,
            timeout=90,
        )
    return "NEO + YITA 台架冒烟套件虚拟干跑通过"


def step_rtstudio_gui(ctx: "RunContext") -> str:
    for name in CORE_BINS:
        binary = ctx.bin_dir / f"{name}{EXE_SUFFIX}"
        if not binary.is_file():
            raise StepFailure(f"未找到 {binary}，请先运行 build-bins 或通过 --bin-dir 指定目录")
    (ROOT / "target").mkdir(exist_ok=True)
    for script, timeout in (
        ("scope_navigation.py", 120),
        ("live_presentation.py", 150),
        ("virtual_actuator_e2e.py", 150),
    ):
        run_cmd(
            [sys.executable, ROOT / "tests" / "l3" / script, "--bin-dir", ctx.bin_dir],
            env=ctx.env,
            verbose=ctx.verbose,
            timeout=timeout,
        )
    return "scope_navigation + live_presentation + virtual_actuator_e2e 通过"


STEP_HANDLERS: Dict[str, Callable[["RunContext"], str]] = {
    "architecture": step_architecture,
    "firmware": step_firmware,
    "rust": step_rust,
    "build-bins": step_build_bins,
    "project-matrix": step_project_matrix,
    "contracts": step_contracts,
    "sdo-integration": step_sdo_integration,
    "cli-smoke": step_cli_smoke,
    "sil-e2e": step_sil_e2e,
    "hil-dryrun": step_hil_dryrun,
    "rtstudio-gui": step_rtstudio_gui,
}


@dataclass
class RunContext:
    cargo: str
    cc: str
    env: Dict[str, str]
    bin_dir: Path
    explicit_bin_dir: bool
    profile: str
    jobs: int
    offline: bool
    verbose: bool
    cross_build: str
    update_snapshots: bool


def select_steps(args: argparse.Namespace) -> List[str]:
    if args.only:
        unknown = [s for s in args.only if s not in STEP_HANDLERS]
        if unknown:
            raise SystemExit(f"未知测试项: {', '.join(unknown)}（可用: {', '.join(ALL_STEPS)}）")
        steps = [s for s in ALL_STEPS if s in set(args.only)]
    elif args.level:
        steps = list(ALL_STEPS if args.level == "all" else LEVEL_STEPS[args.level])
    elif args.quick:
        steps = list(QUICK_STEPS)
    else:
        steps = list(ALL_STEPS)

    skip = set(args.skip or [])
    unknown_skip = [s for s in skip if s not in STEP_HANDLERS]
    if unknown_skip:
        raise SystemExit(f"未知 --skip 项: {', '.join(unknown_skip)}")
    if args.ci and not args.with_gui:
        skip.add("rtstudio-gui")
    if args.skip_gui:
        skip.add("rtstudio-gui")
    return [s for s in steps if s not in skip]


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="ABD-FOC 统一 L1-L4 回归与发版门禁入口",
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--quick", action="store_true", help="快速模式：architecture / firmware / rust")
    mode.add_argument("--ci", action="store_true", help="CI 模式：运行 L1 + L2 + 无头 L3 + L4 干跑（默认跳过桌面 GUI）")
    mode.add_argument("--level", choices=("l1", "l2", "l3", "l4-dryrun", "all"), help="按测试层级选择套件")
    parser.add_argument("--list", action="store_true", help="列出全部测试项并退出")
    parser.add_argument("--only", nargs="+", metavar="STEP", help="仅运行指定测试项")
    parser.add_argument("--skip", nargs="+", metavar="STEP", help="跳过指定测试项")
    parser.add_argument("--skip-gui", action="store_true", help="跳过 RTStudio 桌面 GUI 回归")
    parser.add_argument("--with-gui", action="store_true", help="在 --ci 模式下仍执行 RTStudio 桌面 GUI 回归")
    parser.add_argument(
        "--cross-build",
        choices=("never", "auto", "always"),
        default="never",
        help="L2 全工程矩阵交叉编译策略（默认 never；发版或本地有工具链时可传 auto）",
    )
    parser.add_argument("--update-snapshots", action="store_true", help="更新 L2 Golden Snapshot 基线")
    parser.add_argument("--bin-dir", type=Path, help="使用已构建的二进制目录（打包脚本传入，避免重复编译）")
    parser.add_argument("--profile", choices=("debug", "release"), default="debug", help="未指定 --bin-dir 时的 Cargo 构建配置")
    parser.add_argument("--cc", help="主机侧 C 固件测试编译器（默认自动探测 gcc/clang）")
    parser.add_argument("-j", "--jobs", type=int, default=max(1, min(4, os.cpu_count() or 2)), help="并发任务数")
    parser.add_argument("--offline", action="store_true", help="向 cargo 透传 --offline")
    parser.add_argument("--keep-going", action="store_true", help="某项失败后继续运行其余测试项并统一汇总")
    parser.add_argument("--verbose", action="store_true", help="实时透传子命令完整输出")
    parser.add_argument("--json-report", type=Path, help="将结构化测试报告写入指定 JSON 文件")
    parser.add_argument("--md-report", type=Path, help="将可读 Markdown 门禁报告写入指定文件")
    return parser.parse_args(argv)


def render_markdown_report(report: Dict[str, object]) -> str:
    verdict = "PASS" if report["ok"] else "FAIL"
    lines = [
        f"### ABD-FOC 回归与发版门禁报告 (`{report['commit']}`) — {verdict}",
        "",
        f"- 平台: `{report['platform']['system']} ({report['platform']['machine']})` | Python `{report['platform']['python']}`",
        f"- 汇总: **{verdict}**（{report['passed']} 通过 / {report['failed']} 失败 / {report['skipped']} 跳过，总耗时 {report['totalSeconds']}s）",
        "",
        "| 测试项 | 状态 | 耗时 | 说明 |",
        "| --- | --- | ---: | --- |",
    ]
    for step in report["steps"]:
        lines.append(f"| `{step['name']}` | **{step['status']}** | {step['seconds']:.2f}s | {step['detail']} |")
    lines.append("")
    return "\n".join(lines)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass
    args = parse_args(argv)
    if args.list:
        for name in ALL_STEPS:
            tag = "[quick]" if name in QUICK_STEPS else "       "
            print(f"  {name:<16} {tag}  {STEP_DESCRIPTIONS[name]}")
        return 0

    if args.jobs < 1:
        raise SystemExit("--jobs 必须为正整数")

    steps = select_steps(args)
    if not steps:
        print("没有需要执行的测试项。", flush=True)
        return 0

    try:
        need_cc = bool({"firmware", "contracts", "sdo-integration"} & set(steps))
        cc = resolve_cc(args.cc) if need_cc else (args.cc or "")
        env = build_env(cc if need_cc else None)
        need_cargo = bool({"architecture", "rust", "build-bins"} & set(steps))
        cargo = resolve_cargo(env) if need_cargo else "cargo"
    except StepFailure as err:
        print(f"ERROR: {err}", file=sys.stderr, flush=True)
        return 1

    if args.bin_dir:
        bin_dir = args.bin_dir.resolve()
        explicit_bin_dir = True
    else:
        bin_dir = (ROOT / "target" / args.profile).resolve()
        explicit_bin_dir = False

    ctx = RunContext(
        cargo=cargo,
        cc=cc,
        env=env,
        bin_dir=bin_dir,
        explicit_bin_dir=explicit_bin_dir,
        profile=args.profile,
        jobs=args.jobs,
        offline=args.offline,
        verbose=args.verbose,
        cross_build=args.cross_build,
        update_snapshots=args.update_snapshots,
    )

    commit = git_head()
    print(
        f"ABD-FOC 回归门禁 | commit={commit} | os={platform.system()} ({platform.machine()}) | steps={len(steps)}",
        flush=True,
    )
    if need_cc:
        print(f"  C 编译器: {cc}", flush=True)

    results: List[StepResult] = []
    started_all = time.monotonic()
    failed = False

    for index, name in enumerate(steps, start=1):
        prefix = f"[{index}/{len(steps)}] {name}"
        print(f"{prefix} - {STEP_DESCRIPTIONS[name]} ...", flush=True)
        started = time.monotonic()
        try:
            detail = STEP_HANDLERS[name](ctx)
            elapsed = time.monotonic() - started
            results.append(StepResult(name=name, status="PASS", seconds=round(elapsed, 2), detail=detail))
            print(f"  PASS ({elapsed:.2f}s) {detail}", flush=True)
        except (StepFailure, subprocess.TimeoutExpired) as err:
            elapsed = time.monotonic() - started
            failed = True
            message = str(err)
            results.append(StepResult(name=name, status="FAIL", seconds=round(elapsed, 2), detail=message))
            print(f"  FAIL ({elapsed:.2f}s) {message}", flush=True)
            output = getattr(err, "output", "")
            if output:
                tail = output.splitlines()[-80:]
                if len(output.splitlines()) > 80:
                    print("  --- 输出尾部（最后 80 行）---", flush=True)
                print("\n".join(tail), flush=True)
            if not args.keep_going:
                for remaining in steps[index:]:
                    results.append(StepResult(name=remaining, status="SKIP", seconds=0.0, detail="前序失败已中止"))
                break

    total_seconds = round(time.monotonic() - started_all, 2)
    passed_count = sum(1 for r in results if r.status == "PASS")
    failed_count = sum(1 for r in results if r.status == "FAIL")
    skipped_count = sum(1 for r in results if r.status == "SKIP")

    print("\n=== 测试汇总 ===", flush=True)
    for item in results:
        print(f"  {item.status:<4}  {item.name:<16}  {item.seconds:>6.2f}s  {item.detail}", flush=True)
    print(
        f"总计: {passed_count} 通过, {failed_count} 失败, {skipped_count} 跳过 | 总耗时 {total_seconds:.2f}s",
        flush=True,
    )

    report = {
        "timestampUtc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "commit": commit,
        "platform": {
            "system": platform.system(),
            "release": platform.release(),
            "machine": platform.machine(),
            "python": platform.python_version(),
        },
        "passed": passed_count,
        "failed": failed_count,
        "skipped": skipped_count,
        "totalSeconds": total_seconds,
        "ok": not failed,
        "steps": [asdict(item) for item in results],
    }
    if args.json_report:
        args.json_report.parent.mkdir(parents=True, exist_ok=True)
        args.json_report.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    if args.md_report:
        args.md_report.parent.mkdir(parents=True, exist_ok=True)
        args.md_report.write_text(render_markdown_report(report), encoding="utf-8")

    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
