#!/opt/homebrew/bin/bash
# Build target/release/Critical.app (egui) and target/release/Critical-gpui.app (gpui): one
# universal (arm64 + x86_64) binary each, in a bundle with packaging/macos/Info.plist and
# Critical.icns, versioned from Cargo.toml. One cargo call per target builds both binaries.
#
# Usage: make bundle   (or: bash scripts/bundle-macos.sh)
#   SIGN_IDENTITY="Developer ID Application: ..."  signs for distribution (hardened runtime,
#   secure timestamp), SIGN_KEYCHAIN picks the keychain that holds it. Without SIGN_IDENTITY
#   the bundles get an ad-hoc signature: they run on this Mac, Gatekeeper refuses them elsewhere.
# Needs: macOS with the Xcode command line tools, rustup with the toolchain pinned as LINT_RUST
#   in the Makefile (gpui needs it). Bash 3.2 is enough (CI runs it).
set -u
cd "$(dirname "$0")/.."
fail() { echo "bundle-macos: $*" >&2; exit 1; }

toolchain=$(sed -n 's/^LINT_RUST *:= *//p' Makefile)
[ -n "$toolchain" ] || fail "read LINT_RUST from the Makefile"
targets="aarch64-apple-darwin x86_64-apple-darwin"
rustup target add --toolchain "$toolchain" $targets >/dev/null || fail "rustup target add $targets"
for t in $targets; do
  cargo "+$toolchain" build --release --locked -p critical -p critical-gpui --target "$t" ||
    fail "cargo build --target $t"
done
version=$(cargo "+$toolchain" metadata --no-deps --format-version 1 |
  python3 -I -c 'import json, sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "critical"))') ||
  fail "read the version from Cargo.toml"

# bundle BIN APP_NAME BUNDLE_ID DISPLAY_NAME
bundle() {
  bin=$1 app=target/release/$2.app
  rm -rf "$app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" || fail "mkdir $app"
  lipo -create -output "$app/Contents/MacOS/$bin" \
    "target/aarch64-apple-darwin/release/$bin" "target/x86_64-apple-darwin/release/$bin" || fail "lipo $bin"
  plist=$app/Contents/Info.plist
  /bin/cp -f packaging/macos/Info.plist "$plist" || fail "copy Info.plist"
  /bin/cp -f packaging/macos/Critical.icns "$app/Contents/Resources/Critical.icns" || fail "copy the icon"
  plutil -replace CFBundleExecutable -string "$bin" "$plist" || fail "plutil"
  plutil -replace CFBundleIdentifier -string "$3" "$plist" || fail "plutil"
  plutil -replace CFBundleName -string "$4" "$plist" || fail "plutil"
  plutil -insert CFBundleShortVersionString -string "$version" "$plist" || fail "plutil"
  plutil -insert CFBundleVersion -string "$version" "$plist" || fail "plutil"
  if [ -n "${SIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" \
      ${SIGN_KEYCHAIN:+--keychain "$SIGN_KEYCHAIN"} "$app" || fail "codesign $app"
  else
    codesign --force --sign - "$app" || fail "codesign (ad-hoc) $app"
  fi
  codesign --verify --strict --verbose=2 "$app" || fail "codesign --verify $app"
  lipo -archs "$app/Contents/MacOS/$bin"
  echo "$app"
}

bundle critical Critical com.zeyanlin.critical Critical
bundle critical-gpui Critical-gpui com.zeyanlin.critical.gpui "Critical gpui"
