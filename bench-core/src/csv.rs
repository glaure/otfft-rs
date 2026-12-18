//! The results as CSV (UI-6, D95). The first five columns are those `benches/four_way.rs` prints
//! (`library,kind,category,n,median_ns`, the median to 0.1 ns), so a tool written for its output reads
//! these files too; the columns after them are what only the app has.

use crate::profile::Profile;

/// The header line.
pub const HEADER: &str = "library,kind,category,n,median_ns,isa,class,threads,correct,noisy";

/// The size category of `four_way`: `pow2`, `smooth` (no prime factor above 7), `prime`, else `other`.
pub fn category(n: usize) -> &'static str {
    if n.is_power_of_two() {
        return "pow2";
    }
    let mut m = n;
    for p in [2, 3, 5, 7] {
        while m > 1 && m.is_multiple_of(p) {
            m /= p;
        }
    }
    if m == 1 {
        "smooth"
    } else if n >= 2 && (2..).take_while(|d| d * d <= n).all(|d| !n.is_multiple_of(d)) {
        "prime"
    } else {
        "other"
    }
}

/// Every measurement of `p`, one line each, in the order of the profile. A wrong result has no median.
pub fn to_csv(p: &Profile) -> String {
    let mut out = String::from(HEADER);
    out.push('\n');
    for m in &p.measurements {
        let median = match (m.correct, m.median_ns) {
            (true, Some(t)) => format!("{t:.1}"),
            _ => String::new(),
        };
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{}\n",
            m.library,
            m.kind,
            category(m.length),
            m.length,
            median,
            m.isa.as_deref().unwrap_or(""),
            m.class.as_deref().unwrap_or(""),
            m.threads,
            m.correct,
            m.noisy
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::category;

    #[test]
    fn categories_are_those_of_four_way() {
        for n in [2, 16, 1 << 22] {
            assert_eq!(category(n), "pow2", "{n}");
        }
        for n in [480, 1000, 3000, 10080, 100_000, 1_000_000, 24] {
            assert_eq!(category(n), "smooth", "{n}");
        }
        for n in [1009, 10007, 100_003, 11] {
            assert_eq!(category(n), "prime", "{n}");
        }
        assert_eq!(category(22), "other", "2 * 11");
        assert_eq!(category(1), "pow2");
    }
}
