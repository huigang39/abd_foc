import os
from pathlib import Path
import subprocess


def find_jlink(directory=None):
    powershell = Path(os.environ["SystemRoot"]) / "System32/WindowsPowerShell/v1.0/powershell.exe"
    resolver = Path(__file__).resolve().parents[1] / "windows/find_jlink.ps1"
    command = [powershell, "-NoProfile", "-NonInteractive", "-File", resolver, "-Utf8"]
    if directory:
        command.extend(("-JLinkDirectory", directory))
    result = subprocess.run(
        command, capture_output=True, encoding="utf-8", errors="replace", timeout=30,
        env={**os.environ, "PSModulePath": str(powershell.parent / "Modules")},
        creationflags=subprocess.CREATE_NO_WINDOW,
    )
    if result.returncode or not result.stdout.strip():
        raise RuntimeError(result.stderr.strip() or "J-Link installation not found")
    return Path(result.stdout.strip())
