"""Exercise app-wide component imports with a private user profile and the packaged rtcode."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile


def test_install(binary: Path, dist: Path) -> None:
    repo = Path(__file__).resolve().parents[2]
    with tempfile.TemporaryDirectory(prefix="components-") as temp:
        app = Path(temp) / "RTStudio"
        app.mkdir()
        exe = app / binary.name
        shutil.copy2(binary, exe)
        shutil.copytree(repo / "catalog", app / "catalog")
        for project in (repo / "projects").glob("*/*.rtcode.json"):
            folder = app / "projects" / project.parent.name
            folder.mkdir(parents=True, exist_ok=True)
            shutil.copy2(project, folder)
        env = dict(os.environ, TEMP=temp, TMP=temp, TMPDIR=temp, LOCALAPPDATA=temp,
                   USERPROFILE=temp, HOME=temp, XDG_DATA_HOME=temp)
        for key in ("ABD_FOC_ROOT", "ADB_FOC_ROOT", "ABD_FOC_CODEBASE", "ABD_FOC_CATALOG_DIR",
                    "HPM_SDK_BASE", "STM32CUBE_H7", "PSC3_SDK_ROOT", "ABD_SSC_ROOT"):
            env.pop(key, None)

        def call(*methods):
            data = b"".join((json.dumps(dict(jsonrpc="2.0", id=i, method=m, params=p)) + "\n").encode()
                            for i, (m, p) in enumerate(methods))
            proc = subprocess.run([str(exe), "serve", "--stdio"], input=data, capture_output=True,
                                  cwd=app, timeout=300, env=env, check=True)
            replies = [json.loads(line) for line in proc.stdout.splitlines() if line.startswith(b"{")]
            assert len(replies) == len(methods), (len(replies), proc.stderr[:500])
            return replies

        def select(name):
            return ("project.open", dict(path=str(app / "projects" / name / (name + ".rtcode.json")),
                                         syncProfiles=False))

        def install(name):
            pattern = "ABD-FOC-Codebase*.zip" if name == "codebase" else f"ABD-FOC-SDK-{name}*.zip"
            return ("components.import", {"path": str(next(dist.glob(pattern)))})

        def state(reply):
            assert "error" not in reply, reply.get("error")
            return reply["result"]

        def options(snapshot, key):
            return {entry["value"] for entry in snapshot["presets"][key]}

        read = ("project.state", {})
        initial, denied, cb, hpm, yita, denied_again, stm, neo, ssc, psc = call(
            read, select("NEO_75H_LD"), install("codebase"), install("hpm5e"),
            select("YITA_100P"), select("NEO_75H_LD"), install("stm32h7"),
            select("NEO_75H_LD"), install("ethercat-ssc"), install("psc3"))
        assert not options(state(initial), "mcus")
        assert not options(state(cb), "workspaceProjects")
        for reply in (denied, denied_again):
            assert "STM32H7" in str(reply.get("error")), reply.get("error")
        assert options(state(hpm), "workspaceProjects") == {"YITA_100P"}
        assert options(state(hpm), "boards") == {"driver-0", "ytd-hpm5e3y"}
        assert state(yita)["buildEnv"]["platformId"] == "hpm5e"
        assert state(yita)["v3"] == state(stm)["v3"]
        assert "NEO_75H_LD" in options(state(stm), "workspaceProjects")
        assert "psc3-igan" not in options(state(stm), "boards")
        assert state(neo)["buildEnv"]["platformId"] == "stm32h7"
        assert state(neo)["v3"] == state(ssc)["v3"] == state(psc)["v3"]
        assert "psc3-igan" in options(state(psc), "boards")
        assert all(r["ready"] for r in state(psc)["components"]), state(psc)["components"]
        print("Empty app, three SDKs, pre-project import, filtering and unchanged project passed.", flush=True)

        config = Path(temp) / "ABD-FOC/build-paths.json"
        old = config.read_bytes()
        assert set(json.loads(old)["sdks"]) == {"stm32h7", "hpm5e", "psc3", "ethercat-ssc"}
        bad = Path(temp) / "bad.zip"
        with zipfile.ZipFile(bad, "w") as archive:
            archive.writestr("../bad", "invalid")
        start, failed, after = call(select("NEO_75H_LD"), ("components.import", {"path": str(bad)}), read)
        assert "error" in failed
        assert all(r["ready"] for r in state(start)["components"])
        assert state(start)["buildEnv"]["sdkPath"] == state(after)["buildEnv"]["sdkPath"]
        assert config.read_bytes() == old and not (app / "bad").exists()
        print("Restart, SDK lookup, invalid archive and rollback passed.", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("rtcode", type=Path)
    parser.add_argument("components", type=Path)
    args = parser.parse_args()
    test_install(args.rtcode.resolve(), args.components.resolve())
