"""B94: medians of ab.txt (round, build main|new|cpp, case, log2 N, probe output) and of pad.txt (round,
rust|cpp, log2 N, probe output: `main` with a work space of `scratch_len()` against the C++ library)."""
import re
import statistics as st
import sys

def ns(line):
    return float(re.search(r"([0-9.]+) ns/call", line).group(1))

d = {}
for line in open(sys.argv[1]):
    p = line.split()
    d.setdefault((p[2], p[1]), []).append(ns(line))
print("| case | main, ns | change, ns | C++, ns | change / main | main / C++ | change / C++ |")
print("|--|--:|--:|--:|--:|--:|--:|")
for case in ("complex14", "complex15", "complex16", "realfwd16", "realinv16"):
    m, n, c = (st.median(d[(case, b)]) for b in ("main", "new", "cpp"))
    print(f"| {case} | {m:.0f} | {n:.0f} | {c:.0f} | {n / m:.2f} | {m / c:.2f} | {n / c:.2f} |")
if len(sys.argv) > 2:
    e = {}
    for line in open(sys.argv[2]):
        p = line.split()
        e.setdefault((int(p[2]), p[1]), []).append(ns(line))
    print("\n| N | otfft-rs, ns | C++, ns | ratio |\n|--:|--:|--:|--:|")
    for k in sorted({k[0] for k in e}):
        r, c = st.median(e[(k, "rust")]), st.median(e[(k, "cpp")])
        print(f"| 2^{k} | {r:.1f} | {c:.1f} | {r / c:.2f} |")
