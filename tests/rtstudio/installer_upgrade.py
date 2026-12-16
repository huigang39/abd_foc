"""Run the production source upgrade hook in a disposable, non-admin Inno Setup."""
import argparse
from pathlib import Path
import subprocess
import tempfile


def check_upgrade(compiler: str) -> None:
    packaging = Path(__file__).resolve().parents[2] / "scripts" / "packaging"
    with tempfile.TemporaryDirectory(prefix="abd-upgrade-") as directory:
        temp = Path(directory)
        (temp / "new.c").write_bytes(b"new")
        script = temp / "test.iss"
        # Run the same handler, with a controlled stop between backup and extraction.
        hooks = (packaging / "codebase_upgrade.iss").read_text(encoding="utf-8")
        hooks = hooks.replace("procedure CurStepChanged(", "procedure UpgradeStep(", 1)
        script.write_text(rf"""
[Setup]
AppName=ABD source upgrade test
AppVersion=1
PrivilegesRequired=lowest
DefaultDirName={temp}\test
UsePreviousAppDir=no
Uninstallable=no
CreateUninstallRegKey=no
CloseApplications=no
OutputDir={temp}
OutputBaseFilename=upgrade-test
[CustomMessages]
LibraryBackupFailed=Backup failed %1
LibraryRestoreFailed=Restore failed %1
[Files]
Source: "new.c"; DestDir: "{{app}}\codebase"; Flags: ignoreversion
[Code]
{hooks}

procedure CurStepChanged(Step: TSetupStep);
begin
  UpgradeStep(Step);
  if (Step = ssInstall) and (ExpandConstant('{{param:FAIL|0}}') = '1') then begin
    ForceDirectories(ExpandConstant('{{app}}\codebase'));
    SaveStringToFile(ExpandConstant('{{app}}\codebase\new.c'), 'partial', False);
    Abort;
  end;
end;
""", encoding="utf-8-sig")
        subprocess.run([compiler, "/Q", script], cwd=temp, timeout=60, check=True)
        for scenario in ("fresh", "upgrade", "interrupted"):
            target = temp / scenario
            tree = target / "codebase"
            if scenario != "fresh":
                tree.mkdir(parents=True)
                (tree / "library.json").write_bytes(b"{}")
                (tree / "old.c").write_bytes(b"local edits")
            fail = scenario == "interrupted"
            result = subprocess.run(
                [temp / "upgrade-test.exe", "/SP-", "/VERYSILENT", "/NORESTART",
                 "/SUPPRESSMSGBOXES", f"/DIR={target}", f"/FAIL={int(fail)}"],
                cwd=temp, timeout=60,
            )
            assert (result.returncode != 0) == fail, (scenario, result.returncode)
            backups = list(target.glob("codebase-backup-*"))
            if fail:
                assert (tree / "old.c").read_bytes() == b"local edits"
                assert not (tree / "new.c").exists()
                assert len(backups) == 1 and (backups[0] / "new.c").read_bytes() == b"partial"
            else:
                assert list(tree.iterdir()) == [tree / "new.c"]
                assert len(backups) == int(scenario == "upgrade")
                if backups:
                    assert (backups[0] / "old.c").read_bytes() == b"local edits"
            print("PASS", scenario)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--iscc", default="ISCC.exe")
    check_upgrade(parser.parse_args().iscc)
