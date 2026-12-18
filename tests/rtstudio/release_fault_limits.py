"""Test the released fault cards and generated firmware on a copy of NEO_75H_KW."""
import argparse
import base64
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def check_encoder(firmware, temp):
    # Run the actual GW driver and mock UART. At exactly 750 ms the pending
    # reply is valid, one microsecond later the configured query must fail.
    test = (ROOT / "tests/firmware/test_encoder_gw.c").read_text(encoding="utf8")
    marker = "    encoder_driver.calibration_service(0u, 1000501u);"
    assert test.count(marker) == 1
    test = test.replace(marker, """    encoder_driver.calibration_service(0u, 750500u);
    assert(encoder_driver.calibration_status().active);
    encoder_driver.calibration_service(0u, 750501u);""")
    for old, deadline in ((180000000, 181000000), (360000000, 361000000)):
        original = f"    encoder_driver.calibration_service(0u, {old}u);"
        assert test.count(original) == 1
        test = test.replace(original, f"""    encoder_driver.calibration_service(0u, {deadline - 1}u);
    assert(encoder_driver.calibration_status().active);
    encoder_driver.calibration_service(0u, {deadline}u);""")
    assert test.count("(void)timeout_us;") == 1
    test = test.replace("(void)timeout_us;", "assert(timeout_us == 101000u);")
    source = temp / "encoder.c"
    source.write_text(test, encoding="utf8")
    exe = temp / "encoder.exe"
    includes = sorted({str(p.parent) for p in firmware.rglob("*.h")})
    subprocess.run(["gcc", "-std=c11", "-Werror", *["-I"+p for p in includes],
                    str(source), str(firmware/"hardware/board/drivers/encoder/gw.c"), "-o", str(exe)], check=True)
    subprocess.run([exe], check=True)
    print("GW query deadline verified at 750000 and 750001 us, TX and both axis deadlines passed", flush=True)


def run(payload):
    with tempfile.TemporaryDirectory(prefix="abd-limits-") as folder:
        temp = Path(folder)
        app = temp / "app"
        app.mkdir()
        env = {k:v for k,v in os.environ.items() if not k.startswith(
            ("ABD_FOC_", "ADB_FOC_", "RTSTUDIO_", "RTCODE_", "RTLINK_", "RTSCOPE_"))}
        for key in ("TEMP","TMP","TMPDIR","HOME","USERPROFILE","APPDATA","LOCALAPPDATA","XDG_CONFIG_HOME"):
            env[key] = folder
        shutil.copytree(payload / "catalog", app / "catalog")
        for file in ("rtcode.exe","rtstudio-release.json"):
            shutil.copy2(payload / file, app / file)
        name = "NEO_75H_KW"
        project = temp / name / (name + ".rtcode.json")
        project.parent.mkdir()
        original = ROOT / "projects" / name / project.name
        project.write_bytes(original.read_bytes())
        version = json.loads((app / "rtstudio-release.json").read_bytes())["version"]
        dist = ROOT / "dist/RTStudio" / ("v" + version)
        manifest = json.loads((app/"catalog/components.json").read_bytes())
        components = json.loads(base64.b64decode(manifest["body"]))["components"]
        items = [dict(path=str(dist/components[k]["url"].split("/")[-1])) for k in ("codebase","stm32h7")]
        with subprocess.Popen([app/"rtcode.exe","serve","--stdio"], cwd=app, env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as srv:
            def rpc(method, **params):
                req = dict(jsonrpc="2.0",id=1,method=method,params=params)
                srv.stdin.write((json.dumps(req)+"\n").encode())
                srv.stdin.flush()
                data = json.loads(srv.stdout.readline())
                assert "error" not in data, (method, str(data["error"])[:900])
                result = data["result"]
                return result if method=="components.install" else result.get("state",result)

            def opened():
                return rpc("project.open", path=str(project), syncProfiles=False)

            def fields(state):
                return {f["key"]:f for c in state["faultThresholdCards"] for f in c["fields"]}

            def edit(key, n):
                field = initial[key]
                return rpc("project.mutate", op=field["op"], faultId=field["faultId"], key=key, value=n)

            try:
                batch = rpc("components.install",items=items)
                assert all(r["ok"] for r in batch["results"])
                state = opened()
                initial = fields(state)
                rows, cards = state["faultRows"], state["faultThresholdCards"]
                print(len(rows),"faults",len(cards),"cards",sum(len(c["fields"]) for c in cards),"fields",flush=True)
                print([r["displayName"] for r in rows if not r.get("thresholdTitle")], flush=True)
                assert all(any(r["id"]==c["id"] and r["thresholdTitle"]==c["title"] for r in rows) for c in cards)
                assert not any(c["kind"].startswith("gw_") for c in cards)
                assert initial["controlIrqIntervalLimitPercent"]["value"]==150
                assert initial["adcOffsetTolerancePercent"]["value"]==2.5
                assert initial["zeroGap"]["value"]==1.2
                assert initial["zeroStd"]["value"]==0.02
                assert initial["encoderQueryMs"]["value"]==1000
                assert edit("encoderQueryMs",750)["rebuildPending"]
                undo=edit("encoderQueryMs",1000)
                assert not undo["dirty"] and not undo["rebuildPending"]
                changes = dict(adcOffsetTolerancePercent=2, controlIrqIntervalLimitPercent=140, adcRailPercent=0.25,
                               phaseMinSamples=40, encoderQueryMs=750, encoderTxMs=101, encoderSingleS=181,
                               encoderBothS=361, calibrationRepeatDeg=18, angleWaitMs=6,
                               zeroStd=0.014, frictionResidualA=0.12, rippleResidualNm=0.2, frictionBandC=8)
                for k,v in changes.items():
                    state = edit(k,v)
                    assert fields(state)[k]["value"]==v, (k,fields(state)[k]["value"],v)
                assert not state["validation"]["totalErrors"], str(state["validation"])[:600]
                for k in changes:
                    restored = edit(k,initial[k]["value"])
                assert not restored["dirty"] and not restored["rebuildPending"], "batch undo failed"
                for k,v in changes.items():
                    edit(k,v)
                rpc("project.save")
                state = opened()
                for k,v in changes.items():
                    assert fields(state)[k]["value"]==v, (k,fields(state)[k]["value"],v)
                print("Save, reload and undo passed",flush=True)
                rpc("project.build",full=True)
                fw=project.parent/"firmware"
                cfg=(fw/"application/fault/config.inc").read_text()
                for item in [".control_interval_limit_us = 70,", ".adc_rail = 0.0025f,", ".adc_offset_tolerance = 0.02f,"]:
                    assert item in cfg,item
                header=(fw/"application/fault/detection_limits.h").read_text()
                for item in ["ABD_ENCODER_QUERY_US 750000u","ABD_PHASE_MIN_SAMPLES 40u","ABD_ANGLE_WAIT_US 6000u","ABD_FRICTION_BAND_C 8.0f"]:
                    assert item in header,item
                assert ".max_std_nm = 0.014f," in (fw/"sdo/config.inc").read_text()
                cal=(fw/"algorithms/calibration/config.inc").read_text()
                assert ".residual_nm = 0.2f," in cal and ".residual_a = 0.12f," in cal
                check_encoder(fw,temp)
                edit("encoderQueryMs",800)
                rpc("project.build",full=False)
                assert "ABD_ENCODER_QUERY_US 800000u" in (fw/"application/fault/detection_limits.h").read_text()
                print("Full and incremental firmware builds passed",flush=True)
            finally:
                srv.stdin.close()
                srv.wait(timeout=20)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("payload",type=Path)
    run(parser.parse_args().payload)
