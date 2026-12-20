"""B91: medians of the alternating runs in ab.txt (lines: round, build main|fin|cpp, inverse 0|1, log2 N, probe output)."""
import re
import statistics as st
import sys

d = {}
for line in open(sys.argv[1]):
    p = line.split()
    d.setdefault((p[2], int(p[3]), p[1]), []).append(float(re.search(r"([0-9.]+) ns/call", line).group(1)))
for inv in ("0", "1"):
    print(f"\n{'inverse' if inv == '1' else 'forward'}\n")
    print("| N | main, ns | change, ns | C++, ns | change / main | main / C++ | change / C++ |")
    print("|--:|--:|--:|--:|--:|--:|--:|")
    for e in sorted({k[1] for k in d}):
        m, f, c = (st.median(d[(inv, e, b)]) for b in ("main", "fin", "cpp"))
        print(f"| 2^{e} | {m:.1f} | {f:.1f} | {c:.1f} | {f / m:.2f} | {m / c:.2f} | {f / c:.2f} |")
