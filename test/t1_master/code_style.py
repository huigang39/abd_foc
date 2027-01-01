from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
from unittest import TestCase, main


ROOT = Path(__file__).resolve().parents[2]
SNAKE_RE = re.compile(r"^[a-z][a-z0-9]*(?:_[a-z0-9]+)*$")
CAMEL_IDENT_RE = re.compile(r"\b([a-z][a-z0-9]*[A-Z][a-zA-Z0-9_]*)\b")
FORBIDDEN_PREFIX_RE = re.compile(r"\b(_*[Aa][Bb][Dd]_[A-Za-z0-9_]*)\b")
ALLOWED_BRAND_TOKENS = {"abd_foc", "ABD_FOC"}
TYPEDEF_RE = re.compile(
    r"typedef\s+(?:struct|enum|union)[^;{]*\{[^}]*\}\s*([A-Za-z_][A-Za-z0-9_]*)\s*;",
    re.S,
)
EXTERNAL_C_CAMEL_SYMBOLS = {
    "aEepromData",
    "sCommonRegs",
    "sTimerxRegs",
    "deadTimeClocks",
    "deadTimeClocks_linecompl_out",
    "deadTimeClocksBuff",
    "deadTimeClocksBuff_linecompl_out",
    "pAPPL_EEPROM_Write",
    "pAPPL_EEPROM_Read",
    "nAlStatus",
    "nPdOutputSize",
    "nPdInputSize",
}
EXTERNAL_SERDE_SNAKE_STRUCTS = {
    ("master/shared/src/updates/versions.rs", "Asset"),
    ("master/shared/src/updates/versions.rs", "Listing"),
}
def iter_action_dispatch_files():
    for path, rel in iter_files(("master",), {".rs"}):
        parts = Path(rel).parts
        if Path(rel).name in ("actions.rs", "engine.rs") or "actions" in parts:
            yield path, rel


EXTERNAL_PROTOCOL_EXEMPT_FILES = {
    "master/m1_rtstudio/src/panels/assistant/mcp.rs",
    "master/m1_rtstudio/src/panels/assistant/antigravity.rs",
    "master/m1_rtstudio/protocols/src/ethernet/ota_http.rs",
}
FORBIDDEN_LOCAL_RPC_PATTERNS = (
    re.compile(r'"jsonrpc"'),
    re.compile(r"\bbin_rpc\b"),
    re.compile(r"\brpc_support\b"),
    re.compile(r"\bJsonRpcClient\b"),
    re.compile(r"\bTcpListener\b"),
    re.compile(r"\bTcpStream\b"),
)
FORBIDDEN_CJK_PUNCT_RE = re.compile(
    r"[\uff0c\u3002\u3001\uff1a\uff1b\uff01\uff1f\uff08\uff09\u3010\u3011"
    r"\u300a\u300b\u300c\u300d\u300e\u300f\u201c\u201d\u2018\u2019"
    r"\uff5e\uff0f\uff0b\u2026\u3000\uff0d\uff1d\uff5b\uff5d\uff3b\uff3d"
    r"\uff02\uff07\uff5c]"
)
ALLOWED_CJK_PUNCT_SUBSTRINGS = {
    "master/m1_rtstudio/src/panels/assistant/control/history.rs": (
        "trim_end_matches(['\u3002', '\uff01', '!'])",
    ),
    "master/m1_rtstudio/src/panels/assistant/slash.rs": (
        "strip_prefix(['/', '\uff0f'])",
        'matches_for("\uff0f',
    ),
}


def load_comment_checker():
    hook_path = ROOT / ".agents" / "hooks" / "check_no_comments.py"
    spec = importlib.util.spec_from_file_location("check_no_comments", hook_path)
    module = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    spec.loader.exec_module(module)
    return module


def iter_files(bases, exts):
    for base in bases:
        bp = ROOT / base
        if not bp.exists():
            continue
        for p in sorted(bp.rglob("*")):
            if not p.is_file():
                continue
            rel = p.relative_to(ROOT)
            if "vendor" in rel.parts or "__pycache__" in rel.parts or "target" in rel.parts:
                continue
            if p.suffix.lower() in exts:
                yield p, rel.as_posix()


class CodeStyleGate(TestCase):
    def test_source_filenames_are_snake_case(self):
        bad = []
        for _, rel in iter_files(("master", "test"), {".rs"}):
            stem = Path(rel).stem
            if not SNAKE_RE.match(stem):
                bad.append(rel)
        for _, rel in iter_files(("slave", "test/t2_slave", "master/m3_rtlink/native"), {".c", ".h", ".inc"}):
            stem = Path(rel).stem
            if not SNAKE_RE.match(stem):
                bad.append(rel)
        for _, rel in iter_files(("test", "master"), {".py"}):
            stem = Path(rel).stem
            if stem != "__init__" and not SNAKE_RE.match(stem):
                bad.append(rel)
        self.assertEqual(bad, [], f"Non-snake_case source filenames: {bad}")

    def test_rust_serde_attributes_and_allows(self):
        bad_allows = []
        bad_serde = []
        for path, rel in iter_files(("master",), {".rs"}):
            text = path.read_text(encoding="utf-8")
            for m in re.finditer(r"#!?\[allow\(([^)]+)\)\]", text):
                for item in m.group(1).split(","):
                    token = item.strip()
                    if any(k in token for k in ("non_snake_case", "non_camel_case_types", "non_upper_case_globals")):
                        bad_allows.append(f"{rel}: {token}")

            lines = text.splitlines()
            i = 0
            while i < len(lines):
                if "#[derive(" in lines[i]:
                    d_lines = []
                    k = i
                    while k < len(lines):
                        d_lines.append(lines[k].strip())
                        if "]" in lines[k]:
                            break
                        k += 1
                    derive_block = " ".join(d_lines)
                    if "Serialize" in derive_block or "Deserialize" in derive_block:
                        attrs = list(d_lines)
                        j = k + 1
                        while j < len(lines) and not re.search(r"\b(struct|enum)\s+([A-Za-z0-9_]+)", lines[j]):
                            attrs.append(lines[j].strip())
                            j += 1
                        if j < len(lines):
                            m = re.search(r"\b(struct|enum)\s+([A-Za-z0-9_]+)", lines[j])
                            kind, name = m.group(1), m.group(2)
                            decl_line = lines[j]
                            attr_str = " ".join(attrs)
                            if (
                                "transparent" not in attr_str
                                and not (kind == "enum" and "untagged" in attr_str)
                                and not (kind == "struct" and "(" in decl_line and "{" not in decl_line)
                            ):
                                if (rel, name) in EXTERNAL_SERDE_SNAKE_STRUCTS:
                                    expected = 'rename_all = "snake_case"'
                                elif kind == "struct":
                                    expected = 'rename_all = "camelCase"'
                                else:
                                    expected = 'rename_all = "snake_case"'
                                if expected not in attr_str:
                                    bad_serde.append(f"{rel}:{j + 1} {kind} {name} missing {expected}")
                                if kind == "enum" and "untagged" not in attr_str:
                                    depth = 0
                                    body_lines = []
                                    b = j
                                    while b < len(lines):
                                        body_lines.append(lines[b])
                                        depth += lines[b].count("{") - lines[b].count("}")
                                        if depth <= 0 and "{" in "".join(body_lines):
                                            break
                                        b += 1
                                    body = "\n".join(body_lines[1:-1]) if len(body_lines) > 2 else ""
                                    if "{" in body and 'rename_all_fields = "camelCase"' not in attr_str:
                                        bad_serde.append(
                                            f'{rel}:{j + 1} enum {name} missing rename_all_fields = "camelCase"'
                                        )
                            i = j
                i += 1
        self.assertEqual(bad_allows, [], f"Forbidden case-lint allows: {bad_allows}")
        self.assertEqual(bad_serde, [], f"Serde rename_all violations: {bad_serde}")

    def test_action_method_names_are_snake_case(self):
        bad = []
        for path, rel in iter_action_dispatch_files():
            text = path.read_text(encoding="utf-8")
            for m in re.finditer(r'"([a-z][a-z0-9_]*\.[a-zA-Z0-9_]+)"\s*(?:\|\s*"[^"]+"\s*)*=>', text):
                method = m.group(1)
                if any(c.isupper() for c in method):
                    bad.append(f"{rel}: {method}")
        self.assertEqual(bad, [], f"Non-snake_case action method names: {bad}")

    def test_no_local_rpc_in_master(self):
        bad = []
        scan_roots = (
            "master/shared",
            "master/m1_rtstudio",
            "master/m2_rtcode",
            "master/m3_rtlink",
            "master/m4_rtscope",
            "master/workbench",
            "test",
        )
        for path, rel in iter_files(scan_roots, {".rs", ".py", ".json"}):
            if rel in EXTERNAL_PROTOCOL_EXEMPT_FILES or rel == "test/t1_master/code_style.py":
                continue
            for idx, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                for pat in FORBIDDEN_LOCAL_RPC_PATTERNS:
                    m = pat.search(line)
                    if m is not None:
                        bad.append(f"{rel}:L{idx} forbidden local RPC token '{m.group(0)}'")
        self.assertEqual(bad, [], f"Local RPC violations ({len(bad)}): {bad[:20]}")

    def test_catalog_json_conventions(self):
        bad = []
        for p in sorted((ROOT / "master" / "shared" / "catalog" / "schemas").glob("*.json")):
            data = json.loads(p.read_text(encoding="utf-8"))

            def check_schema(obj):
                if isinstance(obj, dict):
                    if "properties" in obj and isinstance(obj["properties"], dict):
                        for pk in obj["properties"]:
                            if "_" in pk:
                                bad.append(f"{p.name}: property {pk}")
                    for v in obj.values():
                        check_schema(v)
                elif isinstance(obj, list):
                    for item in obj:
                        check_schema(item)

            check_schema(data)

        studio = json.loads((ROOT / "master" / "workbench" / "workbench.rtstudio.json").read_text(encoding="utf-8"))
        for k in studio.get("uiState", {}):
            if "_" in k:
                bad.append(f"workbench.rtstudio.json uiState: {k}")

        sdo = json.loads((ROOT / "master" / "shared" / "catalog" / "sdo.json").read_text(encoding="utf-8"))
        for section in sdo:
            for item in section.get("items", []):
                prof = item.get("profile")
                if prof:
                    leaf = prof.rsplit(".", 1)[-1]
                    if "_" in leaf:
                        bad.append(f"master/shared/catalog/sdo.json profile: {prof}")
        self.assertEqual(bad, [], f"Catalog JSON naming violations: {bad}")

    def test_c_codebase_naming_conventions(self):
        bad_typedefs = []
        bad_guards = []
        bad_camel = []
        for path, rel in iter_files(("slave",), {".h"}):
            text = path.read_text(encoding="utf-8")
            for m in TYPEDEF_RE.finditer(text):
                name = m.group(1)
                if name.endswith("_t") or "_" in name or not name[0].isupper():
                    bad_typedefs.append(f"{rel}: {name}")

        for path, rel in iter_files(("slave", "test/t2_slave", "master/m3_rtlink/native"), {".h"}):
            lines = [line.strip() for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
            expected = f"{path.stem.upper()}_H"
            if len(lines) < 2 or lines[0] != f"#ifndef {expected}" or lines[1] != f"#define {expected}":
                found = lines[:2]
                bad_guards.append(f"{rel}: expected {expected}, got {found}")

        for path, rel in iter_files(("slave", "test/t2_slave"), {".c", ".h", ".inc"}):
            text = path.read_text(encoding="utf-8")
            text = re.sub(r'"(?:\\.|[^"\\])*"', '""', text)
            text = re.sub(r"^\s*#include.*$", "", text, flags=re.M)
            for m in CAMEL_IDENT_RE.finditer(text):
                ident = m.group(1)
                if ident not in EXTERNAL_C_CAMEL_SYMBOLS:
                    bad_camel.append(f"{rel}: {ident}")

        self.assertEqual(bad_typedefs, [], f"Invalid C typedef names: {bad_typedefs}")
        self.assertEqual(bad_guards, [], f"Header guards must match filename (<NAME>_H): {bad_guards}")
        self.assertEqual(bad_camel, [], f"Self-written camelCase in C code: {bad_camel}")

    def test_no_brand_prefixed_identifiers(self):
        bad = []
        for path, rel in iter_files(("master", "slave", "test"), {".rs", ".c", ".h", ".inc", ".py"}):
            for idx, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                for m in FORBIDDEN_PREFIX_RE.finditer(line):
                    token = m.group(1)
                    if token not in ALLOWED_BRAND_TOKENS:
                        bad.append(f"{rel}:L{idx} {token}")
        self.assertEqual(bad, [], f"Forbidden brand-prefixed identifiers ({len(bad)}): {bad[:20]}")

    def test_zero_comments_in_code_files(self):
        checker = load_comment_checker()
        bad = []
        for path, rel in iter_files(("master", "slave", "test"), {".rs", ".c", ".h", ".inc", ".py"}):
            rel_path = Path(rel)
            if checker.should_skip_rel_path(rel_path):
                continue
            hit = checker.scan_code(rel_path.suffix.lower(), path.read_text(encoding="utf-8"), True)
            if hit is not None:
                bad.append(f"{rel}:L{hit[0]} {hit[1]}")
        self.assertEqual(bad, [], f"Code comment violations ({len(bad)}): {bad[:10]}")

    def test_ascii_punctuation_in_code_and_catalog(self):
        bad = []
        for path, rel in iter_files(
            ("master", "test"),
            {".rs", ".json", ".py", ".c", ".h", ".inc"},
        ):
            allowed_patterns = ALLOWED_CJK_PUNCT_SUBSTRINGS.get(rel, ())
            in_diag_allowed = False
            for idx, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if rel == "master/shared/src/diagnostics.rs":
                    if line.startswith("pub fn ascii_punctuation_block(") or line.startswith("#[cfg(test)]"):
                        in_diag_allowed = True
                    elif in_diag_allowed and line == "}":
                        in_diag_allowed = False
                        continue
                    if in_diag_allowed:
                        continue
                if any(pat in line for pat in allowed_patterns):
                    continue
                m = FORBIDDEN_CJK_PUNCT_RE.search(line)
                if m is not None:
                    bad.append(f"{rel}:L{idx} U+{ord(m.group(0)):04X} {line.strip()[:80]}")
        self.assertEqual(bad, [], f"Non-ASCII CJK punctuation violations ({len(bad)}): {bad[:20]}")

    def test_rust_formatting(self):
        cargo = shutil.which("cargo")
        self.assertIsNotNone(cargo, "cargo must be installed")
        proc = subprocess.run(
            [cargo, "fmt", "--all", "--", "--check"],
            cwd=ROOT,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        self.assertEqual(proc.returncode, 0, f"cargo fmt --all -- --check failed:\n{proc.stdout[:2000]}")

    def test_c_formatting(self):
        local_bin = ROOT / ".tools" / "clang-format" / "clang_format" / "data" / "bin"
        clang_format = shutil.which("clang-format", path=str(local_bin)) or shutil.which("clang-format")
        if clang_format is None:
            if os.environ.get("REQUIRE_CLANG_FORMAT") == "1":
                self.fail("clang-format is required when REQUIRE_CLANG_FORMAT=1")
            return
        style = str((ROOT / "slave" / ".clang-format").resolve())
        files = [str(p) for p, _ in iter_files(("slave", "test/t2_slave", "master/m3_rtlink/native"), {".c", ".h"})]
        failures = []
        for idx in range(0, len(files), 40):
            chunk = files[idx : idx + 40]
            proc = subprocess.run(
                [clang_format, f"--style=file:{style}", "--dry-run", "--Werror", *chunk],
                cwd=ROOT,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
                text=True,
                encoding="utf-8",
                errors="replace",
            )
            if proc.returncode != 0:
                failures.append(proc.stdout.strip()[:1000])
        self.assertEqual(failures, [], f"clang-format violations:\n" + "\n".join(failures[:5]))

    def test_shell_scripts_use_lf_line_endings(self):
        bad = []
        for path, rel in iter_files(("master/packaging",), {".sh"}):
            if b"\r\n" in path.read_bytes():
                bad.append(rel)
        self.assertEqual(bad, [], f"Shell scripts with CRLF line endings: {bad}")


if __name__ == "__main__":
    main()
