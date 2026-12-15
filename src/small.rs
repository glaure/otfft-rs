//! Straight-line transforms for the lengths 2, 4, 8 and 16 (D49). A plan from `ComplexFft::new`
//! uses them in place of the stages: one call does the whole transform in registers, with no
//! scratch buffer, no copy back and no dispatch on the class or the instruction set. The
//! algorithm: 2 and 4 are the butterflies; 8 is two transforms of 4 on the even and the odd values,
//! then `X[k] = E[k] + W^k O[k]` and `X[k + 4] = E[k] - W^k O[k]`; 16 is 4 x 4 with the twiddle factors
//! between the two rounds of 4-point transforms.

use crate::Complex;

const R: f64 = std::f64::consts::FRAC_1_SQRT_2;
const C8: f64 = 0.923_879_532_511_286_7; // cos(pi / 8)
const S8: f64 = 0.382_683_432_365_089_8; // sin(pi / 8)

/// `exp(-2 pi i k / 16)` for `k < 8`.
pub(crate) const W16: [Complex; 8] = [
    Complex::new(1.0, 0.0),
    Complex::new(C8, -S8),
    Complex::new(R, -R),
    Complex::new(S8, -C8),
    Complex::new(0.0, -1.0),
    Complex::new(-S8, -C8),
    Complex::new(-R, -R),
    Complex::new(-C8, -S8),
];

/// The factor `w` of a forward transform, conjugated for an inverse one.
#[inline(always)]
pub(crate) fn dir<const INV: bool>(w: Complex) -> Complex {
    if INV { w.conj() } else { w }
}

#[inline(always)]
fn dft2(a: Complex, b: Complex) -> [Complex; 2] {
    [a + b, a - b]
}

/// Multiplication by -i (forward) or +i (inverse).
#[inline(always)]
pub(crate) fn mj<const INV: bool>(z: Complex) -> Complex {
    if INV { Complex::new(-z.im, z.re) } else { Complex::new(z.im, -z.re) }
}

#[inline(always)]
pub(crate) fn dft4<const INV: bool>(x: [Complex; 4]) -> [Complex; 4] {
    let (apc, amc) = (x[0] + x[2], x[0] - x[2]);
    let (bpd, bmd) = (x[1] + x[3], mj::<INV>(x[1] - x[3]));
    [apc + bpd, amc + bmd, apc - bpd, amc - bmd]
}

#[inline(always)]
pub(crate) fn dft8<const INV: bool>(x: [Complex; 8]) -> [Complex; 8] {
    let e = dft4::<INV>([x[0], x[2], x[4], x[6]]);
    let o = dft4::<INV>([x[1], x[3], x[5], x[7]]);
    let o = [o[0], o[1] * dir::<INV>(W16[2]), mj::<INV>(o[2]), o[3] * dir::<INV>(W16[6])];
    [e[0] + o[0], e[1] + o[1], e[2] + o[2], e[3] + o[3], e[0] - o[0], e[1] - o[1], e[2] - o[2], e[3] - o[3]]
}

/// 16 = 4 x 4: `A[n1][k2]` is the 4-point transform of `x[n1 + 4 n2]` over `n2`, multiplied by
/// `W16^(n1 k2)`; `X[4 k1 + k2]` is the 4-point transform of `A[n1][k2]` over `n1`.
#[inline(always)]
fn dft16<const INV: bool>(x: [Complex; 16]) -> [Complex; 16] {
    let mut a = [[Complex::default(); 4]; 4];
    for (n1, row) in a.iter_mut().enumerate() {
        *row = dft4::<INV>([x[n1], x[n1 + 4], x[n1 + 8], x[n1 + 12]]);
    }
    // `W16^(n1 k2)` for `n1, k2 < 4`; the exponent 9 is `-W16^1`
    let w = |e: usize| dir::<INV>(if e < 8 { W16[e] } else { Complex::new(-W16[e - 8].re, -W16[e - 8].im) });
    for (n1, row) in a.iter_mut().enumerate().skip(1) {
        for (k2, v) in row.iter_mut().enumerate().skip(1) {
            *v = *v * w(n1 * k2);
        }
    }
    let mut y = [Complex::default(); 16];
    for k2 in 0..4 {
        let col = dft4::<INV>([a[0][k2], a[1][k2], a[2][k2], a[3][k2]]);
        for (k1, v) in col.iter().enumerate() {
            y[4 * k1 + k2] = *v;
        }
    }
    y
}

#[inline(always)]
fn scaled<const N: usize>(mut y: [Complex; N], factor: Option<f64>) -> [Complex; N] {
    if let Some(k) = factor {
        for v in &mut y {
            *v = v.scale(k);
        }
    }
    y
}

#[inline(always)]
fn apply<const INV: bool>(x: &mut [Complex], factor: Option<f64>) {
    match x.len() {
        2 => x.copy_from_slice(&scaled(dft2(x[0], x[1]), factor)),
        4 => x.copy_from_slice(&scaled(dft4::<INV>([x[0], x[1], x[2], x[3]]), factor)),
        8 => x.copy_from_slice(&scaled(dft8::<INV>(std::array::from_fn(|i| x[i])), factor)),
        16 => x.copy_from_slice(&scaled(dft16::<INV>(std::array::from_fn(|i| x[i])), factor)),
        _ => unreachable!("a straight-line transform has the length 2, 4, 8 or 16"),
    }
}

/// Whether `n` has a straight-line transform.
pub(crate) fn has(n: usize) -> bool {
    matches!(n, 2 | 4 | 8 | 16)
}

/// The transform of `x` in place, `x.len()` being 2, 4, 8 or 16, scaled by `factor` if given.
pub(crate) fn run(x: &mut [Complex], inverse: bool, factor: Option<f64>) {
    if inverse { apply::<true>(x, factor) } else { apply::<false>(x, factor) }
}
