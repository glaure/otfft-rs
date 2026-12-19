"""B81: summary of fma_serial.csv (the harness fma_serial.rs, kept here).

Usage: python -I summarize.py fma_serial.csv

Part `serial`: per length, the median over the rounds of the ratio within a round of
  new / plain        `new` (one-thread two-phase from 2^19 to 2^22, complex; real from 2^20) / the same
                     plan with `with_threads(0)`;
  plain-fma / plain  the plain default-class plan with `Avx2Fma` / with `Avx2` (complex only),
with the number of rounds below 1.0 and the medians of the times in microseconds.
Part `class`: per length and class, the median over the rounds of avx2fma / avx2, and per length the
range over the six classes and the ratio of the fastest class of each set.
"""
import csv
import statistics as st
import sys
from collections import defaultdict


def main(path):
    t = defaultdict(dict)  # (part, kind, n, class) -> round -> variant -> ns
    for r in csv.DictReader(open(path)):
        t[(r["part"], r["kind"], int(r["n"]), r["class"])].setdefault(int(r["round"]), {})[r["variant"]] = float(r["ns"])
    rounds = max(max(v) for v in t.values())
    print(f"{rounds} rounds")
    for kind in ["complex", "real"]:
        print(f"== serial, {kind}: median ratio (rounds below 1.0); median times in us")
        for (part, k, n, c), by_round in sorted(t.items(), key=lambda x: x[0][2]):
            if part != "serial" or k != kind:
                continue
            line = f"2^{n.bit_length() - 1:<3}"
            for num in ["new", "plain-fma"]:
                if num not in by_round[1]:
                    continue
                q = [v[num] / v["plain"] for v in by_round.values()]
                line += f"  {num}/plain {st.median(q):.2f} ({sum(x < 1 for x in q)})"
            times = "  ".join(f"{name} {st.median(v[name] for v in by_round.values()) / 1e3:.0f}" for name in by_round[1])
            print(f"{line}   [{times}]")
    for kind in ["complex", "real"]:
        print(f"== class, {kind}: avx2fma / avx2 per class (median over rounds); fastest fma class / fastest avx2 class")
        lengths = sorted({n for (p, k, n, c) in t if p == "class" and k == kind})
        classes = sorted({c for (p, k, n, c) in t if p == "class" and k == kind})
        print("log2N " + " ".join(f"{c:>6}" for c in classes) + "   best")
        for n in lengths:
            per = {c: [v["avx2fma"] / v["avx2"] for v in t[("class", kind, n, c)].values()] for c in classes}
            best = []
            for r in range(1, rounds + 1):
                a = min(t[("class", kind, n, c)][r]["avx2"] for c in classes)
                b = min(t[("class", kind, n, c)][r]["avx2fma"] for c in classes)
                best.append(b / a)
            print(f"{n.bit_length() - 1:5} " + " ".join(f"{st.median(per[c]):6.2f}" for c in classes) + f"   {st.median(best):.2f}")


if __name__ == "__main__":
    main(sys.argv[1])
