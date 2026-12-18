import json
import subprocess
from pathlib import Path
from unittest import TestCase, main

ROOT = Path(__file__).resolve().parents[1]


class ModuleBoundaries(TestCase):
    @classmethod
    def setUpClass(cls):
        output = subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--offline", "--no-deps", "--locked"],
            cwd=ROOT,
        )
        cls.packages = {p["name"]: p for p in json.loads(output)["packages"]}
        cls.tools = {
            name for name, package in cls.packages.items()
            if Path(package["manifest_path"]).is_relative_to(ROOT / "tools")
        }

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

    def test_tools_do_not_depend_on_applications(self):
        expected = {"rt-shared", "rtlink-transport", "rtcode-engine", "rtlink-cli", "rtstudio-ui", "rtscope-cli"}
        self.assertEqual(self.tools, expected)
        for name in self.tools:
            with self.subTest(package=name):
                for dep in self.packages[name]["dependencies"]:
                    if dep["name"] in self.packages:
                        self.assertIn(dep["name"], self.tools)
                self.assertLessEqual(self.reachable(name), self.tools)

    def test_backends_do_not_call_tool_frontends(self):
        frontends = {"rtstudio", "rtstudio-ui", "rtlink", "rtlink-cli", "rtcode", "rtscope", "rtscope-cli"}
        for name in ("actuator-firmware", "actuator-model", "actuator-motion", "actuator-runtime", "actuator-updates"):
            with self.subTest(package=name):
                self.assertFalse(self.reachable(name) & frontends)

    def test_entrypoints_assemble_the_right_backends(self):
        self.assertLessEqual({"rtcode-engine", "actuator-firmware", "actuator-updates"}, self.reachable("rtcode"))
        self.assertLessEqual({"rtlink-cli", "actuator-runtime", "actuator-updates"}, self.reachable("rtlink"))
        self.assertLessEqual(self.reachable("rtlink", disable_optional=True), self.tools)
        self.assertLessEqual({"rtscope-cli", "actuator-updates"}, self.reachable("rtscope"))
        self.assertLessEqual(self.reachable("rtscope", disable_optional=True), self.tools)
        self.assertLessEqual(
            {"rtstudio-ui", "actuator-motion", "actuator-model", "actuator-updates"}, self.reachable("rtstudio")
        )

    def test_firmware_inventory_is_complete(self):
        root = ROOT / "codebase"
        inventory = json.loads((root / "library.json").read_bytes())
        paths = [record["path"] for record in inventory["files"]]
        self.assertEqual(len(paths), len(set(paths)))
        self.assertEqual(set(paths), {
            p.relative_to(root).as_posix()
            for name in ("firmware", "bootloader")
            for p in (root / name).rglob("*")
            if p.is_file()
        })


if __name__ == "__main__":
    main()
