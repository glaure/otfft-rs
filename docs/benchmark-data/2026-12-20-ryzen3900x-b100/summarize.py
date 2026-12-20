"""B100 (copied from B97; only the ab.csv mode is used here).
ab.csv (log2n, threads, who, us): four rounds alternating a build of main (96304d0) and of the change (D150) with
thread_probe.rs, LOGS="16 17 18 19 20 21 22" THREADS="1 2 3 4 6 8 12 16 24" (who is "rust-main", "rust-new",
"rust_forced-main", "rust_forced-new" or "cpp"). ab-all-tight.csv: the same for the first version of the change, with
the tight copies of 8 and 16 values on any number of threads (THREADS without 16).
wide20.csv and rule.csv are read in docs/benchmarks.md, B100.
Usage: python3 summarize.py ab.csv"""
import csv
import statistics as st
import sys

path = sys.argv[1]
d = {}
if path == "sweep":
    import os
    here = os.path.dirname(os.path.abspath(__file__))
    for b in ("main", "new"):
        for r in (1, 2):
            for row in csv.DictReader(open(os.path.join(here, f"sweep-{b}-{r}.csv"))):
                k = (row["kind"], row["dir"], int(row["n"]), int(row["threads"]))
                d.setdefault(k + (b,), []).append(float(row["rust_ns"]))
                d.setdefault(k + ("cpp",), []).append(float(row["cpp_ns"]))
    for kind in ("complex", "real"):
        for dr in ("fwd", "inv"):
            print(f"\n{kind} {dr}: change / main (change / C++)\n")
            print("| N | 4 threads | 12 threads | 24 threads |")
            print("|--|--:|--:|--:|")
            for e in range(16, 23):
                cells = []
                for t in (4, 12, 24):
                    k = (kind, dr, 1 << e, t)
                    m, w, c = (st.median(d[k + (x,)]) for x in ("main", "new", "cpp"))
                    cells.append(f"{w / m:.2f} ({w / c:.2f})")
                print(f"| 2^{e} | " + " | ".join(cells) + " |")
elif path.endswith("threads.csv"):
    for r in csv.DictReader(open(path)):
        d.setdefault((int(r["log2n"]), int(r["threads"]), r["who"]), []).append(float(r["ns"]) / 1000)
    print("| N | threads | with_threads, us | forced, us | C++, us | with_threads / C++ | forced / C++ |")
    print("|--|--:|--:|--:|--:|--:|--:|")
    for log2, t, _ in sorted(k for k in d if k[2] == "cpp"):
        r, f, c = (st.median(d[(log2, t, w)]) for w in ("rust", "rust_forced", "cpp"))
        print(f"| 2^{log2} | {t} | {r:.1f} | {f:.1f} | {c:.1f} | {r / c:.2f} | {f / c:.2f} |")
else:
    for r in csv.DictReader(open(path)):
        d.setdefault((int(r["log2n"]), int(r["threads"]), r["who"]), []).append(float(r["us"]))
    print("| N | threads | main, us | change, us | C++, us | change / main | main / C++ | change / C++ |")
    print("|--|--:|--:|--:|--:|--:|--:|--:|")
    for log2, t, _ in sorted(k for k in d if k[2] == "cpp"):
        m, n, c = (st.median(d[(log2, t, w)]) for w in ("rust-main", "rust-new", "cpp"))
        print(f"| 2^{log2} | {t} | {m:.0f} | {n:.0f} | {c:.0f} | {n / m:.2f} | {m / c:.2f} | {n / c:.2f} |")
