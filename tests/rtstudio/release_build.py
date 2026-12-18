"""Exercise the shipped rtcode service in a disposable profile. Never contact a probe."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
EXPECTED = dict(hw=(1,1), algo=(2,2), app=(3,4), parameters=(5,5),
                **{"motion-calibration": (6,6), "fault-records": (7,7)})


def verify_neo():
    projects = list((ROOT / "projects").glob("NEO_*/*.rtcode.json"))
    assert projects
    for file in projects:
        placements = json.loads(file.read_bytes())["firmware"]["memory"]["placements"]
        for key, interval in EXPECTED.items():
            assert placements[key]["bankId"] == "internal-flash-1", (file,key)
            assert placements[key]["sectorRange"] == [f"bank1-sector{n}" for n in interval], (file,key)
    print("NEO sector ranges verified", len(projects), flush=True)
    return projects


def verify_boot_vectors(build, report):
    primary, vector = 0x08020000, 0x08080000
    image = (build / "cm7.bin").read_bytes()
    assert len(image) <= 0x80000 and len(image) > vector - primary + 1024
    stack, reset = struct.unpack_from("<II", image)
    assert 0x20000000 < stack <= 0x2001FFC0 and stack % 8 == 0
    assert primary <= reset < primary + 0x20000 and reset & 1
    assert report["identity"]["resetHandler"] == reset
    assert report["identity"]["bootVectorAddress"] == vector
    assert report["externalFirmware"]["applicationAddress"] == vector
    assert report["flashLayout"]["cm7"]["bootVectorAddress"] == vector
    assert image[:664] == image[vector-primary:vector-primary+664]
    ranges = report["images"][0]["flashRanges"]
    assert any(s["address"] == vector and s["bytes"] == 664 for s in ranges)
    assert any(s["address"] == vector + 1024 for s in ranges)
    # Reconstruct the bytes independently from the actual HEX offered for programming.
    upper = 0
    programmed = bytearray()
    for row in (build / "foc.hex").read_text(encoding="ascii").splitlines():
        assert row.startswith(":")
        raw = bytes.fromhex(row[1:])
        assert len(raw) == raw[0] + 5 and not sum(raw) % 256
        kind, data = raw[3], raw[4:-1]
        if kind == 4:
            upper = int.from_bytes(data, "big") << 16
        elif kind == 0:
            assert upper + int.from_bytes(raw[1:3], "big") == primary + len(programmed)
            programmed.extend(data)
        else:
            assert kind in (1, 5)
    assert programmed == image
    return image[:664]


def run(payload):
    projects = verify_neo()
    with tempfile.TemporaryDirectory(prefix="abd-fw-") as folder:
        temp = Path(folder)
        app = temp / "app"
        app.mkdir()
        env = {k:v for k,v in os.environ.items()
               if not k.startswith(("ABD_FOC_", "ADB_FOC_", "RTSTUDIO_", "RTCODE_", "RTLINK_", "RTSCOPE_"))}
        for key in ("TEMP","TMP","TMPDIR","HOME","USERPROFILE","APPDATA","LOCALAPPDATA","XDG_CONFIG_HOME"):
            env[key] = folder
        for key in ("STM32CUBE_H7","HPM_SDK_BASE","ABD_SSC_ROOT"):
            env.pop(key,None)
        shutil.copytree(payload / "catalog", app / "catalog")
        for file in ("rtcode.exe","rtstudio-release.json"):
            shutil.copy2(payload / file, app / file)
        name = "NEO_75H_KW"
        project = temp / name / (name + ".rtcode.json")
        project.parent.mkdir()
        original = (ROOT / "projects" / name / project.name).read_bytes()
        project.write_bytes(original)
        manifest = app / "catalog" / "components.json"
        components = json.loads(base64.b64decode(json.loads(manifest.read_bytes())["body"]))["components"]
        version = json.loads((app / "rtstudio-release.json").read_bytes())["version"]
        dist = ROOT / "dist" / "RTStudio" / ("v" + version)
        items = [dict(path=str(dist / components[key]["url"].split("/")[-1])) for key in ("codebase","stm32h7")]
        with subprocess.Popen([app / "rtcode.exe","serve","--stdio"], cwd=app, env=env,
                              stdin=subprocess.PIPE,stdout=subprocess.PIPE) as srv:
            def rpc(method, **params):
                srv.stdin.write((json.dumps(dict(jsonrpc="2.0",id=1,method=method,params=params))+"\n").encode())
                srv.stdin.flush()
                data = json.loads(srv.stdout.readline())
                assert "error" not in data, (method, str(data.get("error"))[:2200])
                return data["result"]
            try:
                batch = rpc("components.install",items=items)
                assert all(r["ok"] for r in batch["results"]), batch["results"]
                for path in sorted(projects):
                    copy = temp / path.parent.name / path.name
                    copy.parent.mkdir(exist_ok=True)
                    copy.write_bytes(path.read_bytes())
                    opened = rpc("project.open",path=str(copy),syncProfiles=False)
                    state = opened.get("state", opened)
                    plan = state["flashPlan"]
                    assert plan["valid"] and plan["imageBase"] == 0x08020000, path
                    assert state["buildEnv"]["bootJumpAddress"] == "0x08080000", path
                    assert plan["bootVectorAddress"] == 0x08080000, path
                    assert len(plan["ramRegions"]) == 8 and all(r["usedBytes"] == 0 for r in plan["ramRegions"]), path
                    fw = [s for s in plan["segments"] if s["isFirmware"]]
                    assert [s["kib"] for s in fw] == [128,128,256] and all(s["status"] == "待编译" for s in fw), path
                print("Unbuilt RAM, FLASH, boot address verified", len(projects), flush=True)
                def change(pointer, value, indexed, dirty, rebuild):
                    state = rpc("project.mutate", op="set_pointer", pointer=pointer,
                                value=value, indexedField=indexed)
                    assert (state["dirty"], state["rebuildPending"]) == (dirty, rebuild), (
                        pointer, value, state["dirty"], state["rebuildPending"])
                opt = "/build/optimization"
                kv = "/instances/app-control/parameters/torqueKv"
                opened = rpc("project.open", path=str(project), syncProfiles=False)
                doc = opened.get("state", opened)["configuration"]
                level = doc["build"]["optimization"]
                alternate = "O3" if level != "O3" else "O2"
                gain = doc["instances"]["app-control"]["parameters"]["torqueKv"]
                change(opt, alternate, False, True, True)
                change(kv, 12.25 if gain != 12.25 else 5, True, True, True)
                change(opt, level, False, True, False)
                change(kv, gain, True, False, False)
                print("Mixed SDO and build reverts verified", flush=True)
                vectors = None
                last = {}
                for full in (False,False,True,False):
                    start = time.monotonic()
                    result = rpc("project.build",full=full)
                    assert result["state"]["rebuildPending"] is False
                    build = project.parent / "build"
                    stamps = {f.name:f.stat().st_mtime_ns for f in build.glob("*.o")}
                    count = sum(last.get(k) != t for k,t in stamps.items())
                    print(result["title"], round(time.monotonic()-start,2), "s", count, "rebuilt of",len(stamps), flush=True)
                    assert len(stamps)>10 and count == (len(stamps) if full or not last else 0)
                    assert project.read_bytes() == original
                    last = stamps
                    report = json.loads((build/"reports"/"manifest.json").read_bytes())
                    layout = report["flashLayout"]
                    assert report["identity"]["imageAddress"] == 0x08020000
                    table = verify_boot_vectors(build, report)
                    assert vectors is None or vectors == table
                    vectors = table
                    link = json.loads(project.with_suffix("").with_suffix(".rtlink.json").read_bytes())
                    assert link["connection"]["bootVectorAddress"] == "0x08080000"
                    for key, (n, _) in EXPECTED.items():
                        if n >= 5:
                            assert layout["backup"][key]["address"] == 0x08000000 + n*0x20000
                    assert result["state"]["flashPlan"]["layoutChanged"] == False
                    if full:
                        print("Image", hex(report["identity"]["imageAddress"]), "layout", layout.get("cm7"),
                              "library",report["codeLibrary"].get("version"),flush=True)
                    assert (build/"cm7.elf").is_file()
                print("Shipped firmware build and cache checks passed",flush=True)
            finally:
                srv.stdin.close()
                srv.wait(timeout=15)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("payload",type=Path)
    run(parser.parse_args().payload.resolve())
