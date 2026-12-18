#!/usr/bin/env python3
"""Renders packaging/icon.svg into the icon files of the three systems (UI-14, D93).

    python3 packaging/icons/make-icons.py

Needs Inkscape 1.x on the PATH. Writes into packaging/icons/:
    otfft-bench-<size>.png  16 to 1024 pixels; the window uses the 256 one (bench-app/src/main.rs)
    otfft-bench.ico         Windows: the executable and the installer (PNG entries, 16 to 256)
    otfft-bench.icns        macOS: the app bundle (PNG entries, 16 to 1024)
The files are committed, so a build needs neither Inkscape nor this script. Run it after a change
to icon.svg. The SVG goes through stdin and stdout because a sandboxed Inkscape (snap) cannot read
every folder.
"""
import pathlib
import struct
import subprocess

HERE = pathlib.Path(__file__).resolve().parent
SVG = HERE.parent / "icon.svg"
SIZES = [16, 24, 32, 48, 64, 128, 256, 512, 1024]
ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
# icns types that hold a PNG of the given size
ICNS_TYPES = [(b"icp4", 16), (b"icp5", 32), (b"icp6", 64), (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024)]


def render(size: int) -> bytes:
    out = subprocess.run(
        ["inkscape", "--pipe", "--export-type=png", "--export-filename=-", f"--export-width={size}", f"--export-height={size}"],
        input=SVG.read_bytes(),
        capture_output=True,
        check=True,
    ).stdout
    if not out.startswith(b"\x89PNG"):
        raise SystemExit(f"Inkscape gave no PNG for {size} px")
    return out


def ico(pngs: dict) -> bytes:
    """ICONDIR, one ICONDIRENTRY per size, then the PNGs (Windows Vista and later read PNG entries)."""
    head = struct.pack("<HHH", 0, 1, len(ICO_SIZES))
    offset = 6 + 16 * len(ICO_SIZES)
    entries, data = b"", b""
    for s in ICO_SIZES:
        png = pngs[s]
        dim = 0 if s == 256 else s  # 0 means 256
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png), offset + len(data))
        data += png
    return head + entries + data


def icns(pngs: dict) -> bytes:
    body = b"".join(t + struct.pack(">I", 8 + len(pngs[s])) + pngs[s] for t, s in ICNS_TYPES)
    return b"icns" + struct.pack(">I", 8 + len(body)) + body


def main() -> None:
    pngs = {s: render(s) for s in SIZES}
    for s, png in pngs.items():
        (HERE / f"otfft-bench-{s}.png").write_bytes(png)
    (HERE / "otfft-bench.ico").write_bytes(ico(pngs))
    (HERE / "otfft-bench.icns").write_bytes(icns(pngs))
    print(f"wrote {len(pngs)} PNGs, otfft-bench.ico and otfft-bench.icns to {HERE}")


if __name__ == "__main__":
    main()
