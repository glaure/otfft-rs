"""B95: medians of the alternating runs in ab.txt (lines: round, build main|new, kernel argument, log2 N, probe output)."""
import re
import statistics as st
import sys

d = {}
for line in open(sys.argv[1]):
    p = line.split()
    d.setdefault((p[2], int(p[3]), p[1]), []).append(float(re.search(r"([0-9.]+) ns/call", line).group(1)))
for k in ("Dif8", "new"):
    print(f"\n{'`Dif8`' if k == 'Dif8' else 'the default plan (`new`)'}\n")
    print("| N | main, ns | change, ns | change / main |\n|--:|--:|--:|--:|")
    for e in sorted({key[1] for key in d if key[0] == k}):
        m, n = st.median(d[(k, e, "main")]), st.median(d[(k, e, "new")])
        print(f"| 2^{e} | {m:.1f} | {n:.1f} | {n / m:.2f} |")
