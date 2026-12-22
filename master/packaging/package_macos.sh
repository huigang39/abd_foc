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
        arm64|aarch64) ARCH="arm64" ;;
        x86_64) ARCH="x64" ;;
        *)
            echo "Unsupported macOS architecture: $HOST_ARCH" >&2
            exit 1
            ;;
    esac
fi

case "$ARCH" in
    arm64) RUST_TARGET="aarch64-apple-darwin" ;;
    x64) RUST_TARGET="x86_64-apple-darwin" ;;
    *)
        echo "Unsupported --arch value: $ARCH (expected arm64 or x64)" >&2
        exit 1
        ;;
esac

TARGET_DIR="$REPO_ROOT/target/release-macos"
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
STAGE_DIR=$(mktemp -d "${TMPDIR:-/tmp}/abd-foc-macos.XXXXXX")
trap 'rm -rf "$STAGE_DIR"' EXIT

APP_DIR="$STAGE_DIR/ABD-FOC.app"
MACOS_DIR="$APP_DIR/Contents/MacOS"
RES_DIR="$APP_DIR/Contents/Resources"
mkdir -p "$MACOS_DIR" "$RES_DIR" "$OUT_DIR"

for bin in rtstudio rtcode rtlink rtscope; do
    cp "$BIN_DIR/$bin" "$MACOS_DIR/$bin"
    chmod 755 "$MACOS_DIR/$bin"
done

REPORTED_VER=$("$MACOS_DIR/rtstudio" --version --json | python3 -c 'import json, sys; print(json.load(sys.stdin)["version"])')
if [ "$REPORTED_VER" != "$VERSION" ]; then
    echo "Executable version mismatch: expected $VERSION, got $REPORTED_VER" >&2
    exit 1
fi

python3 - "$REPO_ROOT" "$RES_DIR" "$RUST_TARGET" <<'PY'
import json
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

repo = Path(sys.argv[1])
res_dir = Path(sys.argv[2])
rust_target = sys.argv[3]

for base in (repo / "master/m2_rtcode/catalog", repo / "master/shared/catalog"):
    for src in base.rglob("*.json"):
        rel = src.relative_to(base)
        dst = res_dir / "catalog" / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src, dst)
shutil.copy2(repo / "master/workbench/ui.json", res_dir / "catalog/ui.json")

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
notice_root = res_dir / "licenses"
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

(res_dir / "THIRD-PARTY-NOTICES.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
PY

if [ -n "$COMPONENTS_MANIFEST" ] && [ -f "$COMPONENTS_MANIFEST" ]; then
    mkdir -p "$RES_DIR/catalog"
    cp "$COMPONENTS_MANIFEST" "$RES_DIR/catalog/components.json"
fi

ICONSET="$STAGE_DIR/ABD-FOC.iconset"
mkdir -p "$ICONSET"
SRC_ICON="$REPO_ROOT/master/m1_rtstudio/assets/app_icon.png"
if [ "$CI_MODE" -eq 0 ] && [ -f "$REPO_ROOT/master/m1_rtstudio/assets/app_icon.svg" ] && command -v qlmanage >/dev/null 2>&1; then
    if qlmanage -t -s 1024 -o "$STAGE_DIR" "$REPO_ROOT/master/m1_rtstudio/assets/app_icon.svg" >/dev/null 2>&1 && [ -f "$STAGE_DIR/app_icon.svg.png" ]; then
        SRC_ICON="$STAGE_DIR/app_icon.svg.png"
    fi
fi
for sz in 16 32 128 256 512; do
    sips -z "$sz" "$sz" "$SRC_ICON" --out "$ICONSET/icon_${sz}x${sz}.png" >/dev/null
    sz2=$((sz * 2))
    sips -z "$sz2" "$sz2" "$SRC_ICON" --out "$ICONSET/icon_${sz}x${sz}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$RES_DIR/ABD-FOC.icns"

cat > "$APP_DIR/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleDisplayName</key>
    <string>ABD-FOC</string>
    <key>CFBundleExecutable</key>
    <string>rtstudio</string>
    <key>CFBundleIconFile</key>
    <string>ABD-FOC</string>
    <key>CFBundleIdentifier</key>
    <string>com.abd-foc.studio</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>ABD-FOC</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>LSMinimumSystemVersion</key>
    <string>13.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSSupportsAutomaticGraphicsSwitching</key>
    <true/>
</dict>
</plist>
EOF

printf 'APPL????' > "$APP_DIR/Contents/PkgInfo"

for bin in rtcode rtlink rtscope; do
    codesign --force --sign - "$MACOS_DIR/$bin"
done
codesign --force --sign - "$APP_DIR"
codesign --verify --deep --strict "$APP_DIR"

ZIP_NAME="ABD-FOC-${VERSION}-macos-${ARCH}.zip"
DMG_NAME="ABD-FOC-${VERSION}-macos-${ARCH}.dmg"
ZIP_PATH="$OUT_DIR/$ZIP_NAME"
DMG_PATH="$OUT_DIR/$DMG_NAME"
rm -f "$ZIP_PATH" "$DMG_PATH"

ditto -c -k --sequesterRsrc --keepParent "$APP_DIR" "$ZIP_PATH"

DMG_ROOT="$STAGE_DIR/dmg-root"
mkdir -p "$DMG_ROOT"
ditto "$APP_DIR" "$DMG_ROOT/ABD-FOC.app"
ln -s /Applications "$DMG_ROOT/Applications"
hdiutil create -volname "ABD-FOC ${VERSION}" -srcfolder "$DMG_ROOT" -ov -format UDZO "$DMG_PATH" >/dev/null

(
    cd "$OUT_DIR"
    shasum -a 256 "$DMG_NAME" "$ZIP_NAME" > "SHA256SUMS-macos-${ARCH}.txt"
)

echo "Built macOS artifacts in $OUT_DIR:"
ls -lh "$DMG_PATH" "$ZIP_PATH" "$OUT_DIR/SHA256SUMS-macos-${ARCH}.txt"
