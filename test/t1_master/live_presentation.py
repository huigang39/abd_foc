import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[2]


def verify_detached_windows(pid):
    if os.name != "nt":
        return
    import ctypes as ct
    from ctypes import wintypes as win

    user = ct.WinDLL("user32", use_last_error=True)
    windows = {}

    @ct.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
    def collect(handle, _):
        owner = win.DWORD()
        hwnd = win.HWND(handle)
        user.GetWindowThreadProcessId(hwnd, ct.byref(owner))
        if owner.value == pid:
            title = ct.create_unicode_buffer(512)
            user.GetWindowTextW(hwnd, title, len(title))
            if title.value.endswith(" · ABD-FOC"):
                windows[title.value] = hwnd
        return True

    user.EnumWindows(collect, 0)
    assert any("示波器" in name for name in windows), windows
    assert any("PDO" in name for name in windows), windows
    assert len(windows) == 2, windows


def verify_manual_detach(pid, command, until, *, check_shortcuts=False):
    if os.name != "nt":
        return
    import ctypes as ct
    from ctypes import wintypes as win
    user = ct.WinDLL("user32", use_last_error=True)
    candidates = []

    @ct.WINFUNCTYPE(win.BOOL, win.HWND, win.LPARAM)
    def collect(handle, _):
        hwnd = win.HWND(handle)
        owner = win.DWORD()
        user.GetWindowThreadProcessId(hwnd, ct.byref(owner))
        if owner.value == pid and not user.GetWindowLongW(hwnd, -20) & 0x200000:
            rect = win.RECT()
            user.GetClientRect(hwnd, ct.byref(rect))
            candidates.append((rect.right * rect.bottom, hwnd, rect))
        return True

    command("workspace", "operate")
    command("action", json.dumps({"action": "guide", "step": "skip"}))
    initial = until(lambda s: s["activeWorkspace"] == "operate" and not s["floatingPanels"] and not s["guideStep"])
    user.EnumWindows(collect, 0)
    _, hwnd, rect = max(candidates, key=lambda x: x[0])
    scale = user.GetDpiForWindow(hwnd) / 96
    x, y = round(92 * scale), round(78 * scale)

    def mouse(msg, held, px, py):
        assert user.PostMessageW(hwnd, msg, held, (px & 65535) | ((py & 65535) << 16))
        time.sleep(0.06)
    mouse(0x200, 0, x, y)
    mouse(0x201, 1, x, y)
    mouse(0x200, 1, x + 30, y + 12)
    mouse(0x200, 1, rect.right + 60, y + 40)
    mouse(0x202, 0, rect.right + 60, y + 40)
    opened = until(lambda s: "op::control" in s["floatingPanels"], 4)
    assert opened["dockPanels"] == initial["dockPanels"]
    command("action", json.dumps({"action": "close_float", "panel": "op::control"}))
    restored = until(lambda s: not s["floatingPanels"])
    assert restored["dockPanels"] == initial["dockPanels"]
    command("scope", "points", "4096")
    command("scope", "fft", "on")
    command("scope", "window", "3.5")
    before = command("scope", "status")["scope"]
    sx = round(390 * scale)
    mouse(0x200, 0, sx, y)
    mouse(0x204, 2, sx, y)
    mouse(0x205, 0, sx, y)
    until(lambda s: "op::scope" in s["floatingPanels"], 4)
    detached = command("scope", "status")["scope"]
    assert all(detached[k] == before[k] for k in ("fft", "points", "window", "channels")), detached
    command("scope", "points", "1024")
    command("scope", "trigger", "normal", "iq_a", "0.25", "falling")
    command("scope", "scale", "single")
    command("action", json.dumps({"action": "close_float", "panel": "op::scope"}))
    until(lambda s: not s["floatingPanels"])
    restored_scope = command("scope", "status")["scope"]
    assert restored_scope["points"] == 1024 and restored_scope["scale"] == "single", restored_scope
    assert restored_scope["trigger"] == {"mode": "normal", "channel": "iq_a", "edge": "falling", "level": 0.25}, restored_scope
    print("PASS drag and right-click detach, restore original dock and keep scope settings")
    if check_shortcuts:
        command("action", json.dumps({"action": "toggle_developer_mode"}))
        until(lambda s: s["developerMode"] is False)
        command("workspace", "assistant")
        until(lambda s: s["activeWorkspace"] == "assistant" and not s["assistant"]["busy"])
        x, y = rect.right // 2, rect.bottom - round(132 * scale)
        def key(code):
            assert user.PostMessageW(hwnd, 0x100, code, 1)
            assert user.PostMessageW(hwnd, 0x101, code, 0xC0000001)
            time.sleep(0.08)

        for index, task in enumerate(("运行调试", "硬件开发", "算法开发", "应用开发", "查看数据")):
            mouse(0x200, 0, x, y)
            mouse(0x201, 1, x, y)
            mouse(0x202, 0, x, y)
            assert user.PostMessageW(hwnd, 0x102, ord("/"), 1)
            time.sleep(0.15)
            for _ in range(index):
                key(0x28)
            key(13)
            if 1 <= index <= 3:
                state = until(lambda s: s["showDeveloperPrompt"], 4)
                assert state["assistant"].get("task") == "运行调试"
                key(27)
                state = until(lambda s: not s["showDeveloperPrompt"], 4)
                assert state["assistant"].get("task") == "运行调试"
                mouse(0x201, 1, x, y)
                mouse(0x202, 0, x, y)
                key(8)
            else:
                state = until(lambda s: s["assistant"].get("task") == task, 4)
            assert not state["assistant"]["developer"]
            assert not state["assistant"]["busy"] and not state["assistant"]["awaitingApproval"]
            assert not state["floatingPanels"] and state["activeWorkspace"] == "assistant"
        print("PASS two user tasks and three gated development tasks, no sends or actions")


def studio_command(studio, args, options):
    proc = subprocess.run(
        [studio, *args, "--json"], timeout=10, capture_output=True, text=True,
        encoding="utf-8", errors="replace", **options,
    )
    if proc.returncode:
        raise RuntimeError(f"RTStudio {args} failed ({proc.returncode}): {proc.stdout} {proc.stderr}")
    return proc.stdout


def run(studio, temp, wide, check_codex):
    source = ROOT / "projects/NEO_75H_KW"
    project = temp / "projects" / source.name / (source.name + ".rtcode.json")
    project.parent.mkdir(parents=True)
    shutil.copyfile(source / project.name, project)
    catalog = temp / "master" / "m2_rtcode" / "catalog"
    shared_catalog = temp / "master" / "shared" / "catalog"
    workbench_dir = temp / "master" / "workbench"
    library = temp / "slave"
    shutil.copytree(ROOT / "master" / "m2_rtcode" / "catalog", catalog)
    shutil.copytree(ROOT / "master" / "shared" / "catalog", shared_catalog)
    shutil.copytree(ROOT / "master" / "workbench", workbench_dir)
    shutil.copytree(ROOT / "slave", library)
    name = source.name + ".rtstudio.json"
    workbench_file = source / name
    if workbench_file.is_file():
        workbench = json.loads(workbench_file.read_bytes())
    else:
        workbench = {
            "schema": "rtstudio-workbench/v1",
            "name": source.name,
            "extends": "../../master/workbench/workbench.rtstudio.json",
            "project": f"{source.name}.rtcode.json",
            "rtlinkProfile": f"{source.name}.rtlink.json",
            "rtscopeProfile": f"{source.name}.rtscope.json",
            "overrides": {},
            "custom": {},
        }
    if wide:
        workbench["overrides"] = {"window": {"width": 2320, "minWidth": 2240}}
    (project.parent / name).write_text(json.dumps(workbench), encoding="utf-8")

    env = os.environ.copy()
    env.setdefault("CARGO_HOME", str(Path.home() / ".cargo"))
    env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
    if check_codex:
        env.setdefault("CODEX_HOME", str(Path.home() / ".codex"))
    else:
        env["CODEX_HOME"] = str(temp / "no-auth")
    for key in ("HOME", "USERPROFILE", "TEMP", "TMP", "TMPDIR", "LOCALAPPDATA", "APPDATA", "XDG_CONFIG_HOME"):
        env[key] = str(temp)
    env.update(RTCODE_ROOT=str(temp), RTCODE_CATALOG_DIR=str(catalog), RTCODE_CODEBASE=str(library))
    cfg_dir = (temp / "Library" / "Application Support" / "rtstudio") if sys.platform == "darwin" else (temp / "rtstudio")
    cfg_dir.mkdir(parents=True, exist_ok=True)
    (cfg_dir / "preferences.json").write_text(json.dumps({"developerMode": True}), encoding="utf-8")
    options = dict(cwd=project.parent, env=env, stdin=subprocess.DEVNULL)
    if os.name == "nt":
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        options.update(startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)
    endpoint = temp / "rtstudio/rtstudio-ui.shm"
    if str(ROOT / "test") not in sys.path:
        sys.path.insert(0, str(ROOT / "test"))
    from shm_support import ShmClient

    def session_alive() -> bool:
        if app.poll() is not None or not endpoint.is_file() or endpoint.stat().st_size == 0:
            return False
        probe = ShmClient(endpoint, timeout=5.0)
        try:
            return probe.is_alive() and probe.server_pid() == app.pid
        finally:
            probe.close()

    def command(*args):
        if not session_alive():
            raise RuntimeError("Lost isolated RTStudio session")
        return json.loads(studio_command(studio, args, options))

    def until(condition, timeout=10):
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline and app.poll() is None:
            time.sleep(0.2)
            if session_alive():
                state = command("inspect")
                assert not state["linkConnected"]
                if condition(state):
                    return state
        raise RuntimeError("Timed out waiting for RTStudio")

    with subprocess.Popen(
        [studio, "--project", project, "--smoke-seconds", "150"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        **options,
    ) as app:
        try:
            until(lambda s: not s["booting"] and s["projectName"] == source.name
                  and s["presentation"]["gap"] == 10, 60)
            def check_edit(path, value, dirty, pending):
                command("set", path, json.dumps(value))
                state = command("inspect")
                assert state["dirty"] == dirty, (path, value, state["dirty"])
                assert state["presentation"]["rebuildPending"] == pending, (path, value, pending)
            opt, lto = "/build/optimization", "/build/lto"
            saved_opt = command("get", "$code/configuration" + opt)["value"]
            saved_lto = command("get", "$code/configuration" + lto)["value"]
            other_opt = "O3" if saved_opt != "O3" else "O2"
            check_edit(opt, other_opt, True, True)
            check_edit(lto, not saved_lto, True, True)
            check_edit(opt, saved_opt, True, True)
            check_edit(lto, saved_lto, False, False)
            check_edit(opt, saved_opt, False, False)
            print("PASS two edits, partial revert, full revert and no-op", flush=True)
            for page in ("board", "actuator"):
                command("page", page)
                state = until(lambda s: s["activePages"].get("configure") == page
                              and s["presentation"]["pageColumns"][1] > 0)
                width, column = state["presentation"]["pageColumns"]
                assert abs((2 * column + 10 if width >= 1430 else column) - width) < 3
                print(page, width, column)
            for key in ("$code/boardPresetId", "$drv/name", "$code/configuration/target/mcu"):
                assert command("get", key)["value"]
            file = workbench_dir / "ui.json"
            design = json.loads(file.read_bytes())
            design["colors"]["PRIMARY"] = ["#66B8FF", "#4BCBFF"]
            design["layout"].update(gap=19, rowPadding=6)
            file.write_text(json.dumps(design), encoding="utf-8")
            state = until(lambda s: s["presentation"]["gap"] == 19)
            assert state["activePages"]["configure"] == "actuator"
            assert not state["presentation"]["rebuildPending"]
            file.write_text("{", encoding="utf-8")
            time.sleep(1.6)
            assert command("inspect")["presentation"]["gap"] == 19
            design["layout"]["gap"] = 10
            file.write_text(json.dumps(design), encoding="utf-8")
            until(lambda s: s["presentation"]["gap"] == 10)
            ext = {"schema": 1, "id": "smoke", "title": "Test Filter", "page": "algo-filter",
                   "fields": [{"type": "integer", "key": "hz", "min": 1, "max": 120, "default": 53, "label": "Test"}]}
            (catalog / "extensions").mkdir(parents=True, exist_ok=True)
            (catalog / "extensions/smoke.json").write_text(json.dumps(ext), encoding="utf-8")
            def extension_visible(s):
                if s["projectRevision"] == state["projectRevision"]:
                    return False
                cards = command("get", "$code/extensionCards/algo-filter")["value"] or []
                return any(c["title"] == "Test Filter" and c["fields"][0]["value"] == 53 for c in cards)
            ext_state = until(extension_visible)
            assert not ext_state["presentation"]["rebuildPending"]
            src_probe = library / "s4_application/fault/fault.h"
            src_probe.write_text(src_probe.read_text(encoding="utf-8") + "\n\n", encoding="utf-8")
            until(lambda s: s["presentation"]["rebuildPending"])
            check_edit(opt, other_opt, True, True)
            check_edit(opt, saved_opt, False, True)
            print("PASS a configuration revert preserves the source change", flush=True)
            command("page", "algo-filter")
            command("workspace", "assistant")
            chat_state = until(lambda s: s["activeWorkspace"] == "assistant")
            assert "op::assistant" not in chat_state["dockPanels"]["operate"]
            assert not chat_state["assistant"]["awaitingApproval"]
            assert not chat_state["assistant"]["answering"], "A login check is not a chat turn"
            def floating(action, panel):
                command("action", json.dumps({"action": action, "panel": panel}))
                state = until(lambda s: (panel in s["floatingPanels"]) == (action == "float_panel"))
                assert state["activeWorkspace"] == "assistant"
                assert state["dockPanels"]["operate"] == chat_state["dockPanels"]["operate"]
                return state["floatingPanels"]
            floating("float_panel", "op::scope")
            assert len(floating("float_panel", "op::scope")) == 1
            command("scope", "fft", "on")
            scope = command("scope", "status")
            assert scope["scope"]["fft"] and scope["panel"] == "op::scope", scope
            assert len(floating("float_panel", "op::pdo")) == 2
            verify_detached_windows(app.pid)
            floating("close_float", "op::pdo")
            assert not floating("close_float", "op::scope")
            if check_codex:
                before = until(lambda s: s["assistant"]["models"] > 0, 20)["assistant"]
                assert before["model"] and before["developer"]
                design["layout"]["gap"] = 15
                file.write_text(json.dumps(design), encoding="utf-8")
                state = until(lambda s: s["presentation"]["gap"] == 15)
                assert state["assistant"]["model"] == before["model"]
                assert state["activeWorkspace"] == "assistant"
                command("workspace", "operate")
                until(lambda s: s["activeWorkspace"] == "operate")
                command("workspace", "assistant")
                state = until(lambda s: s["activeWorkspace"] == "assistant")
                assert state["assistant"]["model"] == before["model"]
            command("page", "actuator")
            design["layout"].setdefault("pages", {})["actuator"] = {"columns": 1}
            design["layout"]["gap"] = 13
            file.write_text(json.dumps(design), encoding="utf-8")
            state = until(lambda s: s["presentation"]["gap"] == 13)
            assert state["presentation"]["pageColumns"] == [0, 0]
            assert not state["dirty"]
            verify_manual_detach(app.pid, command, until, check_shortcuts=not check_codex)
        finally:
            if app.poll() is None and endpoint.is_file():
                try:
                    command("quit")
                except Exception:
                    pass
            if app.poll() is None:
                try:
                    app.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait(timeout=5)
    print("PASS responsive layout, hot reload, detached windows and independent FFT controls")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/debug")
    parser.add_argument("--wide", action="store_true")
    parser.add_argument("--with-codex", action="store_true", help="Check signed-in model list without sending a turn")
    args = parser.parse_args()
    binary = args.bin_dir.resolve() / ("rtstudio.exe" if os.name == "nt" else "rtstudio")
    with tempfile.TemporaryDirectory(prefix="rtstudio-reload-", ignore_cleanup_errors=True) as folder:
        run(binary, Path(folder), args.wide, args.with_codex)
