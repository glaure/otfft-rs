"""B88: medians of the alternating A/B in ab.txt (lines: round, build, kind, log2 N, probe output)."""
import re
import statistics as st
import sys

d = {}
for line in open(sys.argv[1]):
    p = line.split()
    ns = float(re.search(r"([0-9.]+) ns/call", line).group(1))
    d.setdefault((p[2], int(p[3]), p[1]), []).append(ns)
for kind in ("complex", "real"):
    print(f"\n{kind}\n\n| N | main, us | change, us | change / main |\n|--:|--:|--:|--:|")
    for e in sorted({k[1] for k in d if k[0] == kind}):
        b, n = st.median(d[(kind, e, "base")]), st.median(d[(kind, e, "r2")])
        print(f"| 2^{e} | {b / 1000:.2f} | {n / 1000:.2f} | {n / b:.2f} |")
