"""B84: otfft-rs time of this sweep / that of B82's, one thread, median of the three rounds each.
Usage: python -I compare.py ../2026-12-20-ryzen3900x-b82/sweep.csv sweep.csv"""
import collections, csv, statistics, sys


def load(path):
    d = collections.defaultdict(list)
    for r in csv.DictReader(open(path)):
        if r['threads'] == '1':
            d[(r['kind'], r['dir'], int(r['n']))].append(float(r['rust_ns']))
    return d


a, b = load(sys.argv[1]), load(sys.argv[2])
lens = sorted({k[2] for k in a})
print("| transform | " + " | ".join(f"2^{n.bit_length() - 1}" for n in lens) + " |")
print("|--|" + "--:|" * len(lens))
for kind in ['complex', 'real']:
    for di in ['fwd', 'inv']:
        cells = [f"{statistics.median(b[(kind, di, n)]) / statistics.median(a[(kind, di, n)]):.2f}" for n in lens]
        print(f"| {kind} {di} | " + " | ".join(cells) + " |")
