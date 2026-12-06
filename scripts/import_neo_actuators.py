





import argparse
import ast
import hashlib
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MOTOR = {
    "polePairs": "npp", "resistanceOhm": "rs", "inductanceDH": "ld",
    "inductanceQH": "lq", "fluxWb": "psi", "inertiaKgM2": "j",
    "ratedCurrentA": "cur_rated", "maxCurrentA": "cur_peak",
    "ratedTorqueNm": "tor_rated", "maxTorqueNm": "tor_peak",
    "warningTemperatureC": "warn_temp_max", "maxTemperatureC": "fault_temp_max",
}

def torque_tables(source):
    path = source / 'CM7/FocDriver/tools/params/param_list_factory_data.py'
    definitions = {node.targets[0].id: ast.literal_eval(node.value)
                   for node in ast.parse(path.read_text(encoding='utf-8')).body
                   if isinstance(node, ast.Assign) and isinstance(node.targets[0], ast.Name)}
    defaults = definitions['FIELDS']
    result = {}
    for name, preset in definitions['PRESETS']['sw'].items():
        def number(key):
            return float(preset.get(key, defaults[key]['value']))
        count = int(number('sw.ctrl.cur_tor_map.cnt'))
        if not count:
            continue
        rows = [{'currentA': number(f'sw.ctrl.cur_tor_map.data[{index}].cur'),
                 'torqueNm': number(f'sw.ctrl.cur_tor_map.data[{index}].tor')}
                for index in range(count)]
        if not 1 <= count <= 32 or any(not math.isfinite(value) for row in rows for value in row.values()):
            raise ValueError(f'{name}: invalid torque table')
        if any(a['currentA'] >= b['currentA'] or a['torqueNm'] >= b['torqueNm'] for a, b in zip(rows, rows[1:])):
            raise ValueError(f'{name}: non-monotonic torque table')
        result[name] = rows
    return result, {'path': path.relative_to(source).as_posix(),
                    'sha256': hashlib.sha256(path.read_bytes()).hexdigest(),
                    'axis': 'output', 'currentUnit': 'A', 'torqueUnit': 'N*m'}

def write(path, document):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

def migrate(source):
    curves, curve_source = torque_tables(source)
    catalog = json.loads((ROOT / "crates/rtcore/configuration/catalog.json").read_text(encoding="utf-8"))
    files = sorted((source / "CM7/FocDriver/config/actuators/NEO").glob("*.json"))
    if not files:
        raise ValueError("NEO profile directory is missing or empty")
    entries = []
    for path in files:
        original = path.read_bytes()
        document = json.loads(original.decode("utf-8-sig"))
        parameters = {row["path"]: row["value"] for row in document["parameters"]}
        def number(key):
            value = float(parameters[key])
            if not math.isfinite(value):
                raise ValueError(f"{path.name}: nonfinite {key}")
            return value if value != 0 else None
        asset = json.loads(json.dumps(catalog["equipment"]["actuatorTemplate"]))
        asset.update(id=path.stem.lower(), name=path.stem)
        for key, legacy in MOTOR.items():
            asset["motor"][key] = number("mech.motor." + legacy)
        asset["motor"]["polePairs"] = int(asset["motor"]["polePairs"])
        rated_speed = number("mech.motor.vel_rated")
        asset["motor"]["ratedSpeedRpm"] = rated_speed * 60 / math.tau if rated_speed is not None else None
        asset["motor"]["maxSpeedRpm"] = 10000
        asset["motor"]["ntcModel"] = parameters["mech.ntc.stator_uv"].removeprefix("NTC_")
        asset["reducer"]["ratio"] = number("mech.reducer.outshaft_ratio")
        asset["reducer"]["maxOutputTorqueNm"] = number("mech.reducer.tor_peak")
        asset["reducer"]["peakTorqueMargin"] = number("mech.reducer.tor_peak_margin")
        asset["torqueCalibration"] = curves.get(path.stem, [])
        asset["torqueCalibrationEnabled"] = bool(asset["torqueCalibration"])
        asset["sensors"] = {"torque": parameters["hw.tor_sensor.sensor.type"].removeprefix("MC_TOR_SENSOR_")}
        relative = path.relative_to(source).as_posix()
        asset["source"] = {"project": "neofsa", "path": relative, "sha256": hashlib.sha256(original).hexdigest()}
        if asset['torqueCalibration']:
            asset['source']['torqueCalibration'] = curve_source
        write(ROOT / "crates/rtcore/configuration/actuators" / (path.stem.lower() + ".json"),
              {"schemaVersion": 1, "kind": "actuator", "asset": asset})


        archive = ROOT / "project/neo_import/source" / path.name
        archive.parent.mkdir(parents=True, exist_ok=True)
        archive.write_bytes(original)
        entries.append({"name": path.stem, "source": asset["source"],
                        "missingMotorFields": [key for key in MOTOR if asset["motor"][key] is None],
                        "torqueSensor": asset["sensors"]["torque"], "measuredTorqueTable": bool(asset['torqueCalibration'])})
    write(ROOT / "project/neo_import/manifest.json", {"schemaVersion": 1, "profiles": entries})
    print(f"Imported {len(entries)} NEO actuator profiles; source data retained")

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    migrate(parser.parse_args().source)
