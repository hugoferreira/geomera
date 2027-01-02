#!/bin/bash
set -euo pipefail

if [[ "$(uname -s)" != Darwin ]]; then
    echo "The Geomera app bundle requires macOS." >&2
    exit 1
fi

cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
profile=debug
case "$#:${1:-}" in
    0:) ;;
    1:--release)
        profile=release
        ;;
    *)
        echo "Usage: $0 [--release]" >&2
        exit 2
        ;;
esac

package_id=$(cargo pkgid --locked -p geomera)
version="${package_id##*#}"
version="${version##*@}"
cargo build --locked --features editor --bin geomera-editor "$@"

output="$CARGO_TARGET_DIR/macos"
mkdir -p "$output"
staging=$(mktemp -d "$output/staging.XXXXXX")
trap 'rm -rf "$staging"' EXIT

bundle="$staging/Geomera.app"
resources="$bundle/Contents/Resources"
iconset="$staging/Geomera.iconset"
mkdir -p "$resources" "$bundle/Contents/MacOS" "$iconset"
cp -c "$CARGO_TARGET_DIR/$profile/geomera-editor" "$bundle/Contents/MacOS/geomera-editor"
cp LICENSE "$resources/LICENSE"

for size in 16 32 128 256 512; do
    doubled=$((size * 2))
    sips -z "$size" "$size" assets/geomera.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$doubled" "$doubled" assets/geomera.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$resources/Geomera.icns"

cat > "$bundle/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>dev.geomera.editor</string>
    <key>CFBundleExecutable</key>
    <string>geomera-editor</string>
    <key>CFBundleName</key>
    <string>Geomera</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleIconFile</key>
    <string>Geomera.icns</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
</dict>
</plist>
PLIST
plutil -lint -s "$bundle/Contents/Info.plist"
/usr/bin/ditto "$bundle" "$output/Geomera.app"
printf '%s\n' "$output/Geomera.app"
