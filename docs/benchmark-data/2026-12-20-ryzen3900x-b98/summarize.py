"""B98. threads.csv (round, log2n, threads, who, ns; thread_probe.rs of B97, five rounds on main at 6239506): the plan
`with_threads` picks against the two-phase plan forced with `with_threads_from(t, 0)` and the C++ OTFFT.
real.csv (round, threads, who, dir, us; real_threads_probe.rs, five rounds): the real FFT of 2^18 the same way.
after.csv: thread_probe with the change, three rounds, the cells it changes.
Usage: python3 -I summarize.py"""
import csv
import os
import statistics as st

here = os.path.dirname(os.path.abspath(__file__))
d = {}
for r in csv.DictReader(open(os.path.join(here, "threads.csv"))):
    d.setdefault((int(r["log2n"]), int(r["threads"]), r["who"]), []).append(float(r["ns"]) / 1000)
print("| N | threads | with_threads, us | forced two-phase, us | C++, us | forced / with_threads | rounds forced faster |")
print("|--|--:|--:|--:|--:|--:|--:|")
for e, t, _ in sorted(k for k in d if k[2] == "cpp"):
    a, f, c = d[(e, t, "rust")], d[(e, t, "rust_forced")], d[(e, t, "cpp")]
    wins = sum(x < y for x, y in zip(f, a))
    print(f"| 2^{e} | {t} | {st.median(a):.1f} | {st.median(f):.1f} | {st.median(c):.1f} | {st.median(f) / st.median(a):.2f} | {wins}/{len(a)} |")
d = {}
for r in csv.DictReader(open(os.path.join(here, "real.csv"))):
    d.setdefault((int(r["threads"]), r["dir"], r["who"]), []).append(float(r["us"]))
print()
print("| real 2^18 | threads | with_threads, us | forced two-phase, us | forced / with_threads | rounds forced faster |")
print("|--|--:|--:|--:|--:|--:|")
for t, dr, _ in sorted(k for k in d if k[2] == "forced"):
    a, f = d[(t, dr, "with_threads")], d[(t, dr, "forced")]
    print(f"| {dr} | {t} | {st.median(a):.1f} | {st.median(f):.1f} | {st.median(f) / st.median(a):.2f} | {sum(x < y for x, y in zip(f, a))}/{len(a)} |")
d = {}
for r in csv.DictReader(open(os.path.join(here, "after.csv"))):
    d.setdefault((int(r["log2n"]), int(r["threads"]), r["who"]), []).append(float(r["ns"]) / 1000)
print()
print("| after | threads | with_threads, us | forced two-phase, us | C++, us |")
print("|--|--:|--:|--:|--:|")
for e, t, _ in sorted(k for k in d if k[2] == "cpp"):
    a, f, c = (st.median(d[(e, t, w)]) for w in ("rust", "rust_forced", "cpp"))
    print(f"| 2^{e} | {t} | {a:.1f} | {f:.1f} | {c:.1f} |")
