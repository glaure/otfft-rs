"""B83: `main` against the branch, median of three rounds, in µs, and the ratio branch / main.
Usage: python -I summarize.py ab.txt"""
import collections, re, statistics, sys

d = collections.defaultdict(list)
for line in open(sys.argv[1]):
    r, b, k, e, off, ns = re.match(r'(\d) (\w+) (\w+) 2\^(\d+) off (\d+): ([\d.]+)', line).groups()
    d[(k, int(e), int(off), b)].append(float(ns))
print("| class | work space | " + " | ".join(f"2^{e}" for e in range(10, 18)) + " |")
print("|--|--|" + "--|" * 8)
for k in ['Dif4', 'Dif8', 'Dif16']:
    for off in [0, 512]:
        cells = []
        for e in range(10, 18):
            a, b = statistics.median(d[(k, e, off, 'main')]), statistics.median(d[(k, e, off, 'new')])
            cells.append(f"{a / 1000:.1f} -> {b / 1000:.1f} ({b / a:.2f})")
        where = "on the grid" if off == 0 else "+512 B"
        print(f"| `{k}` | {where} | " + " | ".join(cells) + " |")
