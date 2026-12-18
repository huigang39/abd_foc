"""Check independent component rollback, failed imports and project preservation."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def check(payload, sdk, online=False):
    with tempfile.TemporaryDirectory(prefix="rts-components-") as folder:
        tmp = Path(folder)
        env = {k:v for k,v in os.environ.items()
               if not k.startswith(("ABD_FOC_", "ADB_FOC_", "RTSTUDIO_", "RTCODE_", "RTLINK_", "RTSCOPE_"))}
        for key in ("TEMP", "TMP", "TMPDIR", "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA",
                    "XDG_CONFIG_HOME", "CODEX_HOME"):
            env[key] = folder
        for key in ("STM32CUBE_H7","HPM_SDK_BASE","ABD_SSC_ROOT"):
            env.pop(key, None)
        app = tmp / "app"
        app.mkdir()
        shutil.copytree(payload / "catalog", app / "catalog")
        for item in ("rtcode.exe", "rtstudio-release.json"):
            shutil.copy2(payload / item, app / item)
        version = json.loads((app / "rtstudio-release.json").read_bytes())["version"]

        def rpc(method, expect_error=False, **params):
            data = json.dumps(dict(jsonrpc="2.0", id=1, method=method, params=params)) + "\n"
            proc = subprocess.run([app / "rtcode.exe","serve","--stdio"], input=data.encode(),
                                  cwd=app, capture_output=True, timeout=240, env=env, check=True)
            result, = [json.loads(v) for v in proc.stdout.splitlines() if v.startswith(b"{")]
            assert ("error" in result) == expect_error, (method,result.get("error"))
            return result.get("result")

        def choose(path):
            rpc("components.import", path=str(path))

        def switch(key):
            rpc("components.switch", component=key)

        config = tmp / "ABD-FOC" / "build-paths.json"
        def active():
            info = json.loads(config.read_bytes())
            return info["codebase"], info["sdks"]["stm32h7"]

        def rows(state):
            return {r["id"]:r for r in state["components"]}

        if online:
            available = {"codebase", "stm32h7", "hpm5e"}
            original = rows(rpc("project.state"))
            assert {k for k,v in original.items() if v["available"]} == available
            assert not any(original[k]["ready"] for k in available)
            for name in ["NEO_75H_KW", "YITA_100P"]:
                folder = config.parent / "projects" / name
                folder.mkdir(parents=True)
                shutil.copy2(ROOT / "projects" / name / (name+".rtcode.json"), folder)
            choices = rpc("project.state")["presets"]["projectChoices"]
            assert len(choices) == 2
            for choice in choices:
                assert not choice["sdkReady"]
                opened = rpc("project.open",path=choice["value"],syncProfiles=False,allowMissingSdk=True)
                assert opened["projectName"] == choice["label"] and opened["platformMissing"]
            checked = rows(rpc("components.check"))
            assert all(checked[k]["version"] == original[k]["version"] for k in available)
            batch = rpc("components.install", items=[dict(component=k) for k in sorted(available)])
            assert len(batch["results"]) == 3 and all(r["ok"] for r in batch["results"]), batch["results"]
            entries = rows(batch["state"])
            for key in ("codebase","stm32h7","hpm5e"):
                item = entries[key]
                assert item["ready"] and not item["available"] and item["installed"] == checked[key]["version"], item
                assert not rows(rpc("project.state"))[key]["available"]
                print("Installed and verified",key,item["installed"],flush=True)
            for choice in rpc("project.state")["presets"]["projectChoices"]:
                assert choice["sdkReady"]
                opened = rpc("project.open",path=choice["value"],syncProfiles=False)
                assert opened["projectName"] == choice["label"]
            assert len(rpc("project.state")["presets"]["projectChoices"]) == 2
            before = config.read_bytes()
            for key in ("psc3", "ethercat-ssc", "app", "codebase"):
                rpc("components.update",expect_error=True,component=key)
            assert config.read_bytes() == before
            print("Online packages and local project switching passed")
            return

        manifest = app / "catalog" / "components.json"
        if manifest.is_file():
            doc = json.loads(base64.b64decode(json.loads(manifest.read_bytes())["body"]))
            dist = ROOT / "dist" / "RTStudio" / ("v" + version)
            items = []
            for key, asset in doc["components"].items():
                archive = dist / asset["url"].split("/")[-1]
                assert hashlib.sha256(archive.read_bytes()).hexdigest() == asset["sha256"]
                items.append(dict(path=str(archive)))
            invalid = tmp / "incomplete.zip"
            invalid.write_bytes(b"bad archive")
            batch = rpc("components.install", items=[items[0],dict(path=str(invalid)),*items[1:], items[0]])
            assert [r["ok"] for r in batch["results"]] == [True, False, True, True, False], batch["results"]
            for key, asset in doc["components"].items():
                item = rows(batch["state"])[key]
                assert item["ready"] and item["installed"] == asset["version"] and not item["available"]
            before = config.read_bytes()
            wrong = dist / doc["components"]["hpm5e"]["url"].split("/")[-1]
            rpc("components.import",expect_error=True,component="stm32h7",path=str(wrong))
            assert config.read_bytes() == before
            print("Three offline ZIP installs and wrong-platform rejection OK",flush=True)

        # The local fixtures are copied. The second library has only its version changed.
        library = tmp / "library"
        shutil.copytree(ROOT / "codebase", library)
        choose(library)
        choose(sdk)
        c1, s1 = active()
        library2 = tmp / "library-next"
        shutil.copytree(library,library2)
        doc = json.loads((library2 / "library.json").read_bytes())
        doc["version"]="9.9.9"
        (library2 / "library.json").write_text(json.dumps(doc), encoding="utf-8")
        choose(shutil.make_archive(str(tmp / "library-next"), "zip", library2))
        sdk2 = tmp / "sdk-copy"
        shutil.copytree(sdk,sdk2)
        choose(sdk2)
        c2,s2 = active()
        assert c2!=c1 and s2!=s1
        switch("codebase")
        assert active()==(c1,s2)
        switch("stm32h7")
        assert active()==(c1,s1)
        switch("codebase")
        switch("stm32h7")
        assert active()==(c2,s2)
        # Each RPC starts a new process. The picker must retain older versions
        # after restart and use stable keys even when the ordering changes.
        library3 = tmp / "library-third"
        shutil.copytree(library, library3)
        doc["version"] = "9.9.10"
        (library3 / "library.json").write_text(json.dumps(doc), encoding="utf-8")
        choose(library3)
        c3, _ = active()
        choices = rows(rpc("project.state"))
        assert choices["codebase"]["installed"] == "9.9.10"
        options = choices["codebase"]["versions"]
        assert options[0]["label"] == "9.9.9"
        original = next(v for v in options if v["note"] == "本地" and v["label"] != "9.9.9")
        rpc("components.switch", component="codebase", versionId=original["value"])
        assert active() == (c1, s2)
        before = config.read_bytes()
        rpc("components.switch", expect_error=True, component="codebase", versionId=original["value"])
        rpc("components.switch", expect_error=True, component="stm32h7", versionId=options[0]["value"])
        rpc("components.switch", expect_error=True, component="codebase", versionId=str(library3))
        assert before == config.read_bytes()
        rpc("components.switch", component="codebase", versionId=options[0]["value"])
        assert active() == (c2, s2)
        sdk_key = next(v["value"] for v in choices["stm32h7"]["versions"] if v["note"] == "本地")
        rpc("components.switch", component="stm32h7", versionId=sdk_key)
        assert active() == (c2, s1)
        alt = rows(rpc("project.state"))["codebase"]["versions"]
        third = next(v for v in alt if v["label"] == "9.9.10")
        assert c3 not in (c1, c2)
        library3.rename(tmp / "removed-library")
        before = config.read_bytes()
        rpc("components.switch", expect_error=True, component="codebase", versionId=third["value"])
        assert before == config.read_bytes()
        assert third not in rows(rpc("project.state"))["codebase"]["versions"]
        print("Version picker: direct selection, SDK isolation and stale keys OK", flush=True)
        backup = config.read_bytes()
        rpc("components.import",expect_error=True,path=str(tmp/"bad.zip"))
        assert backup==config.read_bytes()
        print("Component import, rollback, reselect and bad package OK")

        project = tmp / "NEO_75H_KW.rtcode.json"
        original = (ROOT / "projects" / "NEO_75H_KW" / project.name).read_bytes() + b"\n\n"
        project.write_bytes(original)
        rpc("project.open",path=str(project),syncProfiles=False)
        rpc("project.save",path=str(project))
        assert (tmp / ".rtstudio-backups" / version / project.name).read_bytes()==original
        future = json.loads(original)
        future["schemaVersion"]=4
        project.write_text(json.dumps(future),encoding="utf-8")
        protected=project.read_bytes()
        rpc("project.open",expect_error=True,path=str(project),syncProfiles=False)
        rpc("project.save",expect_error=True,path=str(project))
        assert project.read_bytes()==protected
        print("Original saved once, newer format protected on open and save OK")


if __name__=="__main__":
    p=argparse.ArgumentParser()
    p.add_argument("payload",type=Path)
    p.add_argument("--sdk",type=Path,default=ROOT/".tools"/"stm32h7-sdk")
    p.add_argument("--online",action="store_true")
    a=p.parse_args()
    check(a.payload.resolve(),a.sdk.resolve(),a.online)
