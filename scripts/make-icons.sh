#!/opt/homebrew/bin/bash
# Regenerate every platform icon from the two drawings:
#   packaging/icon.svg               1024 macOS-grid icon (128 px and up)
#   crates/app/assets/favicon.svg    simplified truss for 64 px and below, and the web tab
# Outputs, all committed so builds and CI need none of these tools:
#   packaging/macos/Critical.icns          app bundle
#   packaging/windows/critical.ico         exe resource (crates/app/build.rs)
#   crates/app/assets/icon.png             window icon on Windows and Linux, AppImage icon
#   crates/app/assets/icon-mac.png         dock icon when the app runs (eframe replaces the bundle's)
#   crates/app/assets/apple-touch-icon.png iOS home screen
#
# Usage: make icons   (or: /opt/homebrew/bin/bash scripts/make-icons.sh)
# Needs: rsvg-convert (brew librsvg), iconutil (macOS), python3.
set -u
cd "$(dirname "$0")/.."
BIG=packaging/icon.svg
SMALL=crates/app/assets/favicon.svg
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
fail=0
run() { "$@" || { echo "make-icons: failed: $*" >&2; fail=1; }; }

# Windows, Linux and iOS draw icons edge to edge: the plate alone, no macOS margin.
sed 's/viewBox="0 0 1024 1024"/viewBox="100 100 824 824"/' "$BIG" >"$TMP/bleed.svg"
# macOS small sizes keep the grid's margin so they match their neighbours in Finder.
sed 's/viewBox="0 0 64 64"/viewBox="-7.8 -7.8 79.6 79.6"/' "$SMALL" >"$TMP/small-mac.svg"

png() { run rsvg-convert -w "$2" -h "$2" "$1" -o "$3"; }

ICONSET="$TMP/Critical.iconset"
mkdir "$ICONSET"
png "$TMP/small-mac.svg" 16 "$ICONSET/icon_16x16.png"
png "$TMP/small-mac.svg" 32 "$ICONSET/icon_16x16@2x.png"
png "$TMP/small-mac.svg" 32 "$ICONSET/icon_32x32.png"
png "$TMP/small-mac.svg" 64 "$ICONSET/icon_32x32@2x.png"
for size in 128 256 512; do
  png "$BIG" $size "$ICONSET/icon_${size}x${size}.png"
  png "$BIG" $((size * 2)) "$ICONSET/icon_${size}x${size}@2x.png"
done
run iconutil -c icns "$ICONSET" -o packaging/macos/Critical.icns

PNGS=()
for size in 16 20 24 32 40 48 64; do
  png "$SMALL" $size "$TMP/win-$size.png"
  PNGS+=("$TMP/win-$size.png")
done
png "$TMP/bleed.svg" 256 "$TMP/win-256.png"
PNGS+=("$TMP/win-256.png")
# PNG entries (Windows Vista and later) keep the file small; BMP entries are ~15x larger.
run python3 -I - packaging/windows/critical.ico "${PNGS[@]}" <<'PY'
import struct, sys
out, pngs = sys.argv[1], [open(p, "rb").read() for p in sys.argv[2:]]
offset = 6 + 16 * len(pngs)
header = struct.pack("<HHH", 0, 1, len(pngs))
for data in pngs:
    w, h = struct.unpack(">II", data[16:24])
    header += struct.pack("<BBBBHHII", w % 256, h % 256, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
open(out, "wb").write(header + b"".join(pngs))
PY

png "$TMP/bleed.svg" 256 crates/app/assets/icon.png
png "$BIG" 512 crates/app/assets/icon-mac.png
run rsvg-convert -w 180 -h 180 -b '#e6efe1' "$TMP/bleed.svg" -o crates/app/assets/apple-touch-icon.png

/bin/ls -l packaging/macos/Critical.icns packaging/windows/critical.ico crates/app/assets/*.png
exit $fail
