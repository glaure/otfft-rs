"""B89: medians of the alternating A/B in ab.txt (lines: round, build, kind, log2 N, probe output)."""
import re
import statistics as st
import sys

d = {}
for line in open(sys.argv[1]):
    p = line.split()
    d.setdefault((int(p[3]), p[1]), []).append(float(re.search(r"([0-9.]+) ns/call", line).group(1)))
print("| N | main, ns | change, ns | change / main |\n|--:|--:|--:|--:|")
for e in sorted({k[0] for k in d}):
    b, n = st.median(d[(e, "main2")]), st.median(d[(e, "swap")])
    print(f"| 2^{e} | {b:.1f} | {n:.1f} | {n / b:.2f} |")
