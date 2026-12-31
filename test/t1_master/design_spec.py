from __future__ import annotations

import json
from pathlib import Path
import re
from unittest import TestCase, main


ROOT = Path(__file__).resolve().parents[2]
EXPECTED_CONFIGURE_TEST_GROUPS = [
    "board",
    "actuator",
    "algo-current",
    "algo-control",
    "algo-modulation",
    "algo-observer",
    "algo-compensator",
    "algo-filter",
    "algo-calibration",
    "app-scheduler",
    "app-state",
    "app-communication",
    "app-fault",
    "build",
]
EXPECTED_CHARACTERISTIC_CASES = [
    "char_speed_ripple",
    "char_peak_speed",
    "char_no_load_startup_current",
    "char_startup_inrush_current",
    "char_no_load_torque_noise",
    "char_sensor_temp_drift",
    "char_no_load_breakaway_torque",
    "char_rated_thermal",
    "char_torque_ripple",
    "char_torque_response",
    "char_tn",
    "char_kt",
    "char_peak_torque",
    "char_overload",
    "char_min_detectable_torque",
    "char_rated_torque_noise",
    "char_eccentric_impact",
    "char_backdrive_start_torque",
    "char_reversal_peak_torque",
    "char_torque_loop_accuracy",
    "char_torque_loop_bandwidth",
    "char_collision_latency",
]
VALID_CHAR_STAGES = {"no_load", "bench", "pendulum"}
VALID_CHAR_CATEGORIES = {"performance", "force_control"}
VALID_CHAR_GROUPS = {
    "thermal",
    "speed",
    "torque",
    "startup_current",
    "collision",
    "zero_force_drag",
    "constant_force",
}
VALID_LOAD_MODES = {"none", "dual_motor", "locked_rotor", "modbus_dyno", "external_manual"}
RAW_REGISTER_RE = re.compile(r"\b(?:0x3800[0-9A-Fa-f]{4}|0x080[0-9A-Fa-f]{5}|FLASH->|HRTIM1->|TIM1->)\b")


class DesignSpecificationGate(TestCase):
    def test_project_options_has_no_hidden_fields(self) -> None:
        catalog_path = ROOT / "master" / "m2_rtcode" / "catalog" / "project_options.json"
        catalog = json.loads(catalog_path.read_text(encoding="utf-8"))
        violations = []

        def walk(node: object, path: str = "") -> None:
            if isinstance(node, dict):
                for key in ("hidden", "validateHidden"):
                    if key in node:
                        violations.append(
                            f"[设计规范违规] master/m2_rtcode/catalog/project_options.json: "
                            f"{path or '<root>'} 不得包含 '{key}' (必须满足所见即所得)."
                        )
                for k, v in node.items():
                    walk(v, f"{path}.{k}" if path else k)
            elif isinstance(node, list):
                for idx, item in enumerate(node):
                    tag = (
                        item.get("key") or item.get("id") or str(idx)
                        if isinstance(item, dict)
                        else str(idx)
                    )
                    walk(item, f"{path}[{tag}]")

        walk(catalog)
        self.assertEqual(violations, [], "\n".join(violations))

    def test_project_files_follow_design_contracts(self) -> None:
        catalog = json.loads(
            (ROOT / "master" / "m2_rtcode" / "catalog" / "project_options.json").read_text(encoding="utf-8")
        )
        known_modules = {m["id"] for m in catalog.get("modules", [])}
        violations = []
        for path in sorted((ROOT / "projects").glob("*/*.rtcode.json")):
            rel = path.relative_to(ROOT).as_posix()
            doc = json.loads(path.read_text(encoding="utf-8"))
            version = doc.get("schemaVersion")
            if version not in (1, 2):
                violations.append(
                    f"[设计规范违规] {rel}: schemaVersion={version!r} 无效, 必须为 1 或 2."
                )
            modules = (
                doc.get("firmware", {}).get("modules", {})
                if isinstance(doc.get("firmware"), dict)
                else doc.get("instances", {})
            )
            if isinstance(modules, dict):
                for mod_id in modules:
                    if mod_id not in known_modules:
                        violations.append(
                            f"[设计规范违规] {rel}: 包含未登记或已废弃的模块 '{mod_id}', "
                            f"请对照 master/m2_rtcode/catalog/project_options.json 修正."
                        )
        self.assertEqual(violations, [], "\n".join(violations))

    def test_workbench_pages_respect_protocol_isolation(self) -> None:
        wb_path = ROOT / "master" / "workbench" / "workbench.rtstudio.json"
        wb = json.loads(wb_path.read_text(encoding="utf-8"))
        violations = []
        configure_pages = set()
        algo_app_order = []
        for ws in wb.get("workspaces", []):
            if ws.get("id") == "configure":
                for section in ws.get("groups", ws.get("sections", [])):
                    sec_title = section.get("title", "")
                    for item in section.get("items", []):
                        configure_pages.add(item.get("id"))
                        if sec_title in ("算法", "应用"):
                            algo_app_order.append(item.get("id"))
        expected_configure = {"overview", *EXPECTED_CONFIGURE_TEST_GROUPS}
        if configure_pages and configure_pages != expected_configure:
            violations.append(
                f"[设计规范违规] master/workbench/workbench.rtstudio.json: "
                f"工程配置页集合不匹配, 期望 {sorted(expected_configure)}, 实际 {sorted(configure_pages)}."
            )
        expected_algo_app = EXPECTED_CONFIGURE_TEST_GROUPS[2:13]
        if algo_app_order and algo_app_order != expected_algo_app:
            violations.append(
                f"[设计规范违规] master/workbench/workbench.rtstudio.json: "
                f"算法与应用分组顺序必须严格为 {expected_algo_app}, 实际为 {algo_app_order}."
            )
        page_files = sorted((ROOT / "master" / "workbench" / "pages").glob("*.json"))
        if not page_files:
            violations.append(
                "[设计规范违规] master/workbench/pages: 页面目录为空."
            )
        for page_path in page_files:
            rel_file = f"pages/{page_path.name}"
            raw_text = page_path.read_text(encoding="utf-8")
            m = RAW_REGISTER_RE.search(raw_text)
            if m is not None:
                violations.append(
                    f"[设计规范违规] master/workbench/{rel_file}: 工作台页面不得直接耦合底层寄存器或物理地址 "
                    f"({m.group(0)}), 请通过 M2/M3 逻辑接口绑定."
                )
        self.assertEqual(violations, [], "\n".join(violations))

    def test_hardware_test_catalog_matches_configure_categories(self) -> None:
        cat_path = ROOT / "master" / "shared" / "catalog" / "hardware_tests.json"
        cat = json.loads(cat_path.read_text(encoding="utf-8"))
        violations = []
        if cat.get("schemaVersion") != 2:
            violations.append(
                f"[设计规范违规] master/shared/catalog/hardware_tests.json: "
                f"schemaVersion 必须为 2 (按工程配置 14 分类对齐), 当前为 {cat.get('schemaVersion')!r}."
            )
        group_ids = [g.get("id") for g in cat.get("groups", [])]
        if group_ids != EXPECTED_CONFIGURE_TEST_GROUPS:
            violations.append(
                f"[设计规范违规] master/shared/catalog/hardware_tests.json: "
                f"测试分组必须与工程配置 14 个模块分类严格一致 {EXPECTED_CONFIGURE_TEST_GROUPS}, 当前为 {group_ids}."
            )
        valid_groups = set(EXPECTED_CONFIGURE_TEST_GROUPS)
        seen_ids = set()
        cases = cat.get("cases", [])
        if not cases:
            violations.append("[设计规范违规] master/shared/catalog/hardware_tests.json: cases 列表不能为空.")
        for item in cases:
            item_id = item.get("id", "")
            if not item_id or item_id in seen_ids:
                violations.append(
                    f"[设计规范违规] master/shared/catalog/hardware_tests.json: 测试子项 id 缺失或重复 '{item_id}'."
                )
            seen_ids.add(item_id)
            grp = item.get("group")
            if grp not in valid_groups:
                violations.append(
                    f"[设计规范违规] hardware_tests.json 子项 '{item_id}': group='{grp}' 不属于工程配置 14 分类."
                )
            suites = item.get("suites")
            if not isinstance(suites, list) or not suites or not set(suites).issubset({"release", "factory"}):
                violations.append(
                    f"[设计规范违规] hardware_tests.json 子项 '{item_id}': suites={suites!r} 必须为 ['release'] / ['factory'] / ['release', 'factory']."
                )
            if item.get("mode") not in ("auto", "manual"):
                violations.append(
                    f"[设计规范违规] hardware_tests.json 子项 '{item_id}': mode 必须为 'auto' 或 'manual'."
                )
            req_cfg = item.get("requiresConfig") or []
            cfg_page = item.get("configPage")
            if req_cfg and cfg_page not in valid_groups:
                violations.append(
                    f"[设计规范违规] hardware_tests.json 子项 '{item_id}': 声明了 requiresConfig={req_cfg}, "
                    f"必须提供合法的 configPage (当前为 {cfg_page!r}) 以便未启用时一键跳转配置页."
                )
        char_cases = cat.get("characteristicCases", [])
        char_ids = [c.get("id") for c in char_cases]
        if char_ids != EXPECTED_CHARACTERISTIC_CASES:
            violations.append(
                f"[设计规范违规] hardware_tests.json: characteristicCases 必须严格包含 22 项特性测试子项 "
                f"{EXPECTED_CHARACTERISTIC_CASES}, 当前为 {char_ids}."
            )
        for c_item in char_cases:
            cid = c_item.get("id", "")
            st = c_item.get("stage")
            if st not in VALID_CHAR_STAGES:
                violations.append(
                    f"[设计规范违规] hardware_tests.json 特性子项 '{cid}': stage={st!r} 必须为 'no_load', 'bench' 或 'pendulum'."
                )
            if c_item.get("category") not in VALID_CHAR_CATEGORIES or c_item.get("group") not in VALID_CHAR_GROUPS:
                violations.append(
                    f"[设计规范违规] hardware_tests.json 特性子项 '{cid}': category/group 分类无效."
                )
            modes = c_item.get("loadModes")
            if not isinstance(modes, list) or not modes or not set(modes).issubset(VALID_LOAD_MODES):
                violations.append(
                    f"[设计规范违规] hardware_tests.json 特性子项 '{cid}': loadModes={modes!r} 无效."
                )
            if st == "no_load" and modes != ["none"]:
                violations.append(
                    f"[设计规范违规] hardware_tests.json 空载特性子项 '{cid}': loadModes 必须为 ['none']."
                )
            if st in ("bench", "pendulum") and "none" in (modes or []):
                violations.append(
                    f"[设计规范违规] hardware_tests.json 台架/单摆特性子项 '{cid}': loadModes 不得包含 'none'."
                )
            if not c_item.get("xUnit") or not c_item.get("yUnit") or not c_item.get("summary"):
                violations.append(
                    f"[设计规范违规] hardware_tests.json 特性子项 '{cid}': 必须定义 xUnit, yUnit 与 summary."
                )
        self.assertEqual(violations, [], "\n".join(violations))


if __name__ == "__main__":
    main()
