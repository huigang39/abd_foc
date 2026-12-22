#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
cd "$REPO_ROOT"

VERSION=""
ARCH=""
SKIP_BUILD=0
SKIP_TESTS=0
CI_MODE=0
COMPONENTS_MANIFEST=""

while [ $# -gt 0 ]; do
    case "$1" in
        --version)
            VERSION="$2"
            shift 2
            ;;
        --arch)
            ARCH="$2"
            shift 2
            ;;
        --components-manifest)
            COMPONENTS_MANIFEST="$2"
            shift 2
            ;;
        --skip-build)
            SKIP_BUILD=1
            shift
            ;;
        --skip-tests)
            SKIP_TESTS=1
            shift
            ;;
        --ci)
            CI_MODE=1
            shift
            ;;
        *)
            echo "Unknown argument: $1" >&2
            exit 1
            ;;
    esac
done

if [ -z "$VERSION" ]; then
    VERSION=$(python3 -c '
import re
from pathlib import Path
text = Path("master/m1_rtstudio/Cargo.toml").read_text(encoding="utf-8")
try:
    import tomllib
    print(tomllib.loads(text)["package"]["version"])
except ModuleNotFoundError:
    match = re.search(r"^version\s*=\s*\"([^\"]+)\"", text, re.MULTILINE)
    if not match:
        raise SystemExit("Unable to parse version from master/m1_rtstudio/Cargo.toml")
    print(match.group(1))
')
fi

if [ -z "$ARCH" ]; then
    HOST_ARCH=$(uname -m)
    case "$HOST_ARCH" in
        x86_64|amd64) ARCH="x64" ;;
        aarch64|arm64) ARCH="arm64" ;;
        *)
            echo "Unsupported Linux architecture: $HOST_ARCH" >&2
            exit 1
            ;;
    esac
fi

case "$ARCH" in
    x64) RUST_TARGET="x86_64-unknown-linux-gnu" ;;
    arm64) RUST_TARGET="aarch64-unknown-linux-gnu" ;;
    *)
        echo "Unsupported --arch value: $ARCH (expected x64 or arm64)" >&2
        exit 1
        ;;
esac

TARGET_DIR="$REPO_ROOT/target/release-linux"
BIN_DIR="$TARGET_DIR/$RUST_TARGET/release"

if [ "$SKIP_BUILD" -eq 0 ]; then
    export RTSTUDIO_RELEASE_VERSION="$VERSION"
    export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix"$'\x1f'"$REPO_ROOT=."$'\x1f'"--remap-path-prefix"$'\x1f'"$HOME=/build/user"
    export CARGO_PROFILE_RELEASE_STRIP="debuginfo"
    export CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16"
    export CARGO_PROFILE_RELEASE_OPT_LEVEL="2"
    cargo build --locked --release --target "$RUST_TARGET" --target-dir "$TARGET_DIR" \
        -p rtstudio -p rtcode -p rtlink -p rtscope --bins
    unset RTSTUDIO_RELEASE_VERSION CARGO_ENCODED_RUSTFLAGS CARGO_PROFILE_RELEASE_STRIP CARGO_PROFILE_RELEASE_CODEGEN_UNITS CARGO_PROFILE_RELEASE_OPT_LEVEL
fi

if [ "$SKIP_TESTS" -eq 0 ]; then
    if [ "$CI_MODE" -eq 1 ]; then
        python3 "$REPO_ROOT/test/run.py" --ci --bin-dir "$BIN_DIR"
    else
        python3 "$REPO_ROOT/test/run.py" --bin-dir "$BIN_DIR"
    fi
fi

OUT_DIR="$REPO_ROOT/dist/ABD-FOC/v$VERSION"
STAGE_DIR=$(mktemp -d "${TMPDIR:-/tmp}/abd-foc-linux.XXXXXX")
trap 'rm -rf "$STAGE_DIR"' EXIT

PKG_NAME="ABD-FOC-${VERSION}-linux-${ARCH}"
PKG_DIR="$STAGE_DIR/$PKG_NAME"
mkdir -p "$PKG_DIR" "$OUT_DIR"

for bin in rtstudio rtcode rtlink rtscope; do
    cp "$BIN_DIR/$bin" "$PKG_DIR/$bin"
    chmod 755 "$PKG_DIR/$bin"
done

REPORTED_VER=$("$PKG_DIR/rtstudio" --version --json | python3 -c 'import json, sys; print(json.load(sys.stdin)["version"])')
if [ "$REPORTED_VER" != "$VERSION" ]; then
    echo "Executable version mismatch: expected $VERSION, got $REPORTED_VER" >&2
    exit 1
fi

python3 - "$REPO_ROOT" "$PKG_DIR" "$RUST_TARGET" <<'PY'
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path

repo = Path(sys.argv[1])
pkg_dir = Path(sys.argv[2])
rust_target = sys.argv[3]

for base in (repo / "master/m2_rtcode/catalog", repo / "master/shared/catalog"):
    for src in base.rglob("*.json"):
        rel = src.relative_to(base)
        dst = pkg_dir / "catalog" / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
shutil.copy2(repo / "master/workbench/ui.json", pkg_dir / "catalog/ui.json")

metadata = json.loads(
    subprocess.check_output(
        [
            "cargo",
            "metadata",
            "--offline",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            rust_target,
        ],
        cwd=repo,
    )
)
workspace_members = set(metadata["workspace_members"])
notice_root = pkg_dir / "licenses"
notice_root.mkdir(parents=True, exist_ok=True)
license_re = re.compile(r"^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT|OFL)([._-].*)?$", re.I)

lines = [
    "# Third-party notices",
    "",
    "Dependency metadata and license texts from this build, including build-time dependencies.",
    "",
]

for pkg in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
    if pkg["id"] in workspace_members:
        continue
    name = f'{pkg["name"]}-{pkg["version"]}'
    source = Path(pkg["manifest_path"]).parent
    texts = []
    if source.is_dir():
        for f in source.rglob("*"):
            if f.is_file() and license_re.match(f.name):
                texts.append(f)
    if pkg.get("license_file"):
        lf = source / pkg["license_file"]
        if lf.is_file() and lf not in texts:
            texts.append(lf)
    lines.append(f'- {name}: {pkg.get("license") or ""}')
    if pkg.get("repository"):
        lines.append(f'  {pkg["repository"]}')
    for f in sorted(set(texts)):
        rel = f.relative_to(source)
        dst = notice_root / name / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(f, dst)

lines.append("")
lines.append("SOEM: license and corresponding native library source are included in licenses/SOEM.")

lucide = repo / "master/m1_rtstudio/assets/icons/LICENSE"
if lucide.is_file():
    shutil.copy2(lucide, notice_root / "Lucide-LICENSE.txt")

soem_src = repo / "master/m3_rtlink/vendor/soem"
soem_dst = notice_root / "SOEM"
for f in soem_src.rglob("*"):
    if f.is_file() and f.suffix.lower() in (".c", ".h"):
        dst = soem_dst / f.relative_to(soem_src)
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(f, dst)
for extra in ("SOEM-LICENSE.txt", "GPL-2.0.txt"):
    p = repo / "master/packaging" / extra
    if p.is_file():
        shutil.copy2(p, soem_dst / extra)

sysroot = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
rust_notice = sysroot / "share/doc/rust/COPYRIGHT-library.html"
if rust_notice.is_file():
    shutil.copy2(rust_notice, notice_root / "Rust-standard-library.html")
    lines.append("Rust standard library: see licenses/Rust-standard-library.html.")

(pkg_dir / "THIRD-PARTY-NOTICES.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
PY

if [ -n "$COMPONENTS_MANIFEST" ] && [ -f "$COMPONENTS_MANIFEST" ]; then
    mkdir -p "$PKG_DIR/catalog"
    cp "$COMPONENTS_MANIFEST" "$PKG_DIR/catalog/components.json"
fi

if [ -f "$REPO_ROOT/master/m1_rtstudio/assets/app_icon.png" ]; then
    cp "$REPO_ROOT/master/m1_rtstudio/assets/app_icon.png" "$PKG_DIR/app_icon.png"
fi
if [ -f "$REPO_ROOT/master/m1_rtstudio/assets/app_icon.svg" ]; then
    cp "$REPO_ROOT/master/m1_rtstudio/assets/app_icon.svg" "$PKG_DIR/app_icon.svg"
fi

cat > "$PKG_DIR/install-desktop.sh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

APP_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
APPS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"
mkdir -p "$APPS_DIR" "$ICONS_DIR"

if [ -f "$APP_DIR/app_icon.png" ]; then
    cp "$APP_DIR/app_icon.png" "$ICONS_DIR/abd-foc.png"
fi

cat > "$APPS_DIR/abd-foc.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=ABD-FOC
Comment=Robotic Joint Actuator Workbench
Exec=${APP_DIR}/rtstudio %F
Icon=abd-foc
Terminal=false
Categories=Development;Engineering;
StartupWMClass=dev.rtstudio.app
DESKTOP

chmod 644 "$APPS_DIR/abd-foc.desktop"
echo "Installed desktop entry: $APPS_DIR/abd-foc.desktop"
EOF
chmod 755 "$PKG_DIR/install-desktop.sh"

TAR_NAME="${PKG_NAME}.tar.gz"
TAR_PATH="$OUT_DIR/$TAR_NAME"
rm -f "$TAR_PATH"

tar -C "$STAGE_DIR" -czf "$TAR_PATH" "$PKG_NAME"

(
    cd "$OUT_DIR"
    sha256sum "$TAR_NAME" > "SHA256SUMS-linux-${ARCH}.txt"
)

echo "Built Linux artifacts in $OUT_DIR:"
ls -lh "$TAR_PATH" "$OUT_DIR/SHA256SUMS-linux-${ARCH}.txt"
