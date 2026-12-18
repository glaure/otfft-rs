#!/usr/bin/env bash
# .deb (UI-14, D94): packaging/linux/make-deb.sh <version> <arch: x86_64|aarch64>
# Needs a release build (target/release/otfft-bench), THIRD-PARTY-LICENSES.txt in the repository root,
# dpkg-deb and dpkg-shlibdeps (package dpkg-dev). Installs the app, its .desktop file and its icon in
# the places a desktop reads them, so GNOME on Wayland shows the icon (it takes it from the .desktop file).
set -euo pipefail
version=$1; arch=$2
case "$arch" in
  x86_64) debarch=amd64 ;;
  aarch64) debarch=arm64 ;;
  *) echo "unknown architecture $arch" >&2; exit 2 ;;
esac
root=$(cd "$(dirname "$0")/../.." && pwd)
name="otfft-bench-$version-linux-$arch"
dist="$root/dist"; pkg="$dist/deb"
rm -rf "$pkg"; mkdir -p "$pkg/DEBIAN"; chmod 755 "$pkg" "$pkg/DEBIAN"

# stripped, as Debian packages are: the symbols are most of the size
install -D -s -m 755 "$root/target/release/otfft-bench" "$pkg/usr/bin/otfft-bench"
install -D -m 644 "$root/packaging/linux/otfft-bench.desktop" "$pkg/usr/share/applications/otfft-bench.desktop"
install -D -m 644 "$root/packaging/icon.svg" "$pkg/usr/share/icons/hicolor/scalable/apps/otfft-bench.svg"
for s in 16 24 32 48 64 128 256 512; do
  install -D -m 644 "$root/packaging/icons/otfft-bench-$s.png" "$pkg/usr/share/icons/hicolor/${s}x${s}/apps/otfft-bench.png"
done
install -D -m 644 "$root/LICENSE" "$pkg/usr/share/doc/otfft-bench/copyright"
install -D -m 644 "$root/THIRD-PARTY-LICENSES.txt" "$pkg/usr/share/doc/otfft-bench/THIRD-PARTY-LICENSES.txt"

# libraries the binary links (libc, libgcc, libm), from the package database of the build machine
work=$(mktemp -d); trap 'rm -rf "$work"' EXIT
mkdir "$work/debian"; echo "Source: otfft-bench" > "$work/debian/control"
linked=$(cd "$work" && dpkg-shlibdeps -O -e "$pkg/usr/bin/otfft-bench" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
# the window loads its graphics libraries at run time (winit, glutin), so no tool finds them: named here
depends="$linked, libegl1, libgl1, libxkbcommon0"
recommends="libwayland-client0, libwayland-egl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libxkbcommon-x11-0"

cat > "$pkg/DEBIAN/control" <<CONTROL
Package: otfft-bench
Version: $version
Architecture: $debarch
Maintainer: otfft-rs <https://github.com/glaure/otfft-rs>
Installed-Size: $(du -sk --exclude=DEBIAN "$pkg" | cut -f1)
Depends: $depends
Recommends: $recommends
Suggests: libfftw3-double3
Section: science
Priority: optional
Description: benchmark of the otfft-rs FFT library on this machine
 Times the otfft-rs fast Fourier transforms on this machine, optionally next
 to RustFFT, the C++ OTFFT and FFTW, shows the results as a table and a chart,
 and writes a profile file that can be sent to the otfft-rs maintainers.
CONTROL

dpkg-deb --root-owner-group --build "$pkg" "$dist/$name.deb"
dpkg-deb --info "$dist/$name.deb"
