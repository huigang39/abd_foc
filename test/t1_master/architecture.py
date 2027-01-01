import json
import re
import subprocess
from pathlib import Path
from unittest import TestCase, main

ROOT = Path(__file__).resolve().parents[2]
INCLUDE_RE = re.compile(r'^\s*#\s*include\s*[<"]([^">]+)[">]', re.M)


class ModuleBoundaries(TestCase):
    @classmethod
    def setUpClass(cls):
        output = subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--offline", "--no-deps", "--locked"],
            cwd=ROOT,
        )
        cls.packages = {p["name"]: p for p in json.loads(output)["packages"]}
        cls.by_group = {
            "shared": set(),
            "m1": set(),
            "m2": set(),
            "m3": set(),
            "m4": set(),
            "m5": set(),
        }
        cls.unclassified = set()
        for name, package in cls.packages.items():
            manifest = Path(package["manifest_path"])
            if manifest.is_relative_to(ROOT / "master" / "shared"):
                cls.by_group["shared"].add(name)
            elif manifest.is_relative_to(ROOT / "master" / "m1_rtstudio"):
                cls.by_group["m1"].add(name)
            elif manifest.is_relative_to(ROOT / "master" / "m2_rtcode"):
                cls.by_group["m2"].add(name)
            elif manifest.is_relative_to(ROOT / "master" / "m3_rtlink"):
                cls.by_group["m3"].add(name)
            elif manifest.is_relative_to(ROOT / "master" / "m4_rtscope"):
                cls.by_group["m4"].add(name)
            elif manifest.is_relative_to(ROOT / "master" / "m5_rtcloud"):
                cls.by_group["m5"].add(name)
            else:
                cls.unclassified.add(name)

    def reachable(self, root, disable_optional=False):
        reached = set()
        stack = [root]
        while stack:
            package = self.packages[stack.pop()]
            for dep in package["dependencies"]:
                name = dep["name"]
                if dep["kind"] == "dev" or name not in self.packages:
                    continue
                if disable_optional and dep["optional"]:
                    continue
                if name not in reached:
                    stack.append(name)
                    reached.add(name)
        return reached

    def test_workspace_matches_master_module_layout(self):
        self.assertEqual(self.by_group["shared"], {"rt-shared"})
        self.assertEqual(
            self.by_group["m1"],
            {
                "rtstudio",
                "rtstudio-ui",
                "rtstudio-panel-test",
                "rtstudio-panel-sound",
                "rtdevice",
                "rtdevice-protocols",
                "rtdevice-remote",
            },
        )
        self.assertEqual(self.by_group["m2"], {"rtcode"})
        self.assertEqual(self.by_group["m3"], {"rtlink"})
        self.assertEqual(self.by_group["m4"], {"rtscope"})
        self.assertEqual(self.by_group["m5"], {"rtcloud"})
        self.assertEqual(self.unclassified, set(), f"Unclassified workspace packages: {self.unclassified}")
        for legacy in ("applications", "tools", "codebase", "catalog", "tests", "scripts", "assets"):
            self.assertFalse((ROOT / legacy).exists(), f"Legacy top-level directory still exists: {legacy}")

    def test_shared_does_not_depend_on_product_modules(self):
        shared = self.by_group["shared"]
        for name in shared:
            with self.subTest(package=name):
                self.assertLessEqual(self.reachable(name), shared)

    def test_master_modules_have_no_runtime_cross_dependencies(self):
        shared = self.by_group["shared"]
        studio_allowed = shared | self.by_group["m1"] | self.by_group["m2"] | self.by_group["m3"] | self.by_group["m4"]
        for name in self.by_group["m1"]:
            with self.subTest(group="m1", package=name):
                self.assertLessEqual(self.reachable(name), studio_allowed)
        for group in ("m2", "m3", "m4", "m5"):
            allowed = shared | self.by_group[group]
            for name in self.by_group[group]:
                with self.subTest(group=group, package=name):
                    self.assertLessEqual(self.reachable(name), allowed)

    def test_entrypoints_assemble_expected_internal_crates(self):
        self.assertEqual(
            self.reachable("rtstudio"),
            {
                "rt-shared",
                "rtcode",
                "rtdevice",
                "rtdevice-protocols",
                "rtdevice-remote",
                "rtlink",
                "rtscope",
                "rtstudio-ui",
                "rtstudio-panel-test",
                "rtstudio-panel-sound",
            },
        )
        self.assertEqual(self.reachable("rtdevice"), {"rt-shared", "rtlink", "rtdevice-protocols", "rtdevice-remote"})
        self.assertEqual(self.reachable("rtdevice-protocols"), set())
        self.assertEqual(self.reachable("rtdevice-remote"), {"rt-shared"})
        self.assertEqual(self.reachable("rtcode"), {"rt-shared"})
        self.assertEqual(self.reachable("rtlink"), {"rt-shared"})
        self.assertEqual(self.reachable("rtscope"), {"rt-shared"})
        self.assertEqual(self.reachable("rtcloud"), {"rt-shared"})
        rtlink_deps = {dep["name"] for dep in self.packages["rtlink"]["dependencies"] if dep["kind"] != "dev"}
        for forbidden in ("iroh", "iroh-base", "tokio", "ring", "rusqlite", "flate2"):
            self.assertNotIn(forbidden, rtlink_deps, f"rtlink must remain a pure universal link layer without {forbidden}")

    def test_slave_inventory_is_complete_and_four_layered(self):
        root = ROOT / "slave"
        inventory = json.loads((root / "library.json").read_bytes())
        paths = [record["path"] for record in inventory["files"]]
        self.assertEqual(len(paths), len(set(paths)))
        layer_prefixes = {
            "boot": "s1_boot/",
            "hardware": "s2_hardware/",
            "hw": "s2_hardware/",
            "algorithm": "s3_algorithms/",
            "algo": "s3_algorithms/",
            "application": "s4_application/",
            "app": "s4_application/",
        }
        common_roots = {
            "algorithm": "s3_algorithms/common/",
            "hardware": "s2_hardware/board/protocol/",
        }
        for record in inventory["files"]:
            path = record["path"]
            layer = record["layer"]
            module_id = record["moduleId"]
            norm = {"algo": "algorithm", "hw": "hardware", "app": "application"}.get(layer, layer)
            with self.subTest(path=path):
                self.assertIn(layer, layer_prefixes)
                self.assertTrue(path.startswith(layer_prefixes[layer]))
                if norm == "boot":
                    self.assertEqual(module_id, "bootloader", f"{path}: S1 boot source must use moduleId 'bootloader', got '{module_id}'")
                elif norm == "hardware":
                    self.assertTrue(
                        module_id.startswith("hw-") or module_id in {"actuator", "common"},
                        f"{path}: S2 hardware source must use hw-* / actuator / common moduleId, got '{module_id}'",
                    )
                elif norm == "algorithm":
                    self.assertTrue(
                        module_id.startswith("algo-") or module_id == "common",
                        f"{path}: S3 algorithm source must use algo-* / common moduleId, got '{module_id}'",
                    )
                elif norm == "application":
                    self.assertTrue(
                        module_id.startswith("app-"),
                        f"{path}: S4 application source must use app-* moduleId, got '{module_id}'",
                    )
                if module_id == "common":
                    self.assertIn(norm, common_roots)
                    self.assertTrue(path.startswith(common_roots[norm]))
        self.assertEqual(
            set(paths),
            {
                p.relative_to(root).as_posix()
                for name in ("s1_boot", "s2_hardware", "s3_algorithms", "s4_application")
                for p in (root / name).rglob("*")
                if p.is_file()
            },
        )

    def test_module_id_prefixes_match_catalog_and_workbench_layers(self):
        project_options = json.loads(
            (ROOT / "master" / "m2_rtcode" / "catalog" / "project_options.json").read_bytes()
        )
        for module in project_options.get("modules", []):
            mod_id = module["id"]
            layer = module["layer"]
            with self.subTest(catalog_module=mod_id):
                self.assertIn(layer, {"hw", "algo", "app"})
                self.assertTrue(
                    mod_id.startswith(f"{layer}-"),
                    f"project_options.json module '{mod_id}' is in layer '{layer}' and must start with '{layer}-'",
                )
        workbench = json.loads(
            (ROOT / "master" / "workbench" / "workbench.rtstudio.json").read_bytes()
        )
        expected_sdo_pages = [
            "actuator",
            "board",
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
        ]
        section_prefixes = {"算法": "algo-", "应用": "app-"}
        for ws in workbench.get("workspaces", []):
            if ws.get("id") != "configure":
                continue
            groups = ws.get("groups", ws.get("sections", []))
            nav_pages = [
                item["id"]
                for group in groups[1:]
                for item in group.get("items", [])
            ]
            self.assertEqual(
                nav_pages,
                expected_sdo_pages,
                "workbench.rtstudio.json configure navigation must strictly match SDO 0x1xxx..0xDxxx page order",
            )
            for section in groups:
                prefix = section_prefixes.get(section.get("title", ""))
                if not prefix:
                    continue
                for item in section.get("items", []):
                    page_id = item["id"]
                    with self.subTest(workbench_page=page_id):
                        self.assertTrue(
                            page_id.startswith(prefix),
                            f"workbench.rtstudio.json configure section '{section['title']}' item '{page_id}' must start with '{prefix}'",
                        )
        sdo_sections = json.loads(
            (ROOT / "master" / "shared" / "catalog" / "sdo.json").read_bytes()
        )
        prev_index = 0
        for sec in sdo_sections:
            page = sec["page"]
            for item in sec.get("items", []):
                code = int(item["index"], 16)
                self.assertGreater(code, prev_index, f"sdo.json index {code:04X} must be monotonic")
                prev_index = code
                if page in expected_sdo_pages:
                    expected_prefix = (expected_sdo_pages.index(page) + 1) << 12
                    self.assertEqual(
                        code & 0xF000,
                        expected_prefix,
                        f"sdo.json index {code:04X} in page '{page}' must use prefix 0x{expected_prefix:04X}",
                    )

    def test_slave_layer_include_boundaries(self):
        root = ROOT / "slave"
        s2_forbidden = ("s1_boot/", "s4_application/", "fault_flags.h", "detection_limits.h")
        s3_forbidden = ("s1_boot/", "stm32h7xx", "hpm_soc.h")
        s1_forbidden_tokens = ("FLASH->CR", "FLASH->KEYR", "rom_xpi_nor_")

        for path in sorted((root / "s2_hardware").rglob("*")):
            if path.suffix not in {".c", ".h", ".inc"}:
                continue
            text = path.read_text(encoding="utf-8", errors="ignore")
            for inc in INCLUDE_RE.findall(text):
                for bad in s2_forbidden:
                    self.assertNotIn(bad, inc, f"S2 {path.relative_to(root)} must not include {inc}")

        for path in sorted((root / "s3_algorithms").rglob("*")):
            if path.suffix not in {".c", ".h", ".inc"}:
                continue
            text = path.read_text(encoding="utf-8", errors="ignore")
            for inc in INCLUDE_RE.findall(text):
                for bad in s3_forbidden:
                    self.assertNotIn(bad, inc, f"S3 {path.relative_to(root)} must not include {inc}")

        for path in sorted((root / "s1_boot").rglob("*")):
            if path.suffix not in {".c", ".h", ".inc"}:
                continue
            text = path.read_text(encoding="utf-8", errors="ignore")
            for token in s1_forbidden_tokens:
                self.assertNotIn(token, text, f"S1 {path.relative_to(root)} must use S2 flash_io instead of {token}")

    def test_platform_catalog_sources_exist_in_slave_inventory(self):
        slave_root = ROOT / "slave"
        inventory = json.loads((slave_root / "library.json").read_bytes())
        known = {record["path"] for record in inventory["files"]}
        platforms_dir = ROOT / "master" / "shared" / "catalog" / "platforms"
        for platform_file in sorted(platforms_dir.glob("*.json")):
            data = json.loads(platform_file.read_bytes())
            build = data.get("build") or {}
            for src in build.get("sources", []):
                rel = src["path"] if isinstance(src, dict) else src
                with self.subTest(platform=platform_file.name, source=rel):
                    self.assertIn(rel, known, f"{platform_file.name} references unknown slave source {rel}")
                    self.assertTrue((slave_root / rel).is_file(), f"Missing slave source {rel}")
            for inc in build.get("includeDirs", []):
                with self.subTest(platform=platform_file.name, include_dir=inc):
                    self.assertTrue((slave_root / inc).is_dir(), f"Missing slave includeDir {inc}")


if __name__ == "__main__":
    main()
