#!/usr/bin/env bash
# One .dmg with a universal app (UI-14): packaging/macos/make-dmg.sh <version>
# Needs release builds for both targets: target/{x86_64,aarch64}-apple-darwin/release/otfft-bench,
# and THIRD-PARTY-LICENSES.txt in the repository root. Unsigned (D69).
set -euo pipefail
version=$1
root=$(cd "$(dirname "$0")/../.." && pwd)
name="otfft-bench-$version-macos-universal"
dist="$root/dist"; app="$dist/dmg/otfft-bench.app"
rm -rf "$dist/dmg"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

lipo -create -output "$app/Contents/MacOS/otfft-bench" \
  "$root/target/x86_64-apple-darwin/release/otfft-bench" \
  "$root/target/aarch64-apple-darwin/release/otfft-bench"
chmod +x "$app/Contents/MacOS/otfft-bench"
lipo -info "$app/Contents/MacOS/otfft-bench"
cp "$root/LICENSE" "$root/THIRD-PARTY-LICENSES.txt" "$app/Contents/Resources/"
cp "$root/packaging/icons/otfft-bench.icns" "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>otfft-bench</string>
  <key>CFBundleDisplayName</key><string>otfft-bench</string>
  <key>CFBundleIdentifier</key><string>org.otfft-rs.otfft-bench</string>
  <key>CFBundleExecutable</key><string>otfft-bench</string>
  <key>CFBundleIconFile</key><string>otfft-bench</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
cp "$root/LICENSE" "$root/THIRD-PARTY-LICENSES.txt" "$dist/dmg/"
ln -s /Applications "$dist/dmg/Applications"
hdiutil create -volname "otfft-bench $version" -srcfolder "$dist/dmg" -ov -format UDZO "$dist/$name.dmg"
ls -l "$dist"
