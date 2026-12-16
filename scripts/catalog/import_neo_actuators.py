import argparse
import ast
import hashlib
import json
import math
import os
from copy import deepcopy
from pathlib import Path
from tempfile import NamedTemporaryFile

ROOT = Path(__file__).resolve().parents[2]
MOTOR = {
    "polePairs": "npp", "resistanceOhm": "rs", "inductanceDH": "ld",
    "inductanceQH": "lq", "fluxWb": "psi", "inertiaKgM2": "j",
    "ratedCurrentA": "cur_rated", "maxCurrentA": "cur_peak",
    "ratedTorqueNm": "tor_rated", "maxTorqueNm": "tor_peak",
    "warningTemperatureC": "warn_temp_max", "maxTemperatureC": "fault_temp_max",
}


def torque_tables(source):
    path = source / "CM7/FocDriver/tools/params/param_list_factory_data.py"
    original = path.read_bytes()
    definitions = {
        node.targets[0].id: ast.literal_eval(node.value)
        for node in ast.parse(original.decode("utf-8-sig")).body
        if isinstance(node, ast.Assign)
        and isinstance(node.targets[0], ast.Name)
        and node.targets[0].id in {"FIELDS", "PRESETS"}
    }
    defaults = definitions["FIELDS"]
    result = {}
    for name, preset in definitions["PRESETS"]["sw"].items():
        def number(key):
            return float(preset[key] if key in preset else defaults[key]["value"])

        count = number("sw.ctrl.cur_tor_map.cnt")
        if not count.is_integer() or not 0 <= count <= 32:
            raise ValueError(f"{name}: invalid torque table length")
        if not count:
            continue
        rows = [
            {"currentA": number(f"sw.ctrl.cur_tor_map.data[{index}].cur"),
             "torqueNm": number(f"sw.ctrl.cur_tor_map.data[{index}].tor")}
            for index in range(int(count))
        ]
        if any(not math.isfinite(value) for row in rows for value in row.values()):
            raise ValueError(f"{name}: invalid torque table")
        if any(a["currentA"] >= b["currentA"] or a["torqueNm"] >= b["torqueNm"]
               for a, b in zip(rows, rows[1:])):
            raise ValueError(f"{name}: non-monotonic torque table")
        result[name] = rows
    return result, {
        "path": path.relative_to(source).as_posix(),
        "sha256": hashlib.sha256(original).hexdigest(),
        "axis": "output",
        "currentUnit": "A",
        "torqueUnit": "N*m",
    }


def encode(document):
    text = json.dumps(document, ensure_ascii=False, indent=2, allow_nan=False)
    return (text + "\n").replace("\n", os.linesep).encode("utf-8")


def write(path, data):
    if path.is_file() and path.read_bytes() == data:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = NamedTemporaryFile(dir=path.parent, delete=False)
    temp_path = Path(temp.name)
    try:
        with temp:
            temp.write(data)
        temp_path.replace(path)
    finally:
        temp_path.unlink(missing_ok=True)


def fill_defaults(asset, template):
    for key, value in template.items():
        if key not in asset:
            asset[key] = deepcopy(value)
        elif isinstance(value, dict) and isinstance(asset[key], dict):
            fill_defaults(asset[key], value)


def load_preset(target, template, name):
    if target.exists():
        document = json.loads(target.read_text(encoding="utf-8-sig"))
        if document.get("kind") != "actuator" or not isinstance(document.get("asset"), dict):
            raise ValueError(f"{target}: invalid actuator preset")
        asset = document["asset"]
        if asset.get("id", target.stem) != target.stem:
            raise ValueError(f"{target}: mismatched actuator ID")
    else:
        asset = {"id": target.stem, "name": name}
        document = {"schemaVersion": 1, "kind": "actuator", "asset": asset}
    asset.setdefault("id", target.stem)
    asset.setdefault("name", name)
    fill_defaults(asset, template)
    return document


def import_parameters(asset, parameters, filename):
    def number(key):
        value = float(parameters[key])
        if not math.isfinite(value):
            raise ValueError(f"{filename}: nonfinite {key}")
        return value if value != 0 else None

    motor = asset["motor"]
    for key, legacy in MOTOR.items():
        motor[key] = number("mech.motor." + legacy)
    pairs = motor["polePairs"]
    if pairs is None or not pairs.is_integer() or pairs < 1:
        raise ValueError(f"{filename}: invalid pole pair count")
    motor["polePairs"] = int(pairs)
    rated_speed = number("mech.motor.vel_rated")
    motor["ratedSpeedRpm"] = rated_speed * 60 / math.tau if rated_speed is not None else None
    motor["ntcModel"] = parameters["mech.ntc.stator_uv"].removeprefix("NTC_")
    reducer = asset["reducer"]
    reducer["ratio"] = number("mech.reducer.outshaft_ratio")
    reducer["maxOutputTorqueNm"] = number("mech.reducer.tor_peak")
    reducer["peakTorqueMargin"] = number("mech.reducer.tor_peak_margin")
    asset.setdefault("sensors", {})["torque"] = parameters["hw.tor_sensor.sensor.type"].removeprefix("MC_TOR_SENSOR_")


def import_curve(asset, curve, origin):
    provenance = asset["source"]
    if curve:
        if not asset.get("torqueCalibration"):
            asset["torqueCalibrationEnabled"] = True
        asset["torqueCalibration"] = curve
        provenance.setdefault("torqueCalibration", {}).update(origin)
    elif "torqueCalibration" in provenance:
        provenance.pop("torqueCalibration")
        asset["torqueCalibration"] = []
        asset["torqueCalibrationEnabled"] = False


def migrate(source):
    catalog = ROOT / "catalog"
    options = json.loads((catalog / "project_options.json").read_text(encoding="utf-8-sig"))
    template = options["equipment"]["actuatorTemplate"]
    files = sorted((source / "CM7/FocDriver/config/actuators/NEO").glob("*.json"))
    if not files:
        raise ValueError("NEO profile directory is missing or empty")
    curves, curve_source = torque_tables(source)
    archive = ROOT / "projects/neo_import"
    entries = []
    outputs = {}
    for path in files:
        target = catalog / "actuators" / (path.stem.lower() + ".json")
        if target in outputs:
            raise ValueError(f"{path.name}: duplicate actuator ID")
        original = path.read_bytes()
        document = json.loads(original.decode("utf-8-sig"))
        parameters = {row["path"]: row["value"] for row in document["parameters"]}
        preset = load_preset(target, template, path.stem)
        asset = preset["asset"]
        import_parameters(asset, parameters, path.name)
        asset.setdefault("source", {}).update(
            project="neofsa", path=path.relative_to(source).as_posix(),
            sha256=hashlib.sha256(original).hexdigest(),
        )
        import_curve(asset, curves.get(path.stem), curve_source)
        outputs[target] = encode(preset)
        outputs[archive / "source" / path.name] = original
        entries.append({
            "name": path.stem,
            "source": asset["source"],
            "missingMotorFields": [key for key in MOTOR if asset["motor"][key] is None],
            "torqueSensor": asset["sensors"]["torque"],
            "measuredTorqueTable": path.stem in curves,
        })
    outputs[archive / "manifest.json"] = encode({"schemaVersion": 1, "profiles": entries})
    for target, data in outputs.items():
        write(target, data)
    print(f"Imported {len(entries)} NEO actuator profiles; source data retained")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    migrate(parser.parse_args().source)
