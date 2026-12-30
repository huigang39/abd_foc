from __future__ import annotations

import math
import struct
import time


def finite(value, label):
    if type(value) not in (float, int) or not math.isfinite(value):
        raise ValueError(f"缺少有效数值: {label}")
    return float(value)


def unsigned(value, label, maximum=0xffffffff):
    if type(value) not in (float, int) or not 0 <= value <= maximum or int(value) != value:
        raise ValueError(f"{label} 无效")
    return int(value)


def validate_options(args, board):
    for name in ("zero_hold_s", "motion_s", "stability_s", "low_velocity_rad_s", "sample_hz"):
        if finite(getattr(args, name), name) <= 0:
            raise ValueError(f"{name} 必须为正数")
    if not board.min_sample_hz <= args.sample_hz <= 50000:
        raise ValueError(f"采样率必须为 {board.min_sample_hz:g} 至 50000 Hz")
    if not 0.1 <= args.motion_s <= 60:
        raise ValueError("单次限时试转时长必须为 0.1 至 60 s")
    if args.transport == "can":
        max_node = 127 if getattr(args, "protocol", "canfd") == "canopen" else 31
        if not 1 <= args.node_id <= max_node:
            raise ValueError(f"CAN 节点号必须为 1 至 {max_node}")
    if args.transport == "ethernet" and getattr(args, "protocol", "ethercat") == "ethercat" and not 1 <= args.slave <= 255:
        raise ValueError("EtherCAT 从站序号必须为 1 至 255")
    if args.manual_power_cycle and (args.transport == "virtual" or not args.device_sn):
        raise ValueError("人工掉电验证需要指定实机通信方式和 --device-sn")


def check_connection(state, session):
    if type(session) is not int or session <= 0 or state.get("connected") is not True \
            or state.get("deviceSessionId") != session:
        raise RuntimeError("设备未连接或会话已切换")


def check_feedback(state, board, session, enabled=None, mode=None):
    check_connection(state, session)
    if state.get("feedbackFresh") is not True:
        raise RuntimeError("遥测反馈已过期")
    tx = state.get("txpdoValues") or {}
    status = unsigned(tx.get("statusword"), "CiA 402 状态字", 0xffff)
    summary = state.get("statusSummary") or {}
    words = summary.get("faultWords")
    if not isinstance(words, list) or len(words) != 6:
        raise RuntimeError("设备故障字不完整")
    for i, word in enumerate(words):
        key = f"fault_bits_{i}" if i else "fault_bits"
        bits = unsigned(word, key)
        if key in tx:
            bits |= unsigned(tx[key], key)
        if bits:
            raise RuntimeError(f"存在活动故障: {key}=0x{bits:08X}")
    if not status or status & 8 or summary.get("state") == "fault":
        raise RuntimeError(f"CiA 402 状态字异常: 0x{status:04X}")
    if state.get("enabled") is not bool(status & 4):
        raise RuntimeError("驱动器使能反馈与状态字不一致")
    if enabled is not None and state["enabled"] is not enabled:
        raise RuntimeError("驱动器使能状态发生变化")
    if mode is not None and finite(tx.get("feedback_mode"), "feedback_mode") != mode:
        raise RuntimeError(f"控制模式已切换, 期望模式 {mode}")
    if "valid_flags" in tx and unsigned(tx["valid_flags"], "valid_flags", 255) & 18 != 2:
        raise RuntimeError("输出轴位置无效或设备正在校准")
    vbus = finite(tx.get("bus_voltage_v"), "bus_voltage_v")
    if not board.min_bus_v <= vbus <= board.max_bus_v:
        raise RuntimeError(f"母线电压超限: {vbus:.2f} V")
    iq = abs(finite(tx.get("iq_a"), "iq_a"))
    if iq > board.max_low_velocity_current_a:
        raise RuntimeError(f"q 轴过流: {iq:.3f} A")
    if "id_a" in tx:
        id_val = abs(finite(tx.get("id_a"), "id_a"))
        if id_val > board.max_low_velocity_current_a * 1.25:
            raise RuntimeError(f"d 轴过流: {id_val:.3f} A")
    for key in ("motor_temp_c", "inverter_temp_c"):
        temperature = finite(tx.get(key), key)
        if not board.min_temp_c <= temperature <= board.max_temp_c:
            raise RuntimeError(f"{key} 温度超限: {temperature:.2f} °C")
    return tx


def sample_telemetry(read, duration, names, *, min_samples=5, deadline=None, grace_s=0.0):
    end = time.monotonic() + duration if deadline is None else deadline
    limit = end + grace_s if deadline is None else end
    interval = min(0.025, duration / (min_samples + 3))
    previous = None
    samples = []
    read_budget = 0.0
    while (started := time.monotonic()) + read_budget < limit:
        state, tx = read()
        received = time.monotonic()
        if (deadline is not None or grace_s > 0) and received >= limit:
            break
        if deadline is not None:
            read_budget = max(read_budget, received - started)
        seq = state.get("feedbackSequence")
        if type(seq) is not int or seq <= 0:
            raise RuntimeError("缺少有效的遥测帧序号")
        if seq != previous:
            samples.append({name: finite(tx.get(name), name) for name in names})
            previous = seq
            if len(samples) == min_samples:
                limit = end
        delay = min(started + interval, limit) - time.monotonic()
        if delay > 0:
            time.sleep(delay)
    if len(samples) < min_samples:
        raise RuntimeError(f"独立遥测帧不足: {len(samples)}/{min_samples}")
    return samples


def rms(values):
    if not values:
        raise ValueError("无法计算空样本的有效值")
    return math.hypot(*values) / math.sqrt(len(values))


def as_f32(value):
    value = finite(value, "SDO")
    return struct.unpack("<f", struct.pack("<f", value))[0]


def mutation_context(state, session):
    check_connection(state, session)
    version = state.get("sdoVersion")
    if (state.get("enabled") is not False or not isinstance(version, list) or len(version) != 2
            or any(type(number) is not int or number < 0 for number in version)):
        raise RuntimeError("设备未失能或 SDO 版本无效")
    return {"expectedSessionId": session, "expectedSdoVersion": version,
            "expectedEnabled": False, "requireDisabled": True}


def flash_entry(state, key, allowed=()):
    entry = None
    seen = set()
    for item in state.get("sdoEntries") or []:
        name = item.get("id")
        if not isinstance(name, str) or not name or name in seen:
            raise RuntimeError("SDO 参数表缺少标识或存在重复标识")
        seen.add(name)
        if name == key:
            entry = item
        if item.get("writable") is not True:
            continue
        current, saved = as_f32(item.get("value")), as_f32(item.get("savedValue"))
        if name == key and allowed:
            if current not in allowed or saved not in allowed:
                raise RuntimeError(f"{name} 已被其他操作修改, 已停止恢复")
        elif item.get("modified") or current != saved:
            raise RuntimeError(f"{name} 存在未保存的参数, 已阻止覆盖 Flash")
    if (not entry or entry.get("writable") is not True or entry.get("requiresReboot")
            or entry.get("type") != "f32"):
        raise RuntimeError(f"未找到可用于持久化测试的参数 {key}")
    return entry


def choose_target(entry):
    current = as_f32(entry["value"])
    lower = finite(entry.get("min"), "SDO min")
    upper = finite(entry.get("max"), "SDO max")
    if not lower <= current <= upper or lower >= upper:
        raise ValueError("SDO 参数范围无效")
    step = 1.0 if entry.get("integer") else min(0.5 if upper - lower >= 20 else 0.05, (upper - lower) * 0.5)
    for candidate in (current + step, current - step, upper, lower):
        value = as_f32(candidate)
        if (lower <= value <= upper and value != current and abs(value - current) <= step * 1.01
                and (not entry.get("integer") or value.is_integer())):
            return value
    raise ValueError("没有可区分且在范围内的 SDO 测试值")
