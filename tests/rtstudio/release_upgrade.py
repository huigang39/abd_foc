"""Run the real Windows installer and launcher with a disposable user profile."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]

def run(stable, candidate, online, background=False, reinstall=False):
    dist = ROOT / "dist" / "RTStudio"
    with tempfile.TemporaryDirectory(prefix="rts-upgrade-", ignore_cleanup_errors=True) as tmp:
        temp = Path(tmp)
        env = {k:v for k,v in os.environ.items()
               if not k.startswith(("ABD_FOC_", "ADB_FOC_", "RTSTUDIO_", "RTCODE_", "RTLINK_", "RTSCOPE_"))}
        for key in ("TEMP", "TMP", "TMPDIR", "HOME", "USERPROFILE", "APPDATA",
                    "LOCALAPPDATA", "XDG_CONFIG_HOME", "CODEX_HOME"):
            env[key] = str(temp)
        startup = subprocess.STARTUPINFO()
        startup.dwFlags |= subprocess.STARTF_USESHOWWINDOW
        startup.wShowWindow = subprocess.SW_HIDE
        opts = dict(cwd=temp, env=env, stdin=subprocess.DEVNULL, startupinfo=startup,
                    creationflags=subprocess.CREATE_NO_WINDOW)
        app = temp / "RTStudio Test"
        studio = app / "rtstudio.exe"
        def install(version):
            version_dir = dist / ("v" + version)
            setup = version_dir / f"ABD-FOC-{version}-windows-x64-setup.exe"
            if not setup.is_file():
                setup = version_dir / f"RTStudio-{version}-windows-x64-setup.exe"
            for line in (version_dir / "SHA256SUMS.txt").read_text().splitlines():
                checksum, filename = line.split()
                assert hashlib.sha256((version_dir / filename).read_bytes()).hexdigest() == checksum
            subprocess.run([setup, "/VERYSILENT", "/PORTABLE=1", "/NORESTART", "/SUPPRESSMSGBOXES",
                            "/NOICONS", "/NOCLOSEAPPLICATIONS", "/DIR=" + str(app)], check=True, timeout=100, **opts)
            assert not list(app.glob("unins*.exe"))
            print("isolated install OK", version, flush=True)
        install(stable)
        def cmd(*args):
            r = subprocess.run([studio,*args,"--json"], capture_output=True, timeout=270, **opts)
            assert r.returncode == 0, (args, r.stdout.decode("utf-8","replace")[:450], r.stderr[:200])
            return json.loads(r.stdout)
        def update(*args):
            state = cmd("update",*args)
            print(*args[:1], state, flush=True)
            return state
        def start(expected):
            endpoint = temp / "rtstudio" / "rtstudio-ui.json"
            with subprocess.Popen([studio,"--smoke-seconds","7"], **opts) as proc:
                deadline = time.monotonic()+22
                inspected = False
                while time.monotonic()<deadline and proc.poll() is None:
                    if endpoint.is_file() and endpoint.stat().st_size and not inspected:
                        state = cmd("inspect")
                        assert not state["linkConnected"]
                        if not state["booting"]:
                            inspected = True
                            print("GUI ready, disconnected", flush=True)
                    time.sleep(.3)
                assert proc.wait(timeout=10)==0 and inspected
            state = update("status")
            assert not state["trial"] and state["active"]==expected, state
            assert cmd("--version")["version"]==expected
        assert cmd("--version")["version"]==stable
        if reinstall:
            # A client that assumes the old ZIP name needs a one-time setup upgrade.
            marker = temp / "ABD-FOC" / "projects" / "keep-me.txt"
            marker.parent.mkdir(parents=True, exist_ok=True)
            marker.write_bytes(b"preserve me")
            assert update("pause")["paused"]
            install(candidate)
            assert cmd("--version")["version"] == candidate
            assert update("status")["active"] == candidate
            assert update("pause")["paused"]
            start(candidate)
            assert marker.read_bytes() == b"preserve me"
            print("PASS setup upgrade", stable, "->", candidate, flush=True)
            return
        if background:
            with subprocess.Popen([studio,"--smoke-seconds","270"], **opts) as proc:
                try:
                    deadline = time.monotonic()+255
                    while time.monotonic()<deadline and proc.poll() is None:
                        state = cmd("update","status")
                        assert state["active"]==stable and not state["paused"]
                        if state["pending"]:
                            break
                        assert not state["notice"], state["notice"]
                        time.sleep(1)
                    assert state["pending"]==candidate, state
                    assert not cmd("inspect")["linkConnected"]
                    print("Signed stable update staged automatically, GUI still running", flush=True)
                finally:
                    if proc.poll() is None:
                        cmd("quit")
                    assert proc.wait(timeout=18)==0
            start(candidate)
            assert update("status")["previous"]==stable
            assert update("rollback")["pending"]==stable
            start(stable)
            assert update("status")["paused"]
            print("PASS automatic stable channel")
            return
        assert update("pause")["paused"]
        start(stable)
        if online:
            pending = update("stage", candidate)
        else:
            pending = update("import", dist / ("v"+candidate) / "app-update.json")
        assert pending["pending"]==candidate and pending["active"]==stable
        start(candidate)
        pending = update("rollback")
        assert pending["pending"]==stable and pending["paused"]
        start(stable)
        assert update("status")["previous"]==candidate
        print("PASS", "online" if online else "offline", stable, "->", candidate, "->", stable, flush=True)

if __name__=="__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--stable",default="0.2.0")
    p.add_argument("--candidate",default="0.2.1")
    p.add_argument("--online",action="store_true")
    p.add_argument("--background",action="store_true")
    p.add_argument("--reinstall", action="store_true")
    a=p.parse_args()
    run(a.stable,a.candidate,a.online,a.background,a.reinstall)
