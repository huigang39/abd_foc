from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass, field
import datetime as dt
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
import time
from typing import Any, Dict, Optional, Sequence, Tuple


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "test"))
from t4_hardware.acceptance import (
    as_f32, check_connection, check_feedback, choose_target, finite, flash_entry, mutation_context,
    rms, sample_telemetry, unsigned, validate_options,
)
from shm_support import ShmClient, spawn_shm_daemon, stop_daemon

EXE_SUFFIX = ".exe" if os.name == "nt" else ""


@dataclass(frozen=True)
class BoardProfile:
    id: str
    label: str
    project_rel: str
    jlink_device: str
    min_bus_v: float = 18.0
    max_bus_v: float = 62.0
    min_temp_c: float = 5.0
    max_temp_c: float = 75.0
    max_zero_velocity_rms: float = 0.08
    max_zero_current_rms: float = 1.5
    max_low_velocity_current_a: float = 5.0
    max_encoder_jitter_rad: float = 0.02
    min_sample_hz: float = 20.0
    sdo_test_key: str = "sdo.3102"


BOARD_PROFILES: Dict[str, BoardProfile] = {
    "fftai": BoardProfile(
        id="fftai",
        label="FFTAI 代表板 (NEO_75H_LD · STM32H745)",
        project_rel="projects/NEO_75H_LD/NEO_75H_LD.rtcode.json",
        jlink_device="STM32H745II",
    ),
    "yita": BoardProfile(
        id="yita",
        label="YITA 代表板 (YITA_100P_C · HPM5E3Y)",
        project_rel="projects/YITA_100P_C/YITA_100P_C.rtcode.json",
        jlink_device="HPM5E31",
    ),
}


@dataclass
class CheckItem:
    stage: str
    name: str
    status: str
    seconds: float
    detail: str
    metrics: Dict[str, Any] = field(default_factory=dict)


def run_stage_flash(
    rtlink: Path,
    board: BoardProfile,
    args: argparse.Namespace,
    env: Dict[str, str],
) -> CheckItem:
    started = time.monotonic()
    if args.skip_flash or not args.firmware:
        reason = "虚拟执行器模式跳过物理烧录" if args.transport == "virtual" else "已指定跳过烧录 (未传 --firmware 或传 --skip-flash)"
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="SKIP",
            seconds=round(time.monotonic() - started, 2),
            detail=reason,
        )

    fw = args.firmware.resolve()
    if not fw.is_file():
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="FAIL",
            seconds=round(time.monotonic() - started, 2),
            detail=f"找不到固件镜像文件: {fw}",
        )

    try:
        inspect_cmd = [str(rtlink), "flash-inspect", "--file", str(fw), "--json"]
        if args.flash_address:
            inspect_cmd.extend(["--address", args.flash_address])
        inspect_out = subprocess.check_output(inspect_cmd, cwd=ROOT, env=env, text=True, timeout=30)
        inspect_doc = json.loads(inspect_out)

        sha = str(inspect_doc.get("fileSha256") or inspect_doc.get("sha256") or "")
        if args.transport == "virtual":
            return CheckItem(
                stage="flash",
                name="固件烧录与镜像校验",
                status="PASS",
                seconds=round(time.monotonic() - started, 2),
                detail=f"镜像解析通过 ({fw.name}, sha256={sha[:12]}...) [virtual dry-run]",
                metrics={"file": fw.name, "sha256": sha},
            )

        device = args.device or board.jlink_device
        flash_cmd = [str(rtlink), "flash-write", "--file", str(fw), "--device", device, "--json"]
        verify_cmd = [str(rtlink), "flash-verify", "--file", str(fw), "--device", device, "--json"]
        if args.probe:
            flash_cmd.extend(["--probe", str(args.probe)])
            verify_cmd.extend(["--probe", str(args.probe)])
        if args.flash_address:
            flash_cmd.extend(["--address", args.flash_address])
            verify_cmd.extend(["--address", args.flash_address])

        subprocess.run(flash_cmd, cwd=ROOT, env=env, check=True, timeout=120)
        subprocess.run(verify_cmd, cwd=ROOT, env=env, check=True, timeout=90)
        time.sleep(1.0)
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="PASS",
            seconds=round(time.monotonic() - started, 2),
            detail=f"烧录并逐字节校验通过 ({fw.name})",
            metrics={"file": fw.name, "device": device, "sha256": sha},
        )
    except Exception as err:
        return CheckItem(
            stage="flash",
            name="固件烧录与镜像校验",
            status="FAIL",
            seconds=round(time.monotonic() - started, 2),
            detail=str(err),
        )


class Bench:
    def __init__(self, link: ShmClient, board: BoardProfile, args: argparse.Namespace):
        self.call = link.result
        self.board = board
        self.args = args
        self.session = None
        self.armed = False
        self.device_sn = args.device_sn or f"HIL-{board.id.upper()}"
        self.stationary_grace_s = 1.0 if args.transport == "virtual" else 0.0

    def configure(self):
        args = self.args
        config = {"transport": args.transport, "sampleHz": args.sample_hz}
        if args.transport == "debugger":
            if args.probe:
                config["debuggerProbe"] = args.probe
            config["debuggerDevice"] = args.device or self.board.jlink_device
        elif args.transport == "can":
            if args.protocol:
                config["canProtocol"] = args.protocol
            if args.adapter:
                config["canAdapter"] = args.adapter
            config["canNodeId"] = args.node_id
        elif args.transport == "ethernet":
            if args.protocol:
                config["ethernetProtocol"] = args.protocol
            if args.nic:
                config["ethernetNic"] = args.nic
            if args.host:
                config["ethernetHost"] = args.host
            config["ethernetSlave"] = args.slave
        state = self.call("device.configure", config)
        if state.get("transport") != args.transport:
            raise RuntimeError("通信方式未按预期配置")

    def connect(self):
        result = self.call("device.connect", {"deviceSn": self.device_sn})
        if result.get("connected") is not True:
            raise RuntimeError(f"连接失败: {result.get('notice')}")
        state = result.get("state") or result
        session = state.get("deviceSessionId")
        check_connection(state, session)
        self.session = session
        deadline = time.monotonic() + 5
        while True:
            state = self.call("device.query", {"view": "fast"})
            check_connection(state, self.session)
            if state.get("transport") != self.args.transport or state.get("deviceSn") != self.device_sn:
                raise RuntimeError("设备标识或通信方式已变化")
            rate = finite(state.get("actualSampleHz"), "actualSampleHz")
            if rate >= self.board.min_sample_hz and state.get("feedbackFresh"):
                break
            if time.monotonic() >= deadline:
                raise RuntimeError(f"未收到稳定遥测, 采样率 {rate:.1f} Hz")
            time.sleep(0.04)
        tx = check_feedback(state, self.board, self.session, enabled=False)
        for name in ("motor_position_rad", "output_position_rad", "output_velocity_rad_s"):
            finite(tx.get(name), name)
        bus, status = tx["bus_voltage_v"], int(tx["statusword"])
        return (
            f"{self.args.transport}, {rate:.0f} Hz, 母线电压 {bus:.2f} V, 状态字 0x{status:04X}",
            {"sampleHz": round(rate, 1), "busVoltageV": round(bus, 3), "statusword": status, "faultBits": 0},
        )

    def scoped(self, method, **params):
        if self.session is None:
            raise RuntimeError("缺少设备会话")
        return self.call(method, {"expectedSessionId": self.session, **params})

    def read(self, enabled=None):
        state = self.call("device.query", {"view": "feedback"})
        tx = check_feedback(state, self.board, self.session, enabled, 9 if enabled else None)
        return state, tx

    def disable(self, *, force: bool = False):
        if not self.armed and not force:
            return
        try:
            self.scoped("device.disable")
        except Exception:
            self.call("device.disable")
            if not self.armed:
                return
        deadline = time.monotonic() + 2
        while True:
            state = self.call("device.query", {"view": "feedback"})
            check_connection(state, self.session)
            if state.get("feedbackFresh") and state.get("enabled") is False:
                tx = state.get("txpdoValues") or {}
                status = unsigned(tx.get("statusword"), "CiA 402 状态字", 65535)
                if status and not status & 4:
                    self.armed = False
                    return
            if time.monotonic() >= deadline:
                raise RuntimeError("未确认驱动器失能, 请检查台架")
            time.sleep(0.02)

    def disconnect(self):
        if self.session is None:
            return
        self.scoped("device.disconnect")
        self.session = None

    def enable(self):
        self.read(False)
        self.scoped("pdo.write", writes={"rxpdo.mode": 9})
        self.armed = True
        self.scoped("pdo.enable_neutral", expectedMode=9)
        deadline = time.monotonic() + 4
        while True:
            state, tx = self.read()
            if state["enabled"] and tx.get("feedback_mode") == 9:
                return
            if time.monotonic() >= deadline:
                raise RuntimeError("未按时使能并回显 CSV 模式")
            time.sleep(0.02)

    def measure_velocity(self, command):
        duration_ms = round(self.args.motion_s * 1000)
        end = time.monotonic() + duration_ms / 1000
        self.scoped("pdo.jog", expectedMode=9, velocity=command, durationMs=duration_ms)
        samples = sample_telemetry(
            lambda: self.read(True), self.args.motion_s, ("output_velocity_rad_s", "iq_a"),
            deadline=end - 0.01,
        )
        self.disable()
        tail = samples[len(samples) // 2:]
        velocity = statistics.fmean(sample["output_velocity_rad_s"] for sample in tail)
        if velocity / command < 0.45:
            raise RuntimeError(f"低速跟踪不足: 实际 {velocity:.3f} rad/s, 指令 {command:.3f} rad/s")
        return velocity, max(abs(sample["iq_a"]) for sample in samples)

    def wait_settled(self, timeout: float = 1.5):
        threshold = max(0.15, abs(self.args.low_velocity_rad_s) * 0.25)
        deadline = time.monotonic() + timeout
        while True:
            _, tx = self.read(False)
            velocity = abs(finite(tx.get("output_velocity_rad_s"), "output_velocity_rad_s"))
            if velocity <= threshold or time.monotonic() >= deadline:
                return
            time.sleep(0.03)

    def closed_loop(self):
        try:
            self.enable()
            zero = sample_telemetry(
                lambda: self.read(True), self.args.zero_hold_s, ("output_velocity_rad_s", "iq_a"),
                grace_s=self.stationary_grace_s,
            )
            velocity_rms = rms([sample["output_velocity_rad_s"] for sample in zero])
            current_rms = rms([sample["iq_a"] for sample in zero])
            if velocity_rms > self.board.max_zero_velocity_rms or current_rms > self.board.max_zero_current_rms:
                raise RuntimeError(f"零速有效值超限: 速度 {velocity_rms:.4f} rad/s, q 轴电流 {current_rms:.3f} A")
            forward, first_peak = self.measure_velocity(self.args.low_velocity_rad_s)
            self.wait_settled()
            self.enable()
            reverse, second_peak = self.measure_velocity(-self.args.low_velocity_rad_s)
            peak = max(first_peak, second_peak)
            self.read(False)
            return (
                f"零速速度有效值 {velocity_rms:.4f} rad/s, 正转 {forward:.3f} rad/s, "
                f"反转 {reverse:.3f} rad/s, q 轴峰值电流 {peak:.2f} A",
                {"zeroVelocityRms": round(velocity_rms, 5), "zeroCurrentRms": round(current_rms, 4),
                 "forwardMeanRadS": round(forward, 4), "reverseMeanRadS": round(reverse, 4),
                 "peakCurrentA": round(peak, 4)},
            )
        finally:
            self.disable()

    def stability(self):
        time.sleep(0.25)
        samples = sample_telemetry(
            lambda: self.read(False), self.args.stability_s,
            ("motor_temp_c", "inverter_temp_c", "output_position_rad", "motor_position_rad"),
            grace_s=self.stationary_grace_s,
        )
        motor = statistics.fmean(s["motor_temp_c"] for s in samples)
        inverter = statistics.fmean(s["inverter_temp_c"] for s in samples)

        def jitter(channel):
            position = [s[channel] for s in samples]
            return max(position) - min(position)

        output_jitter = jitter("output_position_rad")
        if output_jitter > self.board.max_encoder_jitter_rad:
            raise RuntimeError(f"输出轴编码器静止抖动超限: {output_jitter:.5f} rad")
        return (
            f"电机温度 {motor:.1f} °C, 驱动板温度 {inverter:.1f} °C, 输出轴抖动 {output_jitter:.5f} rad",
            {"samples": len(samples), "motorTempC": round(motor, 2), "inverterTempC": round(inverter, 2),
             "outputPosJitterRad": round(output_jitter, 6), "motorPosJitterRad": round(jitter("motor_position_rad"), 6)},
        )

    def refresh(self):
        state = self.scoped("sdo.read")
        mutation_context(state, self.session)
        return state

    def write_save(self, state, key, target, allowed):
        current = flash_entry(state, key, allowed)
        value = as_f32(current["value"])
        if value != target:
            state = self.call("sdo.write", {
                **mutation_context(state, self.session), "key": key,
                "expectedValue": value, "value": target,
            })
            mutation_context(state, self.session)
            current = flash_entry(state, key, allowed)
            if as_f32(current["value"]) != target:
                raise RuntimeError(f"{key} 写入回读不符, 未写入 Flash")
        if as_f32(current["savedValue"]) != target:
            self.call("sdo.save", mutation_context(state, self.session))
        after = flash_entry(self.refresh(), key)
        if as_f32(after["value"]) != target:
            raise RuntimeError(f"{key} 当前值或 Flash 保存值回读不符, 期望 {target}")

    def persistence(self):
        self.read(False)
        key = self.args.sdo_key or self.board.sdo_test_key
        state = self.refresh()
        entry = flash_entry(state, key)
        original = as_f32(entry["value"])
        target = choose_target(entry)
        boot = state["sdoVersion"][0]
        allowed = (original, target)
        try:
            self.write_save(state, key, target, allowed)
            if self.args.manual_power_cycle:
                self.disconnect()
                input("请对目标板断电再上电, 完成后按 Enter 继续回读...")
                self.connect()
                after = self.refresh()
            else:
                self.scoped("device.reboot")
                time.sleep(0.2 if self.args.transport == "virtual" else 0.8)
                poll_deadline = time.monotonic() + (3.0 if self.args.transport == "virtual" else 8.0)
                while True:
                    try:
                        candidate = self.refresh()
                        if candidate["sdoVersion"][0] != boot or time.monotonic() >= poll_deadline:
                            after = candidate
                            break
                    except Exception:
                        if time.monotonic() >= poll_deadline:
                            raise
                    time.sleep(0.15)
            if after["sdoVersion"][0] == boot:
                raise RuntimeError("启动编号未变化, 无法确认设备已重启")
            value = as_f32(flash_entry(after, key)["value"])
            if value != target:
                raise RuntimeError(f"{key} 重启回读不符: 写入 {target}, 回读 {value}")
        finally:
            try:
                self.write_save(self.refresh(), key, original, allowed)
            except Exception as err:
                raise RuntimeError(f"{key} 未能确认恢复原值 {original}, 请核查设备: {err}") from err
        return (
            f"{key}: {original} -> {target} -> 重启回读 {value} -> 已恢复并核验",
            {"key": key, "original": original, "written": target, "readback": value},
        )


def run_checks(bench, checks):
    for stage, name, action in (
        ("connect", "通信连接与遥测自检", bench.connect),
        ("closed_loop", "零速与低速正反转闭环", bench.closed_loop),
        ("stability", "静止时温度与编码器稳定性", bench.stability),
        ("sdo_persistence", "SDO 保存与重启回读", bench.persistence),
    ):
        started = time.monotonic()
        try:
            detail, metrics = action()
        except Exception as err:
            checks.append(CheckItem(stage, name, "FAIL", round(time.monotonic() - started, 2), str(err)))
            break
        checks.append(CheckItem(stage, name, "PASS", round(time.monotonic() - started, 2), detail, metrics))


def run_hil_smoke(args: argparse.Namespace) -> Tuple[bool, Dict[str, Any]]:
    board = BOARD_PROFILES[args.board]
    validate_options(args, board)
    project_path = (args.project or ROOT / board.project_rel).resolve()
    bin_dir = args.bin_dir.resolve()
    rtcode = bin_dir / f"rtcode{EXE_SUFFIX}"
    rtlink = bin_dir / f"rtlink{EXE_SUFFIX}"
    rtstudio = bin_dir / f"rtstudio{EXE_SUFFIX}"
    for path in (rtcode, rtlink, rtstudio, project_path):
        if not path.is_file():
            raise FileNotFoundError(f"缺少文件: {path}")

    checks: list[CheckItem] = []
    started_all = time.monotonic()
    with tempfile.TemporaryDirectory(prefix=f"abd-hil-{board.id}-") as tmp:
        work = Path(tmp)
        env = dict(os.environ, TEMP=tmp, TMP=tmp, TMPDIR=tmp, PYTHONUTF8="1")
        subprocess.run(
            [str(rtcode), "profile", "--project", str(project_path), "--output", tmp, "--quiet"],
            cwd=ROOT, env=env, check=True, timeout=60,
        )
        link_profile = next(work.glob("*.rtlink.json"))
        flash_check = run_stage_flash(rtlink, board, args, env)
        checks.append(flash_check)
        if flash_check.status == "FAIL":
            return False, build_report(board, project_path, args, checks, started_all)
        link_shm = work / "rtlink-hil.shm"
        proc, link = spawn_shm_daemon(
            [rtstudio, "daemon", "--shm", str(link_shm), "--profile", link_profile],
            link_shm,
            env,
            work,
            "rtstudio",
        )
        bench = Bench(link, board, args)
        try:
            bench.configure()
            run_checks(bench, checks)
        except Exception as err:
            checks.append(CheckItem("setup", "通信配置", "FAIL", 0, str(err)))
        finally:
            for name, action in (("确认失能", bench.disable), ("断开连接", bench.disconnect)):
                try:
                    action()
                except Exception as err:
                    checks.append(CheckItem("cleanup", name, "FAIL", 0, str(err)))
            try:
                link.result("server.shutdown")
            finally:
                stop_daemon(proc, link)
    report = build_report(board, project_path, args, checks, started_all)
    return bool(report["ok"]), report


def build_report(
    board: BoardProfile,
    project_path: Path,
    args: argparse.Namespace,
    checks: Sequence[CheckItem],
    started_all: float,
) -> Dict[str, Any]:
    passed = sum(1 for c in checks if c.status == "PASS")
    failed = sum(1 for c in checks if c.status == "FAIL")
    skipped = sum(1 for c in checks if c.status == "SKIP")
    return {
        "timestampUtc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "testGroup": "T3" if args.transport == "virtual" else "T4",
        "board": board.id,
        "boardLabel": board.label,
        "project": project_path.parent.name,
        "transport": args.transport,
        "ok": failed == 0,
        "passed": passed,
        "failed": failed,
        "skipped": skipped,
        "totalSeconds": round(time.monotonic() - started_all, 2),
        "checks": [asdict(c) for c in checks],
    }


def render_markdown(report: Dict[str, Any]) -> str:
    verdict = "PASS" if report["ok"] else "FAIL"
    lines = [
        f"# 实机测试台架冒烟报告 — {report['boardLabel']} ({verdict})",
        "",
        f"- 时间 (UTC): `{report['timestampUtc']}`",
        f"- 工程: `{report['project']}` | 传输方式: `{report['transport']}`",
        f"- 汇总: **{verdict}** ({report['passed']} 通过 / {report['failed']} 失败 / {report['skipped']} 跳过, 总耗时 {report['totalSeconds']}s)",
        "",
        "| 阶段 | 检查项 | 状态 | 耗时 | 说明 |",
        "| --- | --- | --- | ---: | --- |",
    ]
    for c in report["checks"]:
        lines.append(f"| `{c['stage']}` | {c['name']} | **{c['status']}** | {c['seconds']:.2f}s | {c['detail']} |")
    lines.append("")
    return "\n".join(lines)


def main(argv: Optional[Sequence[str]] = None) -> int:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except Exception:
                pass

    parser = argparse.ArgumentParser(description="第 4 层: 实机测试命令行台架冒烟工具 (支持实板与 virtual 干跑自检; 交互式验收请使用 RTStudio 左侧栏\"测试\"工作区)")
    parser.add_argument("--board", choices=sorted(BOARD_PROFILES), default="fftai", help="代表板预设 (fftai / yita)")
    parser.add_argument("--project", type=Path, help="覆盖默认工程 *.rtcode.json 路径")
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target" / "debug")
    parser.add_argument("--transport", choices=("debugger", "can", "ethernet", "virtual"), help="默认 virtual, 使用实机必须明确指定通信方式")
    parser.add_argument("--protocol", choices=("ethercat", "fsa_v3", "fsa_v2", "canfd", "canopen"), help="以太网或 CAN 子协议")
    parser.add_argument("--probe", help="调试器序列号")
    parser.add_argument("--device", help="调试器目标芯片名 (覆盖代表板默认值)")
    parser.add_argument("--adapter", help="CAN 适配器标识")
    parser.add_argument("--node-id", type=int, default=1, help="CAN 从站节点号")
    parser.add_argument("--nic", help="以太网 EtherCAT 网卡标识")
    parser.add_argument("--host", help="以太网 FSA 执行器 IP 地址")
    parser.add_argument("--slave", type=int, default=1, help="EtherCAT 从站序号")
    parser.add_argument("--device-sn", help="测试台架设备 SN 标识")
    parser.add_argument("--firmware", type=Path, help="待烧录固件文件 (.bin/.hex)")
    parser.add_argument("--flash-address", help="烧录起始地址 (.bin 时可选)")
    parser.add_argument("--skip-flash", action="store_true", help="跳过烧录阶段 (验证已烧录板卡)")
    parser.add_argument("--manual-power-cycle", action="store_true", help="SDO 持久化验证采用人工断电重启替代软件复位")
    parser.add_argument("--sdo-key", help="SDO 持久化测试参数键 (默认 sdo.3102)")
    parser.add_argument("--sample-hz", type=float, default=200.0)
    parser.add_argument("--low-velocity-rad-s", type=float, default=0.5, help="低速闭环指令速度 (rad/s, 默认 0.5)")
    parser.add_argument("--zero-hold-s", type=float, default=0.6, help="零速稳态观测时长 (秒)")
    parser.add_argument("--motion-s", type=float, default=0.6, help="低速单向运行观测时长 (秒)")
    parser.add_argument("--stability-s", type=float, default=0.6, help="温度与编码器静止稳定度采样时长 (秒)")
    parser.add_argument("--report-dir", type=Path, help="自动输出 JSON 与 Markdown 报告的目录")
    args = parser.parse_args(argv)

    if args.transport is None:
        if any((args.probe, args.device, args.adapter, args.nic, args.firmware, args.manual_power_cycle)):
            parser.error("使用设备或固件选项时请明确指定 --transport")
        args.transport = "virtual"
    try:
        ok, report = run_hil_smoke(args)
    except (ValueError, FileNotFoundError) as error:
        parser.error(str(error))
    md = render_markdown(report)
    print(md, flush=True)

    if args.report_dir:
        args.report_dir.mkdir(parents=True, exist_ok=True)
        stamp = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%d-%H%M%S")
        stem = f"hil-smoke-{args.board}-{stamp}"
        json_path = args.report_dir / f"{stem}.json"
        md_path = args.report_dir / f"{stem}.md"
        json_path.write_text(json.dumps(report, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")
        md_path.write_text(md, encoding="utf-8")
        print(f"Report written: {json_path} & {md_path}", flush=True)

    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
