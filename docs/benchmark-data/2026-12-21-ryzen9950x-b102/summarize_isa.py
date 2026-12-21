import csv, sys, statistics as st
from collections import defaultdict
d = defaultdict(list)
for f in sys.argv[1:]:
    for r in csv.DictReader(open(f)):
        d[(int(r['log2n']), r['class'], r['isa'])].append(float(r['ns']))
logs = sorted({k[0] for k in d}); classes = []
for k in d:
    if k[1] not in classes: classes.append(k[1])
isas = sorted({k[2] for k in d})
base, other = 'Avx2', [i for i in isas if i != 'Avx2']
print('log2n', *[f'{c}' for c in classes], sep='\t')
for l in logs:
    row = [f'2^{l}']
    for c in classes:
        a = st.median(d[(l, c, base)])
        b = st.median(d[(l, c, other[0])])
        row.append(f'{b/a:.2f}')
    print(*row, sep='\t')
print('best class per isa (ns):')
for l in logs:
    out = [f'2^{l}']
    for i in isas:
        m = min((st.median(d[(l, c, i)]), c) for c in classes if c != 'default')
        out.append(f'{i}:{m[1]}={m[0]:.0f}')
    bests = [min(st.median(d[(l, c, i)]) for c in classes if c != 'default') for i in isas]
    out.append(f'ratio {bests[isas.index(other[0])]/bests[isas.index(base)]:.2f}')
    print(*out, sep='\t')
