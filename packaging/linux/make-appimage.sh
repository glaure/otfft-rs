#!/usr/bin/env bash
# AppImage and tar.gz (UI-14): packaging/linux/make-appimage.sh <version> <arch: x86_64|aarch64>
# Needs a release build, THIRD-PARTY-LICENSES.txt in the repository root, and `curl` for appimagetool.
set -euo pipefail
version=$1; arch=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
name="otfft-bench-$version-linux-$arch"
dist="$root/dist"; stage="$dist/$name"
rm -rf "$stage" "$dist/AppDir"; mkdir -p "$stage" "$dist/AppDir/usr/bin"

install -m 755 "$root/target/release/otfft-bench" "$stage/"
cp "$root/LICENSE" "$root/THIRD-PARTY-LICENSES.txt" "$stage/"
tar -C "$dist" -czf "$dist/$name.tar.gz" "$name"

# AppDir
install -m 755 "$root/target/release/otfft-bench" "$dist/AppDir/usr/bin/"
cp "$root/packaging/linux/otfft-bench.desktop" "$dist/AppDir/"
cp "$root/packaging/icon.svg" "$dist/AppDir/otfft-bench.svg"
# the PNG at the top level, named after Icon= of the .desktop file, from which appimagetool makes .DirIcon
cp "$root/packaging/icons/otfft-bench-256.png" "$dist/AppDir/otfft-bench.png"
cp "$root/LICENSE" "$root/THIRD-PARTY-LICENSES.txt" "$dist/AppDir/"
cat > "$dist/AppDir/AppRun" <<'RUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/bin/otfft-bench" "$@"
RUN
chmod +x "$dist/AppDir/AppRun"

# the tool goes to target/, not dist/: everything in dist/ is a package that the release uploads
tool="$root/target/tools/appimagetool-$arch.AppImage"
if [ ! -x "$tool" ]; then
  mkdir -p "$(dirname "$tool")"
  curl -fsSL -o "$tool" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$arch.AppImage"
  chmod +x "$tool"
fi
# no FUSE on a CI runner: unpack and run
ARCH=$arch "$tool" --appimage-extract-and-run "$dist/AppDir" "$dist/$name.AppImage"
ls -l "$dist"
