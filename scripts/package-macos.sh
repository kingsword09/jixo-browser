#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ $(uname -s) != Darwin ]]; then
    echo "This packaging target is macOS (x86_64 or arm64)." >&2
    exit 1
fi

host_arch=$(uname -m)
case "$host_arch" in
    x86_64)
        target=x86_64-apple-darwin
        archive_name='cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_macosx64_client.tar.xz'
        archive_sha256=09c9b8a5cd105b6f785e6d2b5a58833e2fd409715dd34a78b444ea381556fe07
        ;;
    arm64)
        target=aarch64-apple-darwin
        archive_name='cef_binary_156.0.35+gee5e2fa+chromium-156.0.8078.149_macosarm64_client.tar.xz'
        archive_sha256=7ee976bc6e961fc0123d065ba0dd62db8f617f79235040f866df1d68acd7974b
        ;;
    *)
        printf 'Unsupported macOS architecture: %s (expected x86_64 or arm64).
' "$host_arch" >&2
        exit 1
        ;;
esac

channel=$(python3 - <<'PYTHON'
import re
import tomllib

with open("rust-toolchain.toml", "rb") as manifest:
    channel = tomllib.load(manifest)["toolchain"]["channel"]
if not re.fullmatch(r"nightly-\d{4}-\d{2}-\d{2}", channel):
    raise SystemExit("Expected a dated nightly in rust-toolchain.toml")
print(channel)
PYTHON
)
toolchain="$channel-$target"
tool_bin="${RUSTUP_HOME:-$HOME/.rustup}/toolchains/$toolchain/bin"
if [[ -x "$tool_bin/cargo" && -x "$tool_bin/rustc" ]]; then
    export PATH="$tool_bin:$PATH"
elif command -v rustup >/dev/null 2>&1; then
    export RUSTUP_TOOLCHAIN="$toolchain"
    rustup show active-toolchain >/dev/null
    cargo_path=$(rustup which cargo)
    tool_bin=$(dirname "$cargo_path")
    export PATH="$tool_bin:$PATH"
else
    printf 'Missing %s. Install it with Rustup or set RUSTUP_HOME to its existing location.\n' "$toolchain" >&2
    exit 1
fi
printf 'Packaging with %s (%s)\n' "$toolchain" "$(cargo --version)" >&2

archive_stem=${archive_name%.tar.xz}
cache="$PWD/.cache/cef"
official="$cache/$archive_stem"
published="$PWD/dist/Jixo Browser.app"
mkdir -p "$cache" "$PWD/dist"

build_tmp=$(mktemp -d "$PWD/dist/.package.XXXXXX")
trap 'rm -rf "$build_tmp"' EXIT

if [[ ! -d "$official" ]]; then
    if [[ -n ${JIXO_CEF_ARCHIVE:-} ]]; then
        archive=$JIXO_CEF_ARCHIVE
    else
        archive="$build_tmp/$archive_name"
        curl --fail --show-error --silent --location --retry 3 \
            "https://cef-builds.spotifycdn.com/$archive_name" --output "$archive"
    fi
    actual=$(shasum -a 256 "$archive" | cut -d ' ' -f 1)
    if [[ "$actual" != "$archive_sha256" ]]; then
        echo "The official CEF archive checksum did not match." >&2
        exit 1
    fi
    tar -xJf "$archive" -C "$build_tmp"
    mv "$build_tmp/$archive_stem" "$official"
fi

frameworks="$official/Release/cefclient.app/Contents/Frameworks"
export JIXO_CEF_FRAMEWORKS="$frameworks"
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --locked --release --target "$target"
cargo_target=$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
binaries="$cargo_target/$target/release"

stage="$build_tmp/Jixo Browser.app"
mkdir -p "$stage/Contents/"{MacOS,Frameworks,Resources}
renderer="$stage/Contents/Frameworks/libjixo_renderer.dylib"
install -m 755 "$binaries/libjixo_browser.dylib" "$renderer"
install_name_tool -id @rpath/libjixo_renderer.dylib -change '@executable_path/../Frameworks/Chromium Embedded Framework.framework/Chromium Embedded Framework' '@loader_path/Chromium Embedded Framework.framework/Chromium Embedded Framework' "$renderer"
codesign --force --sign - "$renderer"
install -m 755 "$binaries/jixo-browser" "$stage/Contents/MacOS/Jixo Browser"
ditto "$frameworks/Chromium Embedded Framework.framework" "$stage/Contents/Frameworks/Chromium Embedded Framework.framework"
install -m 644 "$official/LICENSE.txt" "$stage/Contents/Resources/CEF-LICENSE.txt"
if [[ -f "$official/CREDITS.html" ]]; then
    install -m 644 "$official/CREDITS.html" "$stage/Contents/Resources/CEF-CREDITS.html"
fi

python3 - "$stage" "$binaries/jixo-cef-helper" <<'PY'
import pathlib
import plistlib
import shutil
import sys

stage = pathlib.Path(sys.argv[1])
executable = pathlib.Path(sys.argv[2])
contents = stage / "Contents"
frameworks = contents / "Frameworks"
product = "Jixo Browser"
bundle_id = "com.jixoai.browser"
common = {
    "CFBundlePackageType": "APPL",
    "CFBundleInfoDictionaryVersion": "6.0",
    "CFBundleVersion": "1",
    "CFBundleShortVersionString": "0.1.0",
    "CFBundleDevelopmentRegion": "en",
    "LSMinimumSystemVersion": "13.0",
    "NSSupportsAutomaticGraphicsSwitching": True,
    "LSEnvironment": {"MallocNanoZone": "0"},
}
host = common | {
    "CFBundleExecutable": product,
    "CFBundleName": product,
    "CFBundleIdentifier": bundle_id,
    "NSHighResolutionCapable": True,
    "NSPrincipalClass": "NSApplication",
}
(contents / "Info.plist").write_bytes(plistlib.dumps(host))
for role in ("", "Alerts", "GPU", "Renderer"):
    suffix = f" ({role})" if role else ""
    name = f"{product} Helper{suffix}"
    helper = frameworks / f"{name}.app" / "Contents"
    (helper / "MacOS").mkdir(parents=True)
    shutil.copy2(executable, helper / "MacOS" / name)
    metadata = common | {
        "CFBundleName": name,
        "CFBundleDisplayName": name,
        "CFBundleExecutable": name,
        "CFBundleIdentifier": f"{bundle_id}.helper" + (f".{role.lower()}" if role else ""),
        "LSUIElement": True,
        "LSFileQuarantineEnabled": True,
    }
    (helper / "Info.plist").write_bytes(plistlib.dumps(metadata))
PY

framework="$stage/Contents/Frameworks/Chromium Embedded Framework.framework"
for library in "$framework/Libraries/"*.dylib; do
    codesign --force --sign - "$library"
done
codesign --force --sign - "$framework"
for helper in "$stage/Contents/Frameworks/"*.app; do
    codesign --force --sign - "$helper"
done
codesign --force --sign - "$stage"
codesign --verify --deep --strict "$stage"
if [[ -d "$published" ]]; then
    mv "$published" "$build_tmp/previous.app"
fi
if ! mv "$stage" "$published"; then
    if [[ -d "$build_tmp/previous.app" ]]; then
        mv "$build_tmp/previous.app" "$published"
    fi
    exit 1
fi
printf '%s\n' "$published"
