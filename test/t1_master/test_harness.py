from __future__ import annotations

import json
import math
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]
if str(ROOT / "test") not in sys.path:
    sys.path.insert(0, str(ROOT / "test"))

from t4_hardware import acceptance, hil_smoke
from t2_slave import firmware_compile
from shm_support import ShmClient, ShmMockServer
import run as test_runner


class RunStepSelectionTests(unittest.TestCase):
    def test_quick_and_ci_selection(self) -> None:
        quick = test_runner.select_steps(test_runner.parse_args(["--quick"]))
        self.assertEqual(tuple(quick), test_runner.QUICK_STEPS)

        ci = test_runner.select_steps(test_runner.parse_args(["--ci"]))
        for gui_step in test_runner.GUI_STEPS:
            self.assertNotIn(gui_step, ci)
        self.assertIn("rtcloud-smoke", ci)
        self.assertIn("sim-headless", ci)
        self.assertIn("acceptance-rehearsal", ci)

        t1 = test_runner.select_steps(test_runner.parse_args(["--group", "t1"]))
        self.assertEqual(t1, ["architecture", "code-style", "design-spec"])

        t2 = test_runner.select_steps(test_runner.parse_args(["--group", "t2"]))
        self.assertIn("rtcloud-smoke", t2)
        self.assertIn("rust", t2)

        ci_gui = test_runner.select_steps(test_runner.parse_args(["--ci", "--with-gui"]))
        for gui_step in test_runner.GUI_STEPS:
            self.assertIn(gui_step, ci_gui)

    def test_layer_only_and_skip(self) -> None:
        sim = test_runner.select_steps(test_runner.parse_args(["--group", "t4"]))
        self.assertIn("build-bins", sim)
        self.assertIn("sim-headless", sim)
        self.assertIn("sim-gui", sim)
        self.assertIn("sim-ui-stress", sim)
        self.assertIn("acceptance-rehearsal", sim)

        only = test_runner.select_steps(test_runner.parse_args(["--only", "rust", "architecture"]))
        self.assertEqual(only, ["architecture", "rust"])

        skipped = test_runner.select_steps(test_runner.parse_args(["--quick", "--skip", "rust"]))
        self.assertNotIn("rust", skipped)
        self.assertIn("harness", skipped)

        with self.assertRaises(SystemExit):
            test_runner.select_steps(test_runner.parse_args(["--only", "does-not-exist"]))

    def test_firmware_compile_step_and_latest_toolchain_selection(self) -> None:
        t3 = test_runner.select_steps(test_runner.parse_args(["--group", "t3"]))
        self.assertIn("firmware-compile", t3)
        toolchains = [
            {
                "id": "tc-armcc5",
                "compiler": "armclang",
                "driver": "armcc",
                "version": "5.06.960",
                "matchesTarget": True,
                "firmwareReady": False,
                "supported": True,
                "optimizationLevels": ["O0", "O1", "O2", "O3", "Os"],
            },
            {
                "id": "tc-armclang622",
                "compiler": "armclang",
                "driver": "armclang",
                "version": "6.22",
                "matchesTarget": True,
                "firmwareReady": True,
                "supported": True,
                "optimizationLevels": ["O0", "Og", "O1", "O2", "O3", "Os", "Oz"],
            },
            {
                "id": "tc-gcc14",
                "compiler": "gcc",
                "driver": "gcc",
                "version": "14.3.1",
                "matchesTarget": True,
                "firmwareReady": True,
                "supported": True,
                "optimizationLevels": ["O0", "Og", "O1", "O2", "O3", "Os", "Oz"],
            },
            {
                "id": "tc-gcc15",
                "compiler": "gcc",
                "driver": "gcc",
                "version": "15.2.1",
                "matchesTarget": True,
                "firmwareReady": True,
                "supported": True,
                "optimizationLevels": ["O0", "Og", "O1", "O2", "O3", "Os", "Oz"],
            },
        ]
        selected = firmware_compile.select_latest_toolchains(toolchains)
        self.assertEqual([t["id"] for t in selected], ["tc-armclang622", "tc-gcc15"])
        for tc in selected:
            self.assertEqual(
                set(firmware_compile.ordered_optimizations(tc)),
                {"O0", "Og", "O1", "O2", "O3", "Os", "Oz"},
            )


class ShmClientTests(unittest.TestCase):
    def test_call_success_error_sdo_retry_and_shutdown(self) -> None:
        attempts = {"sdo": 0}

        def handler(action: str, params: dict):
            if action == "ok":
                return {"value": 42, "echo": params.get("x")}
            if action == "err":
                raise RuntimeError("boom")
            if action == "sdo.read":
                attempts["sdo"] += 1
                if attempts["sdo"] == 1:
                    raise RuntimeError("设备参数正在读写, 请稍后重试")
                return {"entries": 3}
            return {}

        with tempfile.TemporaryDirectory(prefix="abd-shm-harness-") as tmp:
            shm_file = Path(tmp) / "mock.shm"
            server = ShmMockServer(shm_file, handler)
            client = ShmClient(shm_file, timeout=2.0)
            try:
                self.assertTrue(client.is_alive())
                self.assertEqual(client.result("ok", {"x": 7}), {"value": 42, "echo": 7})
                with self.assertRaises(RuntimeError):
                    client.call("err")
                err_doc = client.call("err", allow_error=True)
                self.assertEqual(err_doc["error"]["message"], "boom")
                self.assertEqual(client.result("sdo.read"), {"entries": 3})
                self.assertEqual(attempts["sdo"], 2)
            finally:
                server.close()
                self.assertFalse(client.is_alive())
                with self.assertRaises(RuntimeError):
                    client.call("ok")
                client.close()


class FakeClock:
    def __init__(self):
        self.now = 0.0

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


class HilAcceptanceTests(unittest.TestCase):
    def test_slow_stability_collects_the_fifth_frame_only_in_simulation(self) -> None:
        clock = FakeClock()
        state = self.make_state()
        state["txpdoValues"]["motor_position_rad"] = 1.25

        def query(method, params):
            clock.sleep(0.18)
            state["feedbackSequence"] += 1
            return state

        def stability(transport):
            args = SimpleNamespace(transport=transport, device_sn=None, stability_s=0.6)
            bench = hil_smoke.Bench(SimpleNamespace(result=query), hil_smoke.BOARD_PROFILES["yita"], args)
            bench.session = state["deviceSessionId"]
            return bench.stability()

        with patch.object(acceptance, "time", clock), patch.object(hil_smoke, "time", clock):
            _, metrics = stability("virtual")
            self.assertEqual(metrics["samples"], 5)
            self.assertAlmostEqual(clock.now, 0.25 + 5 * 0.18)

            with self.assertRaisesRegex(RuntimeError, "独立遥测帧不足: 4/5"):
                stability("debugger")

    def test_sample_grace_preserves_the_window_and_bounds_repeated_frames(self) -> None:
        clock = FakeClock()
        with patch.object(acceptance, "time", clock):
            samples = acceptance.sample_telemetry(
                lambda: ({"feedbackSequence": 1 + int(clock.now * 1000)}, {}), 0.6, (), grace_s=1.0,
            )
            self.assertGreater(len(samples), 5)
            self.assertAlmostEqual(clock.now, 0.6)

            for deadline, stop in ((None, 1.6), (0.59, 0.59)):
                clock.now = 0.0
                with self.assertRaisesRegex(RuntimeError, "独立遥测帧不足: 1/5"):
                    acceptance.sample_telemetry(
                        lambda: ({"feedbackSequence": 1}, {}), 0.6, (), deadline=deadline, grace_s=1.0,
                    )
                self.assertAlmostEqual(clock.now, stop)

    def test_slow_feedback_respects_jog_deadline(self) -> None:
        clock = FakeClock()
        sequence = 0

        def read():
            nonlocal sequence
            clock.sleep(0.075)
            self.assertLess(clock.now, 0.59)
            sequence += 1
            return {"feedbackSequence": sequence}, {"iq_a": 0.2}

        with patch.object(acceptance, "time", clock):
            samples = acceptance.sample_telemetry(read, 0.6, ("iq_a",), deadline=0.59)
            self.assertEqual(len(samples), 7)

    def make_state(self) -> dict:
        return {
            "connected": True,
            "enabled": False,
            "deviceSessionId": 11,
            "feedbackFresh": True,
            "feedbackSequence": 1,
            "statusSummary": {"state": "ready", "faultWords": [0, 0, 0, 0, 0, 0]},
            "txpdoValues": {
                "statusword": 33,
                "valid_flags": 2,
                "bus_voltage_v": 48.0,
                "iq_a": 0.2,
                "id_a": 0.1,
                "motor_temp_c": 35.0,
                "inverter_temp_c": 34.0,
                "feedback_mode": 9,
                "output_position_rad": 1.25,
                "output_velocity_rad_s": 0.0,
            },
        }

    def test_feedback_rejects_faults_and_overlimits(self) -> None:
        board = hil_smoke.BOARD_PROFILES["fftai"]
        state = self.make_state()
        tx = acceptance.check_feedback(state, board, 11, enabled=False)
        self.assertEqual(tx["bus_voltage_v"], 48.0)

        for idx in range(6):
            bad = self.make_state()
            bad["statusSummary"]["faultWords"][idx] = 1
            with self.assertRaises(RuntimeError):
                acceptance.check_feedback(bad, board, 11)

        stale = self.make_state()
        stale["feedbackFresh"] = False
        with self.assertRaises(RuntimeError):
            acceptance.check_feedback(stale, board, 11)

        nan_vbus = self.make_state()
        nan_vbus["txpdoValues"]["bus_voltage_v"] = math.nan
        with self.assertRaises(ValueError):
            acceptance.check_feedback(nan_vbus, board, 11)

        over_iq = self.make_state()
        over_iq["txpdoValues"]["iq_a"] = board.max_low_velocity_current_a + 1.0
        with self.assertRaises(RuntimeError):
            acceptance.check_feedback(over_iq, board, 11)

        over_id = self.make_state()
        over_id["txpdoValues"]["id_a"] = board.max_low_velocity_current_a * 1.5
        with self.assertRaises(RuntimeError):
            acceptance.check_feedback(over_id, board, 11)

        hot = self.make_state()
        hot["txpdoValues"]["motor_temp_c"] = board.max_temp_c + 5.0
        with self.assertRaises(RuntimeError):
            acceptance.check_feedback(hot, board, 11)

        bad_flags = self.make_state()
        bad_flags["txpdoValues"]["valid_flags"] = 18
        with self.assertRaises(RuntimeError):
            acceptance.check_feedback(bad_flags, board, 11)

    def test_sdo_helpers_and_hil_cli_guard(self) -> None:
        board = hil_smoke.BOARD_PROFILES["yita"]
        args = SimpleNamespace(
            zero_hold_s=0.5,
            motion_s=0.5,
            stability_s=0.5,
            low_velocity_rad_s=0.5,
            sample_hz=200.0,
            transport="virtual",
            node_id=1,
            slave=1,
            manual_power_cycle=False,
            device_sn="SN-1",
        )
        acceptance.validate_options(args, board)
        args.motion_s = 120.0
        with self.assertRaises(ValueError):
            acceptance.validate_options(args, board)

        entry = {"id": "sdo.3102", "writable": True, "requiresReboot": False, "type": "f32",
                 "value": 1.0, "savedValue": 1.0, "modified": False, "min": 0.0, "max": 10.0}
        target = acceptance.choose_target(entry)
        self.assertNotEqual(target, 1.0)
        self.assertTrue(0.0 <= target <= 10.0)

        sdo_state = {
            "connected": True,
            "enabled": False,
            "deviceSessionId": 5,
            "sdoVersion": [3, 1],
            "sdoEntries": [entry],
        }
        ctx = acceptance.mutation_context(sdo_state, 5)
        self.assertEqual(ctx["expectedSessionId"], 5)
        self.assertEqual(acceptance.flash_entry(sdo_state, "sdo.3102")["id"], "sdo.3102")

        with self.assertRaises(SystemExit):
            hil_smoke.main(["--probe", "12345"])


if __name__ == "__main__":
    unittest.main()
