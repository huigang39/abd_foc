import ast
import json
import os
from pathlib import Path
import sys
import textwrap


REPO_ROOT = Path(__file__).resolve().parents[2]

SKIP_TOP_DIRS = {
    ".git",
    "target",
    ".tools",
    "vendor",
    "dist",
    "node_modules",
}

SKIP_PROJECT_SUBDIRS = {
    "firmware",
    "build",
    "devices",
}

RUST_EXTS = {".rs"}
CPP_RAW_EXTS = {".cc", ".cpp", ".cxx", ".hpp", ".hh"}
C_STYLE_EXTS = {
    ".c",
    ".h",
    ".cc",
    ".cpp",
    ".cxx",
    ".hpp",
    ".hh",
    ".inc",
    ".ld",
    ".sct",
    ".s",
    ".java",
    ".go",
    ".cs",
    ".zig",
    ".kt",
    ".swift",
    ".css",
    ".scss",
    ".less",
}
JS_EXTS = {".js", ".mjs", ".cjs", ".ts", ".mts", ".cts", ".jsx", ".tsx"}
PY_EXTS = {".py", ".pyi"}
SH_EXTS = {".sh", ".bash", ".zsh"}
PS_EXTS = {".ps1", ".psm1", ".psd1"}
HTML_EXTS = {".html", ".htm"}
LUA_SQL_EXTS = {".lua", ".sql"}
ISS_EXTS = {".iss"}


def line_preview(text, line_no):
    lines = text.splitlines()
    if 1 <= line_no <= len(lines):
        snippet = lines[line_no - 1].strip()
        if len(snippet) > 100:
            return snippet[:97] + "..."
        return snippet
    return ""


def is_ident_char(ch):
    return ch.isalnum() or ch == "_"


def scan_rust(text):
    n = len(text)
    i = 0
    line = 1
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch in ("r", "b", "c") and (i == 0 or not is_ident_char(text[i - 1])):
            raw_start = -1
            if ch == "r":
                raw_start = i + 1
            elif i + 1 < n and text[i + 1] == "r":
                raw_start = i + 2
            if raw_start != -1:
                j = raw_start
                while j < n and text[j] == "#":
                    j += 1
                if j < n and text[j] == '"':
                    hashes = j - raw_start
                    closing = '"' + ("#" * hashes)
                    end = text.find(closing, j + 1)
                    if end == -1:
                        return None
                    line += text.count("\n", i, end + len(closing))
                    i = end + len(closing)
                    continue
        if ch == '"':
            i += 1
            while i < n:
                if text[i] == "\\":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if text[i] == "\n":
                    line += 1
                if text[i] == '"':
                    i += 1
                    break
                i += 1
            continue
        if ch == "'":
            if i + 1 < n and text[i + 1] == "\\":
                j = i + 2
                if j < n and text[j] != "\n":
                    j += 1
                    while j < n and text[j] not in ("'", "\n") and j - i <= 16:
                        j += 1
                    if j < n and text[j] == "'":
                        i = j + 1
                        continue
            elif i + 2 < n and text[i + 1] not in ("\n", "\r", "'") and text[i + 2] == "'":
                i += 3
                continue
            i += 1
            continue
        if ch == "/" and i + 1 < n and text[i + 1] in ("/", "*"):
            return (line, line_preview(text, line))
        i += 1
    return None


def scan_c_style(text, allow_cpp_raw=False):
    n = len(text)
    i = 0
    line = 1
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if allow_cpp_raw and ch == "R" and i + 1 < n and text[i + 1] == '"':
            if i == 0 or not is_ident_char(text[i - 1]) or text[max(0, i - 2):i] in ("u8", "L", "u", "U"):
                paren = text.find("(", i + 2)
                if paren != -1 and "\n" not in text[i + 2:paren] and paren - (i + 2) <= 16:
                    delim = text[i + 2:paren]
                    closing = ")" + delim + '"'
                    end = text.find(closing, paren + 1)
                    if end == -1:
                        return None
                    line += text.count("\n", i, end + len(closing))
                    i = end + len(closing)
                    continue
        if ch == '"':
            i += 1
            while i < n:
                if text[i] == "\\":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if text[i] == "\n":
                    line += 1
                if text[i] == '"':
                    i += 1
                    break
                i += 1
            continue
        if ch == "'" and not (i > 0 and text[i - 1].isdigit()):
            j = i + 1
            closed = False
            while j < n and text[j] != "\n":
                if text[j] == "\\":
                    j += 2
                    continue
                if text[j] == "'":
                    i = j + 1
                    closed = True
                    break
                j += 1
            if closed:
                continue
            i += 1
            continue
        if ch == "/" and i + 1 < n and text[i + 1] in ("/", "*"):
            return (line, line_preview(text, line))
        i += 1
    return None


def scan_js(text):
    n = len(text)
    i = 0
    line = 1
    template_braces = []
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch in ('"', "'"):
            quote = ch
            i += 1
            while i < n:
                if text[i] == "\\":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if text[i] == "\n":
                    line += 1
                if text[i] == quote:
                    i += 1
                    break
                i += 1
            continue
        if ch == "`":
            i += 1
            while i < n:
                if text[i] == "\\":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if text[i] == "\n":
                    line += 1
                if text[i] == "`":
                    i += 1
                    break
                if text[i] == "$" and i + 1 < n and text[i + 1] == "{":
                    template_braces.append(1)
                    i += 2
                    break
                i += 1
            continue
        if template_braces:
            if ch == "{":
                template_braces[-1] += 1
                i += 1
                continue
            if ch == "}":
                template_braces[-1] -= 1
                i += 1
                if template_braces[-1] == 0:
                    template_braces.pop()
                    while i < n:
                        if text[i] == "\\":
                            if i + 1 < n and text[i + 1] == "\n":
                                line += 1
                            i += 2
                            continue
                        if text[i] == "\n":
                            line += 1
                        if text[i] == "`":
                            i += 1
                            break
                        if text[i] == "$" and i + 1 < n and text[i + 1] == "{":
                            template_braces.append(1)
                            i += 2
                            break
                        i += 1
                continue
        if ch == "/" and i + 1 < n and text[i + 1] in ("/", "*"):
            return (line, line_preview(text, line))
        i += 1
    return None


def scan_python_docstrings(text, is_full_file):
    source = text if is_full_file else textwrap.dedent(text)
    try:
        tree = ast.parse(source)
    except SyntaxError:
        return None
    for node in ast.walk(tree):
        if isinstance(node, ast.Module) and not is_full_file:
            continue
        if isinstance(node, (ast.Module, ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            if node.body:
                first = node.body[0]
                if (
                    isinstance(first, ast.Expr)
                    and isinstance(first.value, ast.Constant)
                    and isinstance(first.value.value, str)
                ):
                    return (first.lineno, line_preview(text, first.lineno))
    return None


def scan_python(text, is_full_file):
    n = len(text)
    i = 0
    line = 1
    if text.startswith("#!/"):
        nl = text.find("\n")
        if nl == -1:
            return None
        i = nl + 1
        line = 2
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch in ('"', "'"):
            if text[i:i + 3] == ch * 3:
                triple = ch * 3
                i += 3
                while i < n:
                    if text[i] == "\\":
                        if i + 1 < n and text[i + 1] == "\n":
                            line += 1
                        i += 2
                        continue
                    if text[i:i + 3] == triple:
                        i += 3
                        break
                    if text[i] == "\n":
                        line += 1
                    i += 1
                continue
            quote = ch
            i += 1
            while i < n:
                if text[i] == "\\":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if text[i] == "\n":
                    line += 1
                    i += 1
                    break
                if text[i] == quote:
                    i += 1
                    break
                i += 1
            continue
        if ch == "#":
            return (line, line_preview(text, line))
        i += 1
    return scan_python_docstrings(text, is_full_file)


def scan_shell(text):
    n = len(text)
    i = 0
    line = 1
    if text.startswith("#!/"):
        nl = text.find("\n")
        if nl == -1:
            return None
        i = nl + 1
        line = 2
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch == "\\":
            if i + 1 < n and text[i + 1] == "\n":
                line += 1
            i += 2
            continue
        if ch == "'":
            i += 1
            while i < n and text[i] != "'":
                if text[i] == "\n":
                    line += 1
                i += 1
            if i < n:
                i += 1
            continue
        if ch == '"':
            i += 1
            while i < n:
                if text[i] == "\\":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if text[i] == "\n":
                    line += 1
                if text[i] == '"':
                    i += 1
                    break
                i += 1
            continue
        if ch == "#" and (i == 0 or text[i - 1] in " \t\r\n;&|()"):
            return (line, line_preview(text, line))
        i += 1
    return None


def scan_powershell(text):
    n = len(text)
    i = 0
    line = 1
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch == "@":
            if text[i:i + 3] in ("@'\n", '@"\n') or text[i:i + 4] in ("@'\r\n", '@"\r\n'):
                quote = text[i + 1]
                nl = text.find("\n", i)
                pos = nl + 1
                line += 1
                marker = quote + "@"
                while pos < n:
                    end_nl = text.find("\n", pos)
                    cur_line = text[pos:] if end_nl == -1 else text[pos:end_nl]
                    if cur_line.rstrip("\r") == marker:
                        i = n if end_nl == -1 else end_nl + 1
                        if end_nl != -1:
                            line += 1
                        break
                    if end_nl == -1:
                        return None
                    pos = end_nl + 1
                    line += 1
                continue
        if ch == "`":
            if i + 1 < n and text[i + 1] == "\n":
                line += 1
            i += 2
            continue
        if ch == "'":
            i += 1
            while i < n:
                if text[i] == "'":
                    if i + 1 < n and text[i + 1] == "'":
                        i += 2
                        continue
                    i += 1
                    break
                if text[i] == "\n":
                    line += 1
                i += 1
            continue
        if ch == '"':
            i += 1
            while i < n:
                if text[i] == "`":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if text[i] == '"':
                    i += 1
                    break
                if text[i] == "\n":
                    line += 1
                i += 1
            continue
        if ch == "<" and i + 1 < n and text[i + 1] == "#":
            return (line, line_preview(text, line))
        if ch == "#":
            return (line, line_preview(text, line))
        i += 1
    return None


def scan_html(text):
    idx = text.find("<!--")
    if idx != -1:
        line = text.count("\n", 0, idx) + 1
        return (line, line_preview(text, line))
    return None


def scan_lua_sql(text):
    n = len(text)
    i = 0
    line = 1
    while i < n:
        ch = text[i]
        if ch == "\n":
            line += 1
            i += 1
            continue
        if ch in ('"', "'"):
            quote = ch
            i += 1
            while i < n:
                if text[i] == "\\":
                    i += 2
                    continue
                if text[i] == "\n":
                    line += 1
                if text[i] == quote:
                    i += 1
                    break
                i += 1
            continue
        if ch == "-" and i + 1 < n and text[i + 1] == "-":
            return (line, line_preview(text, line))
        i += 1
    return None


def scan_iss(text):
    for idx, raw_line in enumerate(text.splitlines(), start=1):
        stripped = raw_line.lstrip()
        if stripped.startswith(";"):
            return (idx, stripped[:100])
    return None


def scan_code(ext, text, is_full_file):
    if not text:
        return None
    if ext in RUST_EXTS:
        return scan_rust(text)
    if ext in C_STYLE_EXTS:
        return scan_c_style(text, allow_cpp_raw=ext in CPP_RAW_EXTS)
    if ext in JS_EXTS:
        return scan_js(text)
    if ext in PY_EXTS:
        return scan_python(text, is_full_file)
    if ext in SH_EXTS:
        return scan_shell(text)
    if ext in PS_EXTS:
        return scan_powershell(text)
    if ext in HTML_EXTS:
        return scan_html(text)
    if ext in LUA_SQL_EXTS:
        return scan_lua_sql(text)
    if ext in ISS_EXTS:
        return scan_iss(text)
    return None


def resolve_repo_rel_path(raw_path, cwd):
    if not raw_path:
        return None
    p = Path(raw_path)
    if not p.is_absolute():
        base = Path(cwd) if cwd else REPO_ROOT
        p = base / p
    norm_repo = os.path.normcase(os.path.abspath(str(REPO_ROOT)))
    norm_target = os.path.normcase(os.path.abspath(str(p)))
    try:
        common = os.path.commonpath([norm_repo, norm_target])
    except ValueError:
        return None
    if common != norm_repo:
        return None
    rel = os.path.relpath(os.path.abspath(str(p)), os.path.abspath(str(REPO_ROOT)))
    return Path(rel)


def should_skip_rel_path(rel_path):
    parts = rel_path.parts
    if not parts:
        return True
    if parts[0] in SKIP_TOP_DIRS:
        return True
    if "__pycache__" in parts or "vendor" in parts:
        return True
    if len(parts) >= 3 and parts[0] == "projects" and parts[2] in SKIP_PROJECT_SUBDIRS:
        return True
    return False


def extract_snippets(tool_name, args):
    if tool_name == "write_file":
        content = args.get("Content")
        if isinstance(content, str):
            return [(content, not bool(args.get("Append", False)))]
        return []
    if tool_name == "write_to_file":
        content = args.get("CodeContent")
        if isinstance(content, str):
            return [(content, True)]
        return []
    if tool_name == "edit_file":
        edits = args.get("Edits")
        if isinstance(edits, list):
            result = []
            for item in edits:
                if isinstance(item, dict) and isinstance(item.get("Replacement"), str):
                    result.append((item["Replacement"], False))
            return result
        rep = args.get("Replacement")
        if isinstance(rep, str):
            return [(rep, False)]
        return []
    if tool_name == "replace_file_content":
        rep = args.get("ReplacementContent")
        if isinstance(rep, str):
            return [(rep, False)]
        return []
    if tool_name == "multi_replace_file_content":
        chunks = args.get("ReplacementChunks")
        if isinstance(chunks, list):
            result = []
            for item in chunks:
                if isinstance(item, dict) and isinstance(item.get("ReplacementContent"), str):
                    result.append((item["ReplacementContent"], False))
            return result
        return []
    return []


def main():
    raw = sys.stdin.read()
    if not raw.strip():
        print("{}")
        return
    try:
        payload = json.loads(raw)
    except json.JSONDecodeError:
        print("{}")
        return
    tool_call = payload.get("toolCall")
    if not isinstance(tool_call, dict):
        print("{}")
        return
    tool_name = tool_call.get("name", "")
    args = tool_call.get("args")
    if not isinstance(args, dict):
        print("{}")
        return
    raw_path = args.get("Path") or args.get("TargetFile") or ""
    rel_path = resolve_repo_rel_path(raw_path, payload.get("cwd"))
    if rel_path is None or should_skip_rel_path(rel_path):
        print("{}")
        return
    ext = rel_path.suffix.lower()
    for text, is_full_file in extract_snippets(tool_name, args):
        hit = scan_code(ext, text, is_full_file)
        if hit is not None:
            line_no, preview = hit
            reason = (
                f"Blocked by abd_foc zero-comment policy (AGENTS.md): "
                f"comment or docstring found in {rel_path.as_posix()} "
                f"(snippet line {line_no}: `{preview}`). "
                f"Remove all comments/docstrings and retry."
            )
            print(json.dumps({"decision": "deny", "reason": reason}, ensure_ascii=False))
            return
    print("{}")


if __name__ == "__main__":
    main()
