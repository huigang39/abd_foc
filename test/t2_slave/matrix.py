from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import tempfile
import threading
import time
from typing import Dict, List, Optional, Sequence, Tuple


ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "test") not in sys.path:
    sys.path.insert(0, str(ROOT / "test"))

from shm_support import ShmClient, spawn_shm_daemon, stop_daemon

EXE_SUFFIX = ".exe" if os.name == "nt" else ""


@dataclass
class ProjectMatrixResult:
    name: str
    mcu: str = ""
    board: str = ""
    inspect_ok: bool = False
    profile_ok: bool = False
    generate_ok: bool = False
    generated_files: int = 0
    cross_build_status: str = "SKIP"
    binary_sizes: Dict[str, int] = field(default_factory=dict)
    seconds: float = 0.0
    error: str = ""

    def report(self):
        return {
            "name": self.name, "mcu": self.mcu, "board": self.board,
            "inspectOk": self.inspect_ok, "profileOk": self.profile_ok, "generateOk": self.generate_ok,
            "generatedFiles": self.generated_files, "crossBuildStatus": self.cross_build_status,
            "binarySizes": self.binary_sizes, "seconds": self.seconds, "error": self.error,
        }


class RtcodeShmWorker:
    def __init__(self, rtcode: Path, env: Dict[str, str], shm_path: Path) -> None:
        self._rtcode = rtcode
        self._env = env
        self._shm_path = shm_path
        self._proc: Optional[subprocess.Popen] = None
        self._client: Optional[ShmClient] = None
        self._unsupported = False

    def _ensure_started(self) -> ShmClient:
        if self._proc is None or self._proc.poll() is not None or self._client is None or not self._client.is_alive():
            self.close()
            self._proc, self._client = spawn_shm_daemon(
                [str(self._rtcode), "shm-worker", "--shm", str(self._shm_path)],
                self._shm_path,
                self._env,
                ROOT,
                "rtcode",
            )
        return self._client

    def call_cli(self, cli_args: Sequence[object]) -> Optional[Tuple[int, str, Optional[dict]]]:
        if self._unsupported:
            return None
        str_args = [str(part) for part in cli_args]
        try:
            client = self._ensure_started()
            resp = client.call("test.cli_command", {"args": str_args}, allow_error=True, timeout=120.0)
        except Exception:
            self.close()
            return None
        if resp.get("ok") is not True:
            err = resp.get("error") or {}
            msg = str(err.get("message", err))
            if "test.cli_command" in msg:
                self._unsupported = True
                return None
            return 1, msg, None
        result = resp.get("result")
        out_text = json.dumps(result, ensure_ascii=False) if result is not None else ""
        return 0, out_text, result if isinstance(result, dict) else None

    def close(self) -> None:
        client = self._client
        proc = self._proc
        self._client = None
        self._proc = None
        if client is not None:
            try:
                if proc is not None and proc.poll() is None:
                    client.call("server.shutdown", allow_error=True, timeout=2.0)
            except Exception:
                pass
            client.close()
        if proc is not None:
            stop_daemon(proc)
        if self._shm_path.exists():
            try:
                self._shm_path.unlink()
            except OSError:
                pass


class RtcodeWorkerPool:
    def __init__(self, rtcode: Path, env: Dict[str, str], size: int) -> None:
        self._rtcode = rtcode
        self._env = env
        self._tmp_dir = tempfile.TemporaryDirectory(prefix="abd-rtcode-pool-")
        self._pool: queue.Queue[RtcodeShmWorker] = queue.Queue()
        self._all: List[RtcodeShmWorker] = []
        self._lock = threading.Lock()
        base = Path(self._tmp_dir.name)
        for idx in range(max(1, size)):
            worker = RtcodeShmWorker(rtcode, env, base / f"rtcode-worker-{idx}.shm")
            self._all.append(worker)
            self._pool.put(worker)

    def run_cli(
        self,
        cli_args: Sequence[object],
        *,
        timeout: int = 120,
    ) -> Tuple[int, str, Optional[dict]]:
        worker = self._pool.get()
        try:
            shm_res = worker.call_cli(cli_args)
        finally:
            self._pool.put(worker)
        if shm_res is not None:
            return shm_res
        cmd: List[object] = [self._rtcode, *cli_args, "--json"]
        return run_json(cmd, env=self._env, timeout=timeout)

    def close(self) -> None:
        with self._lock:
            for worker in self._all:
                worker.close()
            self._all.clear()
        try:
            self._tmp_dir.cleanup()
        except Exception:
            pass


def discover_projects(selected: Optional[Sequence[str]]) -> List[Path]:
    all_projects = sorted((ROOT / "projects").glob("*/*.rtcode.json"))
    if not all_projects:
        raise RuntimeError("projects/ 下未找到任何 *.rtcode.json 工程")
    if not selected:
        return all_projects
    wanted = set(selected)
    matched = [p for p in all_projects if p.parent.name in wanted]
    missing = wanted - {p.parent.name for p in matched}
    if missing:
        raise RuntimeError(f"未找到指定工程: {', '.join(sorted(missing))}")
    return matched


def run_json(cmd: Sequence[object], *, env: Dict[str, str], timeout: int = 120) -> Tuple[int, str, Optional[dict]]:
    argv = [str(part) for part in cmd]
    proc = subprocess.run(
        argv,
        cwd=ROOT,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
    )
    parsed = None
    if proc.stdout:
        text = proc.stdout.strip()
        start = text.find("{")
        if start >= 0:
            try:
                parsed = json.loads(text[start:])
            except Exception:
                parsed = None
    return proc.returncode, proc.stdout or "", parsed


def check_toolchain_available(
    pool: RtcodeWorkerPool,
    project_file: Path,
) -> Tuple[bool, str]:
    code, _, data = pool.run_cli(
        ["toolchains", "--cached", "--project", project_file],
        timeout=60,
    )
    if code != 0 or not isinstance(data, dict):
        return False, f"toolchains probe failed ({code})"
    toolchains = data.get("toolchains") or []
    for tc in toolchains:
        if (
            isinstance(tc, dict)
            and tc.get("matchesTarget") is True
            and tc.get("firmwareReady") is True
            and tc.get("supported") is True
        ):
            return True, str(tc.get("label") or tc.get("id") or "toolchain")
    return False, "no matching cross-compiler"


def check_one_project(
    pool: RtcodeWorkerPool,
    project_file: Path,
    *,
    cross_build: str,
    max_bin_bytes: Optional[int],
) -> ProjectMatrixResult:
    name = project_file.parent.name
    started = time.monotonic()
    res = ProjectMatrixResult(name=name)

    try:
        raw_doc = json.loads(project_file.read_text(encoding="utf-8"))
        res.mcu = str(raw_doc.get("board", {}).get("mcu", raw_doc.get("mcu", "")))
        res.board = str(raw_doc.get("board", {}).get("presetId", raw_doc.get("boardPresetId", "")))
    except Exception:
        pass

    code, out, inspect_doc = pool.run_cli(
        ["inspect", "--project", project_file, "--strict"],
        timeout=60,
    )
    if code != 0:
        res.error = f"inspect --strict 失败 (exit {code}): {out.strip()[-400:]}"
        res.seconds = round(time.monotonic() - started, 2)
        return res
    res.inspect_ok = True
    if isinstance(inspect_doc, dict):
        if not res.mcu:
            res.mcu = str(inspect_doc.get("mcu", ""))

    with tempfile.TemporaryDirectory(prefix=f"abd-matrix-{name}-") as tmp:
        out_dir = Path(tmp)

        code, out, prof_doc = pool.run_cli(
            ["profile", "--project", project_file, "--output", out_dir],
            timeout=60,
        )
        if code != 0 or not isinstance(prof_doc, dict):
            res.error = f"profile 生成失败 (exit {code}): {out.strip()[-400:]}"
            res.seconds = round(time.monotonic() - started, 2)
            return res
        for suffix in (".rtlink.json", ".rtscope.json", ".rtstudio.json"):
            matches = list(out_dir.glob(f"*{suffix}"))
            if not matches:
                res.error = f"缺少配套描述文件 *{suffix}"
                res.seconds = round(time.monotonic() - started, 2)
                return res
            json.loads(matches[0].read_text(encoding="utf-8"))
        res.profile_ok = True

        code, out, _ = pool.run_cli(
            ["generate", "--project", project_file, "--output", out_dir],
            timeout=120,
        )
        if code != 0:
            res.error = f"generate 失败 (exit {code}): {out.strip()[-400:]}"
            res.seconds = round(time.monotonic() - started, 2)
            return res
        fw_dir = out_dir / "firmware"
        if not fw_dir.is_dir():
            res.error = "generate 未产出 firmware/ 目录"
            res.seconds = round(time.monotonic() - started, 2)
            return res
        required_files = [
            fw_dir / "s4_application" / "sdo" / "runtime_sdo.h",
        ]
        for req in required_files:
            if not req.is_file():
                res.error = f"generate 缺少核心产物: {req.relative_to(out_dir)}"
                res.seconds = round(time.monotonic() - started, 2)
                return res
        res.generated_files = sum(1 for p in fw_dir.rglob("*") if p.is_file())
        if res.generated_files < 20:
            res.error = f"生成源码数量异常偏少: {res.generated_files}"
            res.seconds = round(time.monotonic() - started, 2)
            return res
        res.generate_ok = True

        if cross_build != "never":
            has_tc, tc_note = check_toolchain_available(pool, project_file)
            if has_tc or cross_build == "always":
                code, out, build_doc = pool.run_cli(
                    ["build", "--project", project_file, "--output", out_dir],
                    timeout=300,
                )
                if code != 0:
                    res.cross_build_status = "FAIL"
                    res.error = f"cross-build ({tc_note}) 失败 (exit {code}): {out.strip()[-500:]}"
                    res.seconds = round(time.monotonic() - started, 2)
                    return res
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
                if not sizes:
                    res.cross_build_status = "FAIL"
                    res.error = "cross-build 未生成 .bin 固件镜像"
                    res.seconds = round(time.monotonic() - started, 2)
                    return res
                for bname, bsize in sizes.items():
                    if bsize < 1024:
                        res.cross_build_status = "FAIL"
                        res.error = f"固件镜像 {bname} 体积异常过小 ({bsize} B)"
                        res.seconds = round(time.monotonic() - started, 2)
                        return res
                    if max_bin_bytes is not None and bsize > max_bin_bytes:
                        res.cross_build_status = "FAIL"
                        res.error = f"固件镜像 {bname} 超出体积预算 ({bsize} B > {max_bin_bytes} B)"
                        res.seconds = round(time.monotonic() - started, 2)
                        return res
                res.binary_sizes = sizes
                res.cross_build_status = "PASS"
            else:
                res.cross_build_status = "SKIP"

    res.seconds = round(time.monotonic() - started, 2)
    return res


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass

    parser = argparse.ArgumentParser(description="固件层全工程矩阵校验 (inspect + profile + generate + 可选交叉编译)")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--projects", nargs="*", help="仅校验指定工程名 (默认全部 projects/*)")
    parser.add_argument(
        "--cross-build",
        choices=("never", "auto", "always"),
        default="never",
        help="交叉编译模式: never=仅生成校验, auto=探测到对应工具链时编译, always=强制全部编译",
    )
    parser.add_argument("--max-bin-bytes", type=int, default=1024 * 1024, help="单镜像最大字节预算 (默认 1 MiB)")
    parser.add_argument("-j", "--jobs", type=int, default=max(1, min(4, os.cpu_count() or 2)))
    parser.add_argument("--json-report", type=Path, help="输出 JSON 报告路径")
    args = parser.parse_args()

    rtcode = (args.bin_dir.resolve()) / f"rtcode{EXE_SUFFIX}"
    if not rtcode.is_file():
        print(f"ERROR: 未找到 {rtcode}", file=sys.stderr)
        return 1

    projects = discover_projects(args.projects)
    env = os.environ.copy()
    env.setdefault("PYTHONUTF8", "1")
    env.setdefault("PYTHONIOENCODING", "utf-8")

    started = time.monotonic()
    worker_count = max(1, min(args.jobs, len(projects)))
    rpc_pool = RtcodeWorkerPool(rtcode, env, worker_count)
    try:
        with ThreadPoolExecutor(max_workers=worker_count) as pool:
            futures = [
                pool.submit(
                    check_one_project,
                    rpc_pool,
                    proj,
                    cross_build=args.cross_build,
                    max_bin_bytes=args.max_bin_bytes,
                )
                for proj in projects
            ]
            results = [f.result() for f in futures]
    finally:
        rpc_pool.close()

    total_s = round(time.monotonic() - started, 2)
    failed = [r for r in results if r.error]
    built = sum(1 for r in results if r.cross_build_status == "PASS")

    print(
        f"固件工程矩阵校验 | 工程数={len(results)} | cross-build={args.cross_build} (编译={built}) | 总耗时={total_s:.2f}s",
        flush=True,
    )
    print(f"  {'工程':<16} {'Inspect':<7} {'Profile':<7} {'Codegen':<10} {'Build':<6} {'耗时':>6}  说明", flush=True)
    for r in results:
        cg = f"OK({r.generated_files})" if r.generate_ok else "FAIL"
        size_note = ""
        if r.binary_sizes:
            size_note = ", ".join(f"{k}={v // 1024}KiB" for k, v in r.binary_sizes.items())
        note = r.error or size_note or f"{r.mcu}"
        print(
            f"  {r.name:<16} {'OK' if r.inspect_ok else 'FAIL':<7} {'OK' if r.profile_ok else 'FAIL':<7} "
            f"{cg:<10} {r.cross_build_status:<6} {r.seconds:>5.2f}s  {note}",
            flush=True,
        )

    if args.json_report:
        report = {
            "ok": len(failed) == 0,
            "totalProjects": len(results),
            "passed": len(results) - len(failed),
            "failed": len(failed),
            "crossBuilt": built,
            "totalSeconds": total_s,
            "projects": [r.report() for r in results],
        }
        args.json_report.parent.mkdir(parents=True, exist_ok=True)
        args.json_report.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    if failed:
        print(f"FAIL: {len(failed)}/{len(results)} 个工程矩阵校验失败", file=sys.stderr, flush=True)
        return 1
    print(f"PASS: {len(results)}/{len(results)} 个工程矩阵校验全部通过 (cross-built={built})", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
