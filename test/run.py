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
ALL_MASTER_BINS = (*CORE_BINS, "rtcloud")
DEFAULT_SDO_PROJECT = ROOT / "projects" / "NEO_75H_LD" / "NEO_75H_LD.rtcode.json"

QUICK_STEPS = ("architecture", "code-style", "design-spec", "harness", "firmware-unit", "rust")
GUI_STEPS = ("host-ui", "sim-gui", "sim-ui-stress")

ALL_STEPS = (
    "architecture",
    "code-style",
    "design-spec",
    "harness",
    "rust",
    "build-bins",
    "cli-smoke",
    "rtcloud-smoke",
    "host-ui",
    "firmware-unit",
    "firmware-sdo",
    "firmware-contracts",
    "firmware-matrix",
    "firmware-compile",
    "sim-headless",
    "sim-gui",
    "sim-ui-stress",
    "acceptance-rehearsal",
)

LAYER_STEPS = {
    "all": ALL_STEPS,
    "sil": ALL_STEPS,
    "t1": ("architecture", "code-style", "design-spec"),
    "validation": ("architecture", "code-style", "design-spec"),
    "lint": ("architecture", "code-style", "design-spec"),
    "t2": ("harness", "rust", "build-bins", "cli-smoke", "rtcloud-smoke", "host-ui"),
    "master": ("harness", "rust", "build-bins", "cli-smoke", "rtcloud-smoke", "host-ui"),
    "host": ("harness", "rust", "build-bins", "cli-smoke", "rtcloud-smoke", "host-ui"),
    "t3": ("firmware-unit", "build-bins", "firmware-sdo", "firmware-contracts", "firmware-matrix", "firmware-compile"),
    "slave": ("firmware-unit", "build-bins", "firmware-sdo", "firmware-contracts", "firmware-matrix", "firmware-compile"),
    "firmware": ("firmware-unit", "build-bins", "firmware-sdo", "firmware-contracts", "firmware-matrix", "firmware-compile"),
    "t4": ("build-bins", "sim-headless", "sim-gui", "sim-ui-stress", "acceptance-rehearsal"),
    "simulation": ("build-bins", "sim-headless", "sim-gui", "sim-ui-stress", "acceptance-rehearsal"),
    "sim": ("build-bins", "sim-headless", "sim-gui", "sim-ui-stress", "acceptance-rehearsal"),
}

BINARY_STEPS = {
    "cli-smoke", "rtcloud-smoke", "host-ui", "firmware-sdo", "firmware-contracts",
    "firmware-matrix", "firmware-compile", "sim-headless", "sim-gui", "sim-ui-stress", "acceptance-rehearsal",
}

ALL_KNOWN_STEPS = ALL_STEPS

STEP_LAYERS = {
    "architecture": "T1 / validation",
    "code-style": "T1 / validation",
    "design-spec": "T1 / validation",
    "harness": "T2 / master",
    "rust": "T2 / master",
    "build-bins": "T2 / build",
    "cli-smoke": "T2 / master",
    "rtcloud-smoke": "T2 / master",
    "host-ui": "T2 / master",
    "firmware-unit": "T3 / slave",
    "firmware-sdo": "T3 / slave",
    "firmware-contracts": "T3 / slave",
    "firmware-matrix": "T3 / slave",
    "firmware-compile": "T3 / slave",
    "sim-headless": "T4 / simulation",
    "sim-gui": "T4 / simulation",
    "sim-ui-stress": "T4 / simulation",
    "acceptance-rehearsal": "T4 / simulation",
}

STEP_DESCRIPTIONS = {
    "architecture": "[T1/工程校验] 模块依赖边界, 分层前缀与 slave/library.json 清单门禁",
    "code-style": "[T1/工程校验] 命名约定, Serde 契约, 零注释, ASCII 标点与格式门禁",
    "design-spec": "[T1/工程校验] 工程配置, 工作台协议隔离与测试页面 14 分类设计规范门禁",
    "harness": "[T2/Master压测] 测试框架, 服务通信与异常边界压测",
    "rust": "[T2/Master压测] Rust 工作区全部单元与模块压测 (rt-shared / M1-M5)",
    "build-bins": "[T2/构建] 构建或校验 rtstudio / rtcode / rtlink / rtscope / rtcloud 二进制",
    "cli-smoke": "[T2/Master压测] rtcode CLI/工程配置服务与 rtscope 波形频谱压测",
    "rtcloud-smoke": "[T2/Master压测] rtcloud 服务端进程, CLI 子命令与 HTTP 增量同步压测",
    "host-ui": "[T2/Master压测] RTStudio 桌面 UI 压测 (示波器/布局热重载/浮窗/测试工作区)",
    "firmware-unit": "[T3/Slave压测] S1-S4 C 固件全部单元压测与源码测试探针自检",
    "firmware-sdo": "[T3/Slave压测] 固件代码生成 + SDO/Flash 磨损均衡集成压测",
    "firmware-contracts": "[T3/Slave压测] SDO 字典 / PDO 映射 / Flash ABI Golden Snapshot 契约比对",
    "firmware-matrix": "[T3/Slave压测] 全量执行器工程配置校验 + 描述包 + 代码生成矩阵压测",
    "firmware-compile": "[T3/Slave压测] 本机最新编译器 (ArmClang 6 / GCC) 全优化等级固件实编压测",
    "sim-headless": "[T4/仿真压测] 无头虚拟执行器全清单闭环压测 (对齐 hardware_tests.json)",
    "sim-gui": "[T4/仿真压测] RTStudio 桌面工作台 + 虚拟执行器全链路端到端压测",
    "sim-ui-stress": "[T4/仿真压测] RTStudio 桌面 UI + 虚拟执行器高并发与极限压力仿真",
    "acceptance-rehearsal": "[T4/仿真压测] 台架验收流程虚拟演练压测 (NEO + YITA)",
}


@dataclass
class StepResult:
    name: str
    layer: str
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
    if os.name == "nt" and not shutil.which("rc.exe", path=env.get("PATH")):
        kits_bin = Path(r"C:\Program Files (x86)\Windows Kits\10\bin")
        if kits_bin.is_dir():
            for rc in sorted(kits_bin.glob("10.*/x64/rc.exe"), reverse=True):
                path_entries.append(str(rc.parent))
                break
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
    raise StepFailure("未找到可用的主机 C 编译器 (gcc/clang), 可通过 --cc 指定路径")


def resolve_cargo(env: Dict[str, str]) -> str:
    found = shutil.which("cargo", path=env.get("PATH"))
    if not found:
        raise StepFailure("未找到 cargo, 请确认 Rust 工具链已加入 PATH")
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


def verify_bin_dir(
    bin_dir: Path,
    env: Dict[str, str],
    verbose: bool,
    required_bins: Sequence[str] = CORE_BINS,
) -> str:
    missing = [name for name in required_bins if not (bin_dir / f"{name}{EXE_SUFFIX}").is_file()]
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
    run_cmd([sys.executable, ROOT / "test" / "t1_master" / "architecture.py"], env=ctx.env, verbose=ctx.verbose)
    return "模块依赖边界, 分层前缀与源码清单门禁通过"


def step_code_style(ctx: "RunContext") -> str:
    run_cmd([sys.executable, ROOT / "test" / "t1_master" / "code_style.py"], env=ctx.env, verbose=ctx.verbose)
    return "命名, 标点, 零注释与代码格式门禁通过"


def step_design_spec(ctx: "RunContext") -> str:
    run_cmd([sys.executable, ROOT / "test" / "t1_master" / "design_spec.py"], env=ctx.env, verbose=ctx.verbose)
    return "工程配置, 工作台隔离与测试页面 14 分类设计规范通过"


def step_harness(ctx: "RunContext") -> str:
    proc = run_cmd(
        [sys.executable, "-m", "unittest", "discover", "-s", ROOT / "test" / "t1_master",
         "-p", "test_*.py", "-v"],
        env=ctx.env,
        verbose=False,
        timeout=90,
    )
    output = proc.stdout or ""
    if ctx.verbose and output:
        print(output, end="", flush=True)
    if "Ran 0 tests" in output or "Ran " not in output:
        raise StepFailure("harness 未发现任何 unittest 用例 (Ran 0 tests)", output)
    return last_line(proc, "测试入口, RPC 和台架验收异常路径回归通过")


def step_rust(ctx: "RunContext") -> str:
    cmd = [ctx.cargo, "test", "--workspace", "--locked", "--no-fail-fast"]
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
        return verify_bin_dir(ctx.bin_dir, ctx.env, ctx.verbose, CORE_BINS)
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
        "-p",
        "rtcloud",
    ]
    if ctx.profile == "release":
        cmd.append("--release")
    if ctx.offline:
        cmd.append("--offline")
    run_cmd(cmd, env=ctx.env, verbose=ctx.verbose)
    return verify_bin_dir(ctx.bin_dir, ctx.env, ctx.verbose, ALL_MASTER_BINS)


def step_cli_smoke(ctx: "RunContext") -> str:
    rtcode = ctx.bin_dir / f"rtcode{EXE_SUFFIX}"
    rtscope = ctx.bin_dir / f"rtscope{EXE_SUFFIX}"
    for binary in (rtcode, rtscope):
        if not binary.is_file():
            raise StepFailure(f"未找到 {binary}, 请先运行 build-bins 或通过 --bin-dir 指定目录")
    with tempfile.TemporaryDirectory(prefix="abd-cli-smoke-") as tmp:
        work = Path(tmp)
        proc = run_cmd(
            [rtcode, "inspect", "--project", DEFAULT_SDO_PROJECT, "--quiet", "--compact"],
            env=ctx.env,
            verbose=False,
            timeout=60,
        )
        json.loads(proc.stdout)
        from shm_support import spawn_shm_daemon, stop_daemon

        code_shm = work / "rtcode-smoke.shm"
        worker_proc, worker_client = spawn_shm_daemon(
            [str(rtcode), "shm-worker", "--shm", str(code_shm)],
            code_shm,
            ctx.env,
            ROOT,
            "rtcode",
        )
        try:
            opened = worker_client.result(
                "project.open",
                {"path": str(DEFAULT_SDO_PROJECT), "syncProfiles": False, "allowMissingSdk": True},
            )
            state = worker_client.result("project.state", {})
            contracts = worker_client.result("test.contracts", {})
            if not opened.get("projectName") or not state.get("projectName") or not isinstance(contracts, dict):
                raise StepFailure("rtcode shm-worker 返回异常", json.dumps(state, ensure_ascii=False))
            worker_client.call("server.shutdown", allow_error=True)
        finally:
            stop_daemon(worker_proc, worker_client)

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
    return "rtcode CLI/工程配置服务与 rtscope 波形分析回归通过"


def resolve_rtcloud_bin(ctx: "RunContext") -> Path:
    candidate = ctx.bin_dir / f"rtcloud{EXE_SUFFIX}"
    if candidate.is_file():
        return candidate
    if not ctx.explicit_bin_dir:
        raise StepFailure(f"未找到 {candidate}, 请先运行 build-bins 或通过 --bin-dir 指定目录")
    cmd = [ctx.cargo, "build", "--locked", "-p", "rtcloud", "--bin", "rtcloud"]
    if ctx.profile == "release":
        cmd.append("--release")
    if ctx.offline:
        cmd.append("--offline")
    run_cmd(cmd, env=ctx.env, verbose=ctx.verbose)
    fallback = (ROOT / "target" / ctx.profile / f"rtcloud{EXE_SUFFIX}").resolve()
    if not fallback.is_file():
        raise StepFailure(f"构建 rtcloud 后未找到可执行文件: {fallback}")
    return fallback


def step_rtcloud_smoke(ctx: "RunContext") -> str:
    rtcloud = resolve_rtcloud_bin(ctx)
    proc = run_cmd(
        [sys.executable, ROOT / "test" / "t1_master" / "rtcloud_smoke.py", "--rtcloud", rtcloud],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=120,
    )
    return last_line(proc, "rtcloud 服务端, CLI 与 HTTP 同步协议回归通过")


def step_host_ui(ctx: "RunContext") -> str:
    for name in CORE_BINS:
        binary = ctx.bin_dir / f"{name}{EXE_SUFFIX}"
        if not binary.is_file():
            raise StepFailure(f"未找到 {binary}, 请先运行 build-bins 或通过 --bin-dir 指定目录")
    (ROOT / "target").mkdir(exist_ok=True)
    for script, timeout in (
        ("scope_navigation.py", 120),
        ("live_presentation.py", 180),
        ("hardware_test_ui.py", 150),
    ):
        run_cmd(
            [sys.executable, ROOT / "test" / "t1_master" / script, "--bin-dir", ctx.bin_dir],
            env=ctx.env,
            verbose=ctx.verbose,
            timeout=timeout,
        )
    return "scope_navigation + live_presentation + hardware_test_ui 通过"



def step_firmware_unit(ctx: "RunContext") -> str:
    proc = run_cmd(
        [sys.executable, ROOT / "test" / "t2_slave" / "run.py", "--cc", ctx.cc, "-j", str(ctx.jobs)],
        env=ctx.env,
        verbose=ctx.verbose,
    )
    return last_line(proc, "主机侧 C 固件单元测试通过")


def step_firmware_sdo(ctx: "RunContext") -> str:
    rtcode = ctx.bin_dir / f"rtcode{EXE_SUFFIX}"
    if not rtcode.is_file():
        raise StepFailure(f"未找到 {rtcode}, 请先运行 build-bins 或通过 --bin-dir 指定目录")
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
                ROOT / "test" / "t2_slave" / "integration" / "actuator_sdo.py",
                out_dir,
                "--cc",
                ctx.cc,
            ],
            env=ctx.env,
            verbose=ctx.verbose,
            timeout=120,
        )
    return last_line(proc, "NEO_75H_LD 代码生成与 SDO 集成测试通过")


def step_firmware_contracts(ctx: "RunContext") -> str:
    cmd: List[object] = [
        sys.executable,
        ROOT / "test" / "t2_slave" / "contracts.py",
        "--bin-dir",
        ctx.bin_dir,
        "--cc",
        ctx.cc,
    ]
    if ctx.update_snapshots:
        cmd.append("--update")
    proc = run_cmd(cmd, env=ctx.env, verbose=ctx.verbose, timeout=120)
    return last_line(proc, "Golden Snapshot 契约校验通过")


def step_firmware_matrix(ctx: "RunContext") -> str:
    proc = run_cmd(
        [
            sys.executable,
            ROOT / "test" / "t2_slave" / "matrix.py",
            "--bin-dir",
            ctx.bin_dir,
            "--cross-build",
            ctx.cross_build,
            "-j",
            str(ctx.jobs),
        ],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=None if ctx.cross_build != "never" else 300,
    )
    return last_line(proc, "全工程矩阵校验通过")


def step_firmware_compile(ctx: "RunContext") -> str:
    cmd: List[object] = [
        sys.executable,
        ROOT / "test" / "t2_slave" / "firmware_compile.py",
        "--bin-dir",
        ctx.bin_dir,
    ]
    if ctx.cross_build == "always":
        cmd.append("--require-toolchains")
    proc = run_cmd(cmd, env=ctx.env, verbose=ctx.verbose, timeout=None)
    return last_line(proc, "本机最新编译器全优化等级固件编译通过")



def step_sim_headless(ctx: "RunContext") -> str:
    proc = run_cmd(
        [sys.executable, ROOT / "test" / "t3_simulation" / "virtual_e2e.py", "--bin-dir", ctx.bin_dir],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=150,
    )
    return last_line(proc, "无头虚拟执行器全清单 T3 仿真通过")


def step_sim_gui(ctx: "RunContext") -> str:
    for name in CORE_BINS:
        binary = ctx.bin_dir / f"{name}{EXE_SUFFIX}"
        if not binary.is_file():
            raise StepFailure(f"未找到 {binary}, 请先运行 build-bins 或通过 --bin-dir 指定目录")
    (ROOT / "target").mkdir(exist_ok=True)
    proc = run_cmd(
        [sys.executable, ROOT / "test" / "t3_simulation" / "virtual_actuator_e2e.py", "--bin-dir", ctx.bin_dir],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=180,
    )
    return last_line(proc, "RTStudio GUI + 虚拟执行器全链路仿真通过")


def step_sim_ui_stress(ctx: "RunContext") -> str:
    for name in CORE_BINS:
        binary = ctx.bin_dir / f"{name}{EXE_SUFFIX}"
        if not binary.is_file():
            raise StepFailure(f"未找到 {binary}, 请先运行 build-bins 或通过 --bin-dir 指定目录")
    (ROOT / "target").mkdir(exist_ok=True)
    proc = run_cmd(
        [sys.executable, ROOT / "test" / "t3_simulation" / "ui_stress_e2e.py", "--bin-dir", ctx.bin_dir],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=240,
    )
    return last_line(proc, "RTStudio GUI 极限压力仿真通过")



def step_acceptance_rehearsal(ctx: "RunContext") -> str:
    proc = run_cmd(
        [
            sys.executable,
            ROOT / "test" / "t3_simulation" / "acceptance_rehearsal.py",
            "--bin-dir",
            ctx.bin_dir,
        ],
        env=ctx.env,
        verbose=ctx.verbose,
        timeout=180,
    )
    return last_line(proc, "NEO + YITA 验收脚本虚拟演练通过 (T4)")


STEP_HANDLERS: Dict[str, Callable[["RunContext"], str]] = {
    "architecture": step_architecture,
    "code-style": step_code_style,
    "design-spec": step_design_spec,
    "harness": step_harness,
    "rust": step_rust,
    "build-bins": step_build_bins,
    "cli-smoke": step_cli_smoke,
    "rtcloud-smoke": step_rtcloud_smoke,
    "host-ui": step_host_ui,
    "firmware-unit": step_firmware_unit,
    "firmware-sdo": step_firmware_sdo,
    "firmware-contracts": step_firmware_contracts,
    "firmware-matrix": step_firmware_matrix,
    "firmware-compile": step_firmware_compile,
    "sim-headless": step_sim_headless,
    "sim-gui": step_sim_gui,
    "sim-ui-stress": step_sim_ui_stress,
    "acceptance-rehearsal": step_acceptance_rehearsal,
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
            raise SystemExit(f"未知测试项: {', '.join(unknown)} (可用: {', '.join(ALL_KNOWN_STEPS)})")
        wanted = set(args.only)
        steps = [s for s in ALL_KNOWN_STEPS if s in wanted]
    elif args.layer:
        steps = list(ALL_STEPS if args.layer == "all" else LAYER_STEPS[args.layer])
    elif args.quick:
        steps = list(QUICK_STEPS)
    else:
        steps = list(ALL_STEPS)

    skip = set(args.skip or [])
    unknown_skip = [s for s in skip if s not in STEP_HANDLERS]
    if unknown_skip:
        raise SystemExit(f"未知 --skip 项: {', '.join(unknown_skip)}")
    if args.ci and not args.with_gui:
        skip.update(GUI_STEPS)
    if args.skip_gui:
        skip.update(GUI_STEPS)
    return [s for s in steps if s not in skip]


def parse_args(argv: Optional[Sequence[str]] = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="ABD-FOC 测试入口 (T1 工程校验 | T2 Master 压测 | T3 Slave 压测 | T4 仿真压测)",
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--quick", action="store_true", help="快速校验与压测: architecture / code-style / design-spec / harness / firmware-unit / rust")
    mode.add_argument(
        "--ci",
        action="store_true",
        help="CI 模式: 运行全部无头 T1/T2/T3/T4 测试 (默认跳过桌面 GUI, 可用 --with-gui 开启)",
    )
    mode.add_argument(
        "--group",
        "--layer",
        "--level",
        "--suite",
        dest="layer",
        choices=("t1", "t2", "t3", "t4", "validation", "lint", "master", "slave", "simulation", "all", "sil", "host", "firmware", "sim"),
        help="按测试组选择: t1(工程校验) / t2(Master压测) / t3(Slave压测) / t4(仿真压测) / all",
    )
    parser.add_argument("--list", action="store_true", help="列出全部测试项并退出")
    parser.add_argument("--only", nargs="+", metavar="STEP", help="仅运行指定测试项")
    parser.add_argument("--skip", nargs="+", metavar="STEP", help="跳过指定测试项")
    parser.add_argument("--skip-gui", action="store_true", help="跳过需要桌面窗口的 GUI 测试 (host-ui / sim-gui)")
    parser.add_argument("--with-gui", action="store_true", help="在 --ci 模式下仍执行桌面 GUI 测试")
    parser.add_argument(
        "--cross-build",
        choices=("never", "auto", "always"),
        default="never",
        help="固件层全工程矩阵交叉编译策略 (默认 never; 本地有工具链时可传 auto)",
    )
    parser.add_argument("--update-snapshots", action="store_true", help="更新固件层契约 Golden Snapshot 基线")
    parser.add_argument("--bin-dir", type=Path, help="使用已构建的二进制目录 (打包脚本传入, 避免重复编译)")
    parser.add_argument("--profile", choices=("debug", "release"), default="debug", help="未指定 --bin-dir 时的 Cargo 构建配置")
    parser.add_argument("--cc", help="主机侧 C 固件测试编译器 (默认自动探测 gcc/clang)")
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
        f"### ABD-FOC 测试报告 (`{report['commit']}`) — {verdict}",
        "",
        f"- 平台: `{report['platform']['system']} ({report['platform']['machine']})` | Python `{report['platform']['python']}`",
        f"- 汇总: **{verdict}** ({report['passed']} 通过 / {report['failed']} 失败 / {report['skipped']} 跳过, 总耗时 {report['totalSeconds']}s)",
        "- 实机测试: 由研发与质检人员在 RTStudio 测试页面 (发版测试 / 样品测试) 连接真实设备执行",
        "",
        "| 分组 | 测试项 | 状态 | 耗时 | 说明 |",
        "| --- | --- | --- | ---: | --- |",
    ]
    for step in report["steps"]:
        lines.append(
            f"| {step['layer']} | `{step['name']}` | **{step['status']}** | {step['seconds']:.2f}s | {step['detail']} |"
        )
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
        print("T1/T2/T3/T4 自动测试 (T1 工程校验 | T2 Master 压测 | T3 Slave 压测 | T4 仿真压测):", flush=True)
        for name in ALL_KNOWN_STEPS:
            tag = "[quick]" if name in QUICK_STEPS else "       "
            print(f"  {name:<22} {tag}  {STEP_DESCRIPTIONS[name]}")
        print("\n实机验收与出厂质检: 请在 RTStudio 测试页面 (发版测试 / 样品测试) 连接真实设备执行.", flush=True)
        return 0

    if args.jobs < 1:
        raise SystemExit("--jobs 必须为正整数")

    steps = select_steps(args)
    if not steps:
        print("没有需要执行的测试项.", flush=True)
        return 0

    try:
        need_cc = bool({"firmware-unit", "firmware-contracts", "firmware-sdo"} & set(steps))
        cc = resolve_cc(args.cc) if need_cc else (args.cc or "")
        env = build_env(cc if need_cc else None)
        need_cargo = bool({"architecture", "code-style", "rust", "build-bins", "rtcloud-smoke"} & set(steps))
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
        f"ABD-FOC 测试入口 | commit={commit} | os={platform.system()} ({platform.machine()}) | steps={len(steps)}",
        flush=True,
    )
    if need_cc:
        print(f"  C 编译器: {cc}", flush=True)

    results: List[StepResult] = []
    started_all = time.monotonic()
    failed = False
    build_failed = False

    for index, name in enumerate(steps, start=1):
        prefix = f"[{index}/{len(steps)}] {name}"
        if build_failed and name in BINARY_STEPS:
            reason = "构建失败, 已阻止使用旧的可执行文件"
            results.append(StepResult(name, STEP_LAYERS[name], "SKIP", 0.0, reason))
            print(f"{prefix} - SKIP {reason}", flush=True)
            continue
        print(f"{prefix} - {STEP_DESCRIPTIONS[name]} ...", flush=True)
        started = time.monotonic()
        try:
            detail = STEP_HANDLERS[name](ctx)
            elapsed = time.monotonic() - started
            results.append(
                StepResult(name=name, layer=STEP_LAYERS[name], status="PASS", seconds=round(elapsed, 2), detail=detail)
            )
            print(f"  PASS ({elapsed:.2f}s) {detail}", flush=True)
        except (StepFailure, subprocess.TimeoutExpired, OSError) as err:
            build_failed |= name == "build-bins"
            elapsed = time.monotonic() - started
            failed = True
            message = str(err)
            results.append(
                StepResult(name=name, layer=STEP_LAYERS[name], status="FAIL", seconds=round(elapsed, 2), detail=message)
            )
            print(f"  FAIL ({elapsed:.2f}s) {message}", flush=True)
            output = getattr(err, "output", "")
            if output:
                if isinstance(output, bytes):
                    output = output.decode("utf-8", errors="replace")
                lines = output.splitlines()
                tail = lines[-80:]
                if len(lines) > 80:
                    earlier_hits = [
                        ln
                        for ln in lines[:-80]
                        if any(
                            tok in ln
                            for tok in (
                                "FAILED",
                                "failures:",
                                "panicked at",
                                "Assertion failed",
                                "FAIL ",
                                "error:",
                            )
                        )
                    ]
                    if earlier_hits:
                        print("  --- 关键失败摘要 ---", flush=True)
                        print("\n".join(earlier_hits[:40]), flush=True)
                    print("  --- 输出尾部 (最后 80 行) ---", flush=True)
                print("\n".join(tail), flush=True)
            if not args.keep_going:
                for remaining in steps[index:]:
                    results.append(
                        StepResult(
                            name=remaining,
                            layer=STEP_LAYERS[remaining],
                            status="SKIP",
                            seconds=0.0,
                            detail="前序失败已中止",
                        )
                    )
                break

    total_seconds = round(time.monotonic() - started_all, 2)
    passed_count = sum(1 for r in results if r.status == "PASS")
    failed_count = sum(1 for r in results if r.status == "FAIL")
    skipped_count = sum(1 for r in results if r.status == "SKIP")

    print("\n=== 测试汇总 ===", flush=True)
    for item in results:
        print(f"  {item.status:<4}  [{item.layer}]  {item.name:<18}  {item.seconds:>6.2f}s  {item.detail}", flush=True)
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
        "t4Status": "UNVERIFIED",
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
