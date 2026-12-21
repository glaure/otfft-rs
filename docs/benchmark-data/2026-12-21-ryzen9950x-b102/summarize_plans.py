import csv, sys, statistics as st
from collections import defaultdict
d = defaultdict(list)
for f in sys.argv[1:]:
    for r in csv.DictReader(open(f)):
        d[(int(r['log2n']), r['transform'], r['plan'])].append(float(r['ns']))
logs = sorted({k[0] for k in d})
print('| N | complex new, ns | complex avx512, ns | avx512 / new | real new, ns | real avx512, ns | avx512 / new |')
print('|--|--:|--:|--:|--:|--:|--:|')
for l in logs:
    row = [f'2^{l}']
    for t in ['complex', 'real']:
        a, b = st.median(d[(l, t, 'new')]), st.median(d[(l, t, 'avx512')])
        row += [f'{a:.0f}', f'{b:.0f}', f'{b/a:.2f}']
    print('| ' + ' | '.join(row) + ' |')
