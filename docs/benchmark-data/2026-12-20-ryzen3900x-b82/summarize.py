"""B82: otfft-rs time / C++ time per cell, median of the rounds; `*` where the rounds differ by more than 0.1.
Usage: python -I summarize.py sweep.csv"""
import collections, csv, statistics, sys

d = collections.defaultdict(list)
for r in csv.DictReader(open(sys.argv[1])):
    d[(r['kind'], r['dir'], int(r['threads']), int(r['n']))].append(float(r['rust_ns']) / float(r['cpp_ns']))
for t in sorted({k[2] for k in d}):
    lens = sorted({k[3] for k in d if k[2] == t})
    print(f"\nthreads {t}\n\n| transform | " + " | ".join(f"2^{n.bit_length() - 1}" for n in lens) + " |")
    print("|--|" + "--:|" * len(lens))
    for kind in ['complex', 'real']:
        for di in ['fwd', 'inv']:
            cells = []
            for n in lens:
                v = d[(kind, di, t, n)]
                cells.append(f"{statistics.median(v):.2f}" + ("*" if max(v) - min(v) > 0.1 else ""))
            print(f"| {kind} {di} | " + " | ".join(cells) + " |")
