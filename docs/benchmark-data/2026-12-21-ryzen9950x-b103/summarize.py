import csv, sys, statistics as st
from collections import defaultdict
d = defaultdict(list)
for f in sys.argv[1:]:
    for r in csv.reader(open(f)):
        d[(int(r[1]), int(r[3]), r[2], r[0])].append(float(r[5]))
print('| N | threads | complex main, ns | complex change, ns | change / main | real main, ns | real change, ns | change / main |')
print('|--|--:|--:|--:|--:|--:|--:|--:|')
for (l, t) in sorted({(k[0], k[1]) for k in d}, key=lambda x: (x[1] != 1, x[1], x[0])):
    row = [f'2^{l}', str(t)]
    for tr in ['complex', 'real']:
        a, b = st.median(d[(l, t, tr, 'main')]), st.median(d[(l, t, tr, 'change')])
        row += [f'{a:.0f}', f'{b:.0f}', f'{b/a:.2f}']
    print('| ' + ' | '.join(row) + ' |')
