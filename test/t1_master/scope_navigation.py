import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def studio_command(studio, args, options):
    proc = subprocess.run(
        [studio, *args, "--json"], timeout=10, capture_output=True, text=True,
        encoding="utf-8", errors="replace", **options,
    )
    if proc.returncode:
        raise RuntimeError(f"RTStudio {args} failed ({proc.returncode}): {proc.stdout} {proc.stderr}")
    return proc.stdout


def run(bin_dir, project, work):
    suffix = ".exe" if os.name == "nt" else ""
    for tool in ("rtstudio", "rtlink", "rtcode", "rtscope"):
        if not (bin_dir / (tool + suffix)).is_file():
            raise FileNotFoundError(bin_dir / (tool + suffix))
    studio = bin_dir / ("rtstudio" + suffix)
    target = work / project.name
    target.write_bytes(project.read_bytes())
    env = os.environ.copy()
    env.setdefault("CARGO_HOME", str(Path.home() / ".cargo"))
    env.setdefault("RUSTUP_HOME", str(Path.home() / ".rustup"))
    for key in ("HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME", "TEMP", "TMP", "TMPDIR"):
        env[key] = str(work)
    cfg_dir = (work / "Library" / "Application Support" / "rtstudio") if sys.platform == "darwin" else (work / "rtstudio")
    cfg_dir.mkdir(parents=True, exist_ok=True)
    (cfg_dir / "preferences.json").write_text(json.dumps({"developerMode": True}), encoding="utf-8")
    (cfg_dir / "tools.json").write_text(
        json.dumps(
            {
                "rtcode": str(bin_dir / ("rtcode" + suffix)),
                "rtlink": str(bin_dir / ("rtlink" + suffix)),
                "rtscope": str(bin_dir / ("rtscope" + suffix)),
            },
            ensure_ascii=False,
        ),
        encoding="utf-8",
    )
    options = dict(cwd=work, env=env, stdin=subprocess.DEVNULL)
    if os.name == "nt":
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        options.update(startupinfo=startup, creationflags=subprocess.CREATE_NO_WINDOW)
    endpoint = work / "rtstudio" / "rtstudio-ui.json"

    def command(*args):
        if app.poll() is not None or json.loads(endpoint.read_bytes())["pid"] != app.pid:
            raise RuntimeError("Lost the isolated RTStudio session")
        result = studio_command(studio, args, options)
        return json.loads(result)

    def check(enabled, points, *panel):
        view = command("scope", "status", *panel)["scope"]
        assert (view["fft"], view["points"]) == (enabled, points), view

    with subprocess.Popen(
        [studio, "--project", target, "--smoke-seconds", "45"],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        **options,
    ) as app:
        try:
            deadline = time.monotonic() + 25
            while time.monotonic() < deadline and app.poll() is None:
                time.sleep(0.2)
                if endpoint.is_file() and endpoint.stat().st_size:
                    state = command("inspect")
                    if not state["booting"] and state.get("projectName") == project.name.removesuffix(".rtcode.json"):
                        break
            else:
                raise RuntimeError("RTStudio did not open the test project")
            assert not state["linkConnected"]
            data = command("rpc", "rtscope", "scope.read", '{"view":"samples","maxRows":1}')["result"]
            live = {tab["id"]: tab for tab in data["presetTabs"] if tab["id"].startswith("live-")}
            for key in ("electrical_zero", "encoder_joint", "friction_id", "torque_ripple", "load_torque_zero"):
                assert live["live-" + key]["title"].endswith(" · 实时观测"), key
            friction = live["live-friction_id"]
            assert friction["title"] == "摩擦辨识 · 实时观测"
            assert friction["channels"] == [
                "iq_a", "output_velocity_rad_s", "id_a", "motor_temp_c", "inverter_temp_c"
            ]
            check(False, 2048)
            command("scope", "fft", "on")
            command("scope", "points", "4096")
            command("workspace", "configure")
            assert command("inspect")["activeWorkspace"] == "configure"
            check(True, 4096)
            for name in ("gravity", "sound"):
                command("panel", name)
                check(True, 4096)
            other = command("scope", "new")["panel"]
            check(False, 2048, "--panel", other)
            command("scope", "points", "1024", "--panel", other)
            command("workspace", "configure")
            check(True, 4096)
            check(False, 1024, "--panel", other)
            command("scope", "fft", "off")
            command("workspace", "configure")
            check(False, 4096)
            assert not command("inspect")["linkConnected"]
            command("quit")
            assert app.wait(timeout=15) == 0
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
    print("PASS calibration live tabs, scope navigation and FFT panel isolation")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--bin-dir", type=Path, default=ROOT / "target/debug")
    parser.add_argument("--project", type=Path, default=ROOT / "projects/NEO_75H_LD/NEO_75H_LD.rtcode.json")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=ROOT / "target", prefix="scope-navigation-", ignore_cleanup_errors=True) as folder:
        run(args.bin_dir.resolve(), args.project.resolve(), Path(folder))
