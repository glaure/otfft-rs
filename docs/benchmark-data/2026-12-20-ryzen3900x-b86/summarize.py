"""B86 (1): `new(n)` on main and the change, five rounds, µs; median (min..max). Usage: python -I summarize.py ab.txt"""
import collections, re, statistics as st, sys

d = collections.defaultdict(list)
for line in open(sys.argv[1]):
    r, b, k, e, off, ns = re.match(r'(\d) (\w+) (\w+) 2\^(\d+) off (\d+): ([\d.]+)', line).groups()
    d[(int(e), b)].append(float(ns))
print("| N | main, ns | change, ns | change / main |\n|--:|--|--|--:|")
for e in sorted({k[0] for k in d}):
    a, b = d[(e, 'main')], d[(e, 'new')]
    print(f"| 2^{e} | {st.median(a):.1f} ({min(a):.1f} to {max(a):.1f}) | {st.median(b):.1f} ({min(b):.1f} to {max(b):.1f}) | {st.median(b) / st.median(a):.2f} |")
