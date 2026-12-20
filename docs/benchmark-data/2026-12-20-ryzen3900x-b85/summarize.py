"""B85. Usage: python -I summarize.py
(1) iso.txt: the stages alone, C++ (with and without FMA) and Rust before the change, three rounds.
(2) iso2.txt: the stages alone, C++ (FMA), Rust before and after the change, three rounds.
(3) ab5.txt: the whole Dif8 transform, main against the change, three rounds."""
import collections, re, statistics as st


def stages(path):
    d = collections.defaultdict(list)
    for line in open(path):
        r, b, pl, _, n, s, _, us = line.split()[:8]
        d[(pl, n + " " + s, b)].append(float(us))
    return d


def place(pl):
    doff, gap = pl.split('_')
    return f"page + {doff} B, gap {int(gap) * 16} B"


d = stages('iso.txt')
print("(1) µs, median of three rounds\n\n| placement | stage | C++ FMA | C++ no FMA | Rust | Rust / C++ FMA |\n|--|--|--:|--:|--:|--:|")
for pl in ["0_0", "16_32", "0_32", "2048_0"]:
    for stg in ["n=4096 s=8", "n=512 s=64", "n=64 s=512"]:
        c, c2, r = (st.median(d[(pl, stg, b)]) for b in ('cpp-fma', 'cpp-nofma', 'rust'))
        print(f"| {place(pl)} | {stg} | {c:.1f} | {c2:.1f} | {r:.1f} | {r / c:.2f} |")
d = stages('iso2.txt')
print("\n(2) µs, median of three rounds, ratio to C++\n\n| placement | stage | C++ | Rust before | Rust after |\n|--|--|--:|--:|--:|")
for pl in ["0_0", "16_32", "0_32"]:
    for stg in ["n=4096 s=8", "n=512 s=64", "n=64 s=512"]:
        c, r, n = (st.median(d[(pl, stg, b)]) for b in ('cpp', 'rust', 'rust-new'))
        print(f"| {place(pl)} | {stg} | {c:.1f} | {r:.1f} ({r / c:.2f}) | {n:.1f} ({n / c:.2f}) |")
d = collections.defaultdict(list)
for line in open('ab5.txt'):
    r, b, k, e, off, ns = re.match(r'(\d) (\w+) (\w+) 2\^(\d+) off (\d+): ([\d.]+)', line).groups()
    d[(int(e), int(off), b)].append(float(ns))
print("\n(3) Dif8, µs, main -> change (ratio)\n\n| work space | " + " | ".join(f"2^{e}" for e in range(10, 18)) + " |\n|--|" + "--|" * 8)
for off in [0, 512]:
    cells = []
    for e in range(10, 18):
        a, b = st.median(d[(e, off, 'main')]), st.median(d[(e, off, 'new')])
        cells.append(f"{a / 1000:.1f} -> {b / 1000:.1f} ({b / a:.2f})")
    print(f"| {'on the grid' if off == 0 else '+512 B'} | " + " | ".join(cells) + " |")
