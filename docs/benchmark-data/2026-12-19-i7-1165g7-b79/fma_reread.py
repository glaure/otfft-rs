"""B80: the six profiles of B79 read again for FMA.

Usage: python -I fma_reread.py DIR   (DIR holds r1-avx2.json ... r3-avx512.json)

Prints, per log2 N, the median over the six runs (otfft-rs, one thread) of:
  B79       time of the `avx2fma` default row (`ComplexFft::with_isa`, plain plan) / the `avx2` `new` row
            (the comparison of B79; from 2^19 `new` is the one-thread two-phase transform);
  Dif4, Dif8  time of the class with `avx2fma` / with `avx2` (`with_kernel_isa`, the same plan);
  best      the fastest class with `avx2fma` / the fastest class with `avx2`;
  new/Dif   the `avx2` `new` row / the `avx2` row of its default class (Dif4 up to 2^19, Dif8 above),
            min and max over the runs; from 2^10 (below, `new` has other classes and straight-line code).
Real: the class columns only (the profile has no `avx2fma` default row for the real transform).
"""
import json
import statistics as st
import sys
from pathlib import Path

RUNS = ["r1-avx2", "r1-avx512", "r2-avx2", "r2-avx512", "r3-avx2", "r3-avx512"]


def rows(data, kind):
    return {(m["length"], m["isa"], m["class"]): m["median_ns"] for m in data["measurements"]
            if m["kind"] == kind and m["library"] == "otfft-rs" and m["threads"] == 1}


def main(folder):
    data = [json.loads((Path(folder) / f"{r}.json").read_text()) for r in RUNS]
    fmt = lambda v: f"{st.median(v):5.2f}" if v else "    -"
    for kind in ["complex", "real"]:
        print(f"== {kind}")
        print("log2N   B79  Dif4  Dif8  best  new/Dif (min..max)")
        for lg in range(4, 23):
            n = 1 << lg
            cols = {"b79": [], "Dif4": [], "Dif8": [], "best": [], "new": []}
            for d in data:
                m = rows(d, kind)
                if (n, "avx2", "Dif4") not in m:
                    continue
                if (n, "avx2fma", None) in m and (n, "avx2", None) in m:
                    cols["b79"].append(m[(n, "avx2fma", None)] / m[(n, "avx2", None)])
                for k in ["Dif4", "Dif8"]:
                    cols[k].append(m[(n, "avx2fma", k)] / m[(n, "avx2", k)])
                a = [v for (l, i, c), v in m.items() if l == n and i == "avx2" and c]
                b = [v for (l, i, c), v in m.items() if l == n and i == "avx2fma" and c]
                cols["best"].append(min(b) / min(a))
                default = "Dif4" if lg <= 19 else "Dif8"
                if kind == "complex" and lg >= 10:
                    cols["new"].append(m[(n, "avx2", None)] / m[(n, "avx2", default)])
            if not cols["Dif4"]:
                continue
            spread = f"{min(cols['new']):.2f}..{max(cols['new']):.2f}" if cols["new"] else ""
            print(f"{lg:5} {fmt(cols['b79'])} {fmt(cols['Dif4'])} {fmt(cols['Dif8'])} {fmt(cols['best'])}  {spread}")


if __name__ == "__main__":
    main(sys.argv[1])
