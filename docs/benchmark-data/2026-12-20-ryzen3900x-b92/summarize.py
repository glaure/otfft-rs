"""B92: medians of the alternating runs in ab.txt (lines: round, build main|new|cpp, log2 N, probe output)."""
import re
import statistics as st
import sys

d = {}
for line in open(sys.argv[1]):
    p = line.split()
    d.setdefault((int(p[2]), p[1]), []).append(float(re.search(r"([0-9.]+) ns/call", line).group(1)))
print("| N | main, ns | change, ns | C++, ns | change / main | main / C++ | change / C++ |")
print("|--:|--:|--:|--:|--:|--:|--:|")
for e in sorted({k[0] for k in d}):
    m, f, c = (st.median(d[(e, b)]) for b in ("main", "new", "cpp"))
    print(f"| 2^{e} | {m:.1f} | {f:.1f} | {c:.1f} | {f / m:.2f} | {m / c:.2f} | {f / c:.2f} |")
