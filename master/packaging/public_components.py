import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
CACHE = ROOT / "target" / "public-components"
LIBRARY = "0.0.2"
LIBRARY_SHA256 = "dcf776dfb31da4308630cfafb7f260bcfbfc4b42702ca6b5cd1f325836ae6c3e"
UPSTREAM = {
    "stm": ("STMicroelectronics/STM32CubeH7", "4a358b8aad71369e1af744ad54e28235c578882f"),
    "cmsis": ("STMicroelectronics/cmsis_device_h7", "277b283ad9ab79ea85ee42920e371b019d7defb0"),
    "hal": ("STMicroelectronics/stm32h7xx_hal_driver", "65e5c7e40456f4d76d79f972738a16cb3a17762c"),
    "hpm": ("hpmicro/hpm_sdk", "ccc5ec467a047f3ea85cd2fa4565e91db7135a38"),
}
ST = [
    ("stm", "", ("Drivers/CMSIS/Include/", "Drivers/CMSIS/Core/", "Drivers/CMSIS/LICENSE.txt", "package.xml", "LICENSE.md")),
    ("cmsis", "Drivers/CMSIS/Device/ST/STM32H7xx/", ("Include/", "Source/", "LICENSE.md")),
    ("hal", "Drivers/STM32H7xx_HAL_Driver/", ("Inc/", "Src/", "LICENSE.md")),
]
HPM = [("hpm", "", ("soc/HPM5E00/", "drivers/", "arch/", "VERSION", "LICENSE"))]


def vendor_files(folder, packages):
    for key, prefix, include in packages:
        repo, revision = UPSTREAM[key]
        cache = CACHE / (key + ".json")
        if not cache.exists():
            cache.write_bytes(subprocess.check_output(["gh", "api", f"repos/{repo}/git/trees/{revision}?recursive=1"]))
        tree = json.loads(cache.read_bytes())
        if tree["sha"] != revision or tree["truncated"]:
            raise ValueError(f"Bad upstream tree for {repo}")
        for blob in tree["tree"]:
            name = blob["path"]
            if blob["type"] != "blob" or not name.startswith(include):
                continue
            path = ROOT / ".tools" / folder / prefix / name
            if not path.is_file():
                path = CACHE / blob["sha"]
                if not path.is_file():
                    url = f"https://raw.githubusercontent.com/{repo}/{revision}/{name}"
                    curl_bin = "curl.exe" if os.name == "nt" else "curl"
                    subprocess.run([curl_bin, "-q", "-fsSL", "--retry", "3", "--proto", "=https",
                                    "--max-time", "60", "-o", path, url], check=True)
            data = path.read_bytes()
            if len(data) != blob["size"]:
                data = data.replace(b"\r\n", b"\n")
            digest = hashlib.sha1(b"blob %d\0" % len(data) + data).hexdigest()
            if digest != blob["sha"]:
                raise ValueError(f"Does not match upstream {repo} {name}")
            yield prefix + name, data


def public_files():
    root = (ROOT / "slave").resolve()
    manifest = json.loads((root / "library.json").read_bytes())
    if manifest["version"] != LIBRARY:
        raise ValueError("Unexpected library version")
    files = {".clang-format", "library.json"}
    for item in manifest["files"]:
        name = item["path"]
        if not name.startswith(("s1_boot/", "s2_hardware/", "s3_algorithms/", "s4_application/")) or Path(name).suffix not in {
            ".c", ".h", ".inc", ".ld", ".sct"
        } or name in files:
            raise ValueError(f"Unexpected source path {name}")
        files.add(name)
    digest = hashlib.sha256()
    for name in sorted(files):
        path = root / name
        if path.resolve().relative_to(root).as_posix() != name:
            raise ValueError(f"Invalid source path {name}")
        data = path.read_bytes().replace(b"\r\n", b"\n")
        digest.update(name.encode() + b"\0" + hashlib.sha256(data).digest())
        yield name, data
    if LIBRARY_SHA256 and digest.hexdigest() != LIBRARY_SHA256:
        raise ValueError(f"Firmware has changed since review ({digest.hexdigest()})")


def component_archive(out, publisher, component, files):
    with tempfile.TemporaryDirectory(dir=out) as staging:
        archive = Path(staging) / f"{component}.zip"
        with zipfile.ZipFile(archive, "w") as z:
            for filename, data in sorted(files):
                entry = zipfile.ZipInfo(filename)
                entry.create_system = 3
                entry.external_attr = 0o100644 << 16
                z.writestr(entry, data, zipfile.ZIP_DEFLATED, compresslevel=9)
            if len(z.filelist) < 100 or (component != "codebase" and not any(n.startswith("LICENSE") for n in z.namelist())):
                raise ValueError(f"Incomplete vendor package {component}")
        if component == "codebase":
            name, release = "Codebase", LIBRARY
        else:
            name = f"SDK-{component}"
            release = subprocess.check_output([publisher, "sdk-version", component, archive], text=True).strip()
        path = archive.replace(out / f"ABD-FOC-{name}-{release.replace('+', '-')}.zip")
        print(path.name, len(z.filelist), path.stat().st_size)
        return path, release


def package(version, out, publisher, secret):
    CACHE.mkdir(exist_ok=True, parents=True)
    out.mkdir(exist_ok=True, parents=True)
    assets = {}
    for component, files in (
        ("codebase", public_files()),
        ("stm32h7", vendor_files("stm32h7-sdk", ST)),
        ("hpm5e", vendor_files("hpm-sdk", HPM)),
    ):
        path, release = component_archive(out, publisher, component, files)
        assets[component] = dict(version=release, size=path.stat().st_size,
                                 sha256=hashlib.sha256(path.read_bytes()).hexdigest(),
                                 url=f"https://github.com/huigang39/ABD-FOC-Releases/releases/download/v{version}/{path.name}")
    manifest = CACHE / "components-unsigned.json"
    manifest.write_text(json.dumps(dict(schemaVersion=1, components=assets), sort_keys=True), encoding="utf-8")
    subprocess.run([publisher, "sign-components", manifest, out / "components.json", secret], check=True)


def stage_catalog(repo, dst_root):
    for base in (repo / "master/m2_rtcode/catalog", repo / "master/shared/catalog"):
        for src in base.rglob("*.json"):
            rel = src.relative_to(base)
            dst = dst_root / "catalog" / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
    shutil.copy2(repo / "master/workbench/ui.json", dst_root / "catalog/ui.json")
    for proj_dir in sorted((repo / "projects").iterdir()):
        if not proj_dir.is_dir():
            continue
        src = proj_dir / f"{proj_dir.name}.rtcode.json"
        if src.is_file():
            dst = dst_root / "catalog/projects" / proj_dir.name / src.name
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--stage-catalog":
        stage_catalog(Path(sys.argv[2]), Path(sys.argv[3]))
    else:
        parser = argparse.ArgumentParser()
        parser.add_argument("version")
        for arg in ("out", "publisher", "secret"):
            parser.add_argument(arg, type=Path)
        package(**vars(parser.parse_args()))
