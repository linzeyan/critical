#!/opt/homebrew/bin/bash
# Build target/release/Critical.app: one universal (arm64 + x86_64) binary in a bundle with
# packaging/macos/Info.plist and Critical.icns, versioned from Cargo.toml.
#
# Usage: make bundle   (or: bash scripts/bundle-macos.sh)
#   SIGN_IDENTITY="Developer ID Application: ..."  signs for distribution (hardened runtime,
#   secure timestamp), SIGN_KEYCHAIN picks the keychain that holds it. Without SIGN_IDENTITY
#   the bundle gets an ad-hoc signature: it runs on this Mac, Gatekeeper refuses it elsewhere.
# Needs: macOS with the Xcode command line tools, rustup. Bash 3.2 is enough (CI runs it).
set -u
cd "$(dirname "$0")/.."
fail() { echo "bundle-macos: $*" >&2; exit 1; }

targets="aarch64-apple-darwin x86_64-apple-darwin"
rustup target add $targets >/dev/null || fail "rustup target add $targets"
bins=""
for t in $targets; do
  cargo build --release --locked -p critical --target "$t" || fail "cargo build --target $t"
  bins="$bins target/$t/release/critical"
done
version=$(cargo metadata --no-deps --format-version 1 |
  python3 -I -c 'import json, sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "critical"))') ||
  fail "read the version from Cargo.toml"

APP=target/release/Critical.app
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" || fail "mkdir $APP"
lipo -create -output "$APP/Contents/MacOS/critical" $bins || fail "lipo"
/bin/cp -f packaging/macos/Info.plist "$APP/Contents/Info.plist" || fail "copy Info.plist"
/bin/cp -f packaging/macos/Critical.icns "$APP/Contents/Resources/Critical.icns" || fail "copy the icon"
plutil -insert CFBundleShortVersionString -string "$version" "$APP/Contents/Info.plist" || fail "plutil"
plutil -insert CFBundleVersion -string "$version" "$APP/Contents/Info.plist" || fail "plutil"

if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" \
    ${SIGN_KEYCHAIN:+--keychain "$SIGN_KEYCHAIN"} "$APP" || fail "codesign"
else
  codesign --force --sign - "$APP" || fail "codesign (ad-hoc)"
fi
codesign --verify --strict --verbose=2 "$APP" || fail "codesign --verify"
lipo -archs "$APP/Contents/MacOS/critical"
echo "$APP"
