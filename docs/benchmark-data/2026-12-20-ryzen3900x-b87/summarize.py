"""B87 (1): `RealFft::new(n).process_fwd` on main and the change, three rounds, ns, median. Usage: python -I summarize.py ab.txt"""
import collections, re, statistics as st, sys

d = collections.defaultdict(list)
for line in open(sys.argv[1]):
    r, b, e, ns = re.match(r'(\d) (\w+) rust real fwd 2\^(\d+): ([\d.]+)', line).groups()
    d[(int(e), b)].append(float(ns))
print("| N | main, ns | change, ns | change / main |\n|--:|--:|--:|--:|")
for e in sorted({k[0] for k in d}):
    a, b = st.median(d[(e, 'main')]), st.median(d[(e, 'new')])
    print(f"| 2^{e} | {a:.1f} | {b:.1f} | {b / a:.2f} |")
