//! The frequency view of the window (UI-29, D158): a test signal, the FFT settings of a measuring channel
//! (data size, window type, frequency weighting, overlap, amplitude spectrum) and the averaged spectrum and
//! spectrogram they give, computed with the real FFT of otfft-rs. No window here: the app draws what this
//! module computes.

use otfft_rs::{Complex, RealFft};
use std::ops::Range;

/// The window a block is multiplied with before the transform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Window {
    Rectangular,
    Hanning,
    Hamming,
    Blackman,
    BlackmanHarris,
    FlatTop,
}

impl Window {
    pub const ALL: [Window; 6] =
        [Window::Rectangular, Window::Hanning, Window::Hamming, Window::Blackman, Window::BlackmanHarris, Window::FlatTop];

    pub fn name(self) -> &'static str {
        match self {
            Window::Rectangular => "Rectangular",
            Window::Hanning => "Hanning",
            Window::Hamming => "Hamming",
            Window::Blackman => "Blackman",
            Window::BlackmanHarris => "Blackman-Harris",
            Window::FlatTop => "Flat top",
        }
    }

    /// The highest side lobe relative to the main lobe, in dB, rounded as the choice names it
    /// (checked against the transform of the window in `the_side_lobes_of_each_window_are_as_named`).
    pub fn side_lobe_db(self) -> f64 {
        match self {
            Window::Rectangular => -13.0,
            Window::Hanning => -31.0,
            Window::Hamming => -43.0,
            Window::Blackman => -58.0,
            Window::BlackmanHarris => -92.0,
            Window::FlatTop => -93.0,
        }
    }

    /// The name with its side lobe, as in a channel's settings: `Hanning (-31dB)`.
    pub fn label(self) -> String {
        format!("{} ({:.0}dB)", self.name(), self.side_lobe_db())
    }

    /// The window as a sum of cosines: `w[k] = a0 - a1 cos(2πk/N) + a2 cos(4πk/N) - ...`.
    fn cosines(self) -> &'static [f64] {
        match self {
            Window::Rectangular => &[1.0],
            Window::Hanning => &[0.5, 0.5],
            Window::Hamming => &[0.54, 0.46],
            Window::Blackman => &[0.42, 0.5, 0.08],
            // 4-term, minimum side lobe (Harris 1978)
            Window::BlackmanHarris => &[0.35875, 0.48829, 0.14128, 0.01168],
            // the coefficients of MATLAB's flattopwin
            Window::FlatTop => &[0.215_578_95, 0.416_631_58, 0.277_263_158, 0.083_578_947, 0.006_947_368],
        }
    }

    /// The `n` values of the periodic window (the form for spectral analysis: one period of the cosines
    /// over `n` samples, so the window lines up with the bins of an `n`-point transform).
    pub fn coefficients(self, n: usize) -> Vec<f64> {
        let a = self.cosines();
        (0..n)
            .map(|k| {
                let x = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
                a.iter().enumerate().map(|(j, &c)| if j % 2 == 0 { c } else { -c } * (j as f64 * x).cos()).sum()
            })
            .collect()
    }
}

/// The frequency weighting of IEC 61672-1, applied to each bin as a gain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weighting {
    Z,
    A,
    C,
}

impl Weighting {
    pub const ALL: [Weighting; 3] = [Weighting::Z, Weighting::A, Weighting::C];

    pub fn label(self) -> &'static str {
        match self {
            Weighting::Z => "Z (none)",
            Weighting::A => "A",
            Weighting::C => "C",
        }
    }

    /// The gain at `f` Hz as a factor (1 for Z; 0 at 0 Hz for A and C).
    pub fn gain(self, f: f64) -> f64 {
        const F1: f64 = 20.598_997;
        const F2: f64 = 107.652_65;
        const F3: f64 = 737.862_23;
        const F4: f64 = 12_194.217;
        let f2 = f * f;
        match self {
            Weighting::Z => 1.0,
            Weighting::A => {
                let r = F4 * F4 * f2 * f2 / ((f2 + F1 * F1) * ((f2 + F2 * F2) * (f2 + F3 * F3)).sqrt() * (f2 + F4 * F4));
                // normalised to 0 dB at 1 kHz
                r * 10f64.powf(2.0 / 20.0)
            }
            Weighting::C => {
                let r = F4 * F4 * f2 / ((f2 + F1 * F1) * (f2 + F4 * F4));
                r * 10f64.powf(0.062 / 20.0)
            }
        }
    }

    /// The gain at `f` Hz in dB.
    pub fn gain_db(self, f: f64) -> f64 {
        20.0 * self.gain(f).log10()
    }
}

/// What each bin of the spectrum says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amplitude {
    /// The peak amplitude of a sine on the bin.
    Peak,
    /// Its RMS value (peak / √2).
    Rms,
    /// The mean square (RMS²).
    Power,
    /// The power per hertz: the mean square divided by the noise bandwidth of a bin.
    Psd,
}

impl Amplitude {
    pub const ALL: [Amplitude; 4] = [Amplitude::Peak, Amplitude::Rms, Amplitude::Power, Amplitude::Psd];

    pub fn label(self) -> &'static str {
        match self {
            Amplitude::Peak => "Amplitude",
            Amplitude::Rms => "RMS",
            Amplitude::Power => "Power",
            Amplitude::Psd => "PSD",
        }
    }

    /// The unit of a value, for a signal in units `U`.
    pub fn unit(self, db: bool) -> &'static str {
        match (self, db) {
            (Amplitude::Peak | Amplitude::Rms, false) => "U",
            (Amplitude::Power, false) => "U²",
            (Amplitude::Psd, false) => "U²/Hz",
            (Amplitude::Peak | Amplitude::Rms, true) => "dB re 1 U",
            (Amplitude::Power, true) => "dB re 1 U²",
            (Amplitude::Psd, true) => "dB re 1 U²/Hz",
        }
    }

    /// A value in dB: 20 log10 for amplitudes, 10 log10 for powers; zero gives -3000 dB, not minus infinity.
    pub fn db(self, v: f64) -> f64 {
        match self {
            Amplitude::Peak | Amplitude::Rms => 20.0 * v.max(1e-150).log10(),
            Amplitude::Power | Amplitude::Psd => 10.0 * v.max(1e-300).log10(),
        }
    }
}

/// The settings of the FFT, as a measuring channel has them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Data size: samples per block (the window offers powers of two; any even size works).
    pub size: usize,
    pub window: Window,
    pub weighting: Weighting,
    /// Overlap of the blocks in percent, 0 to 90.
    pub overlap: f64,
    pub amplitude: Amplitude,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { size: 4096, window: Window::Hanning, weighting: Weighting::Z, overlap: 50.0, amplitude: Amplitude::Peak }
    }
}

/// The data sizes offered: powers of two from 64 to 65536.
pub const SIZES: [usize; 11] = [64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536];
/// The greatest overlap, in percent.
pub const MAX_OVERLAP: f64 = 90.0;

impl Settings {
    /// The step from one block to the next, in samples (at least 1).
    pub fn step(&self) -> usize {
        let keep = 1.0 - self.overlap.clamp(0.0, MAX_OVERLAP) / 100.0;
        ((self.size as f64 * keep).round() as usize).max(1)
    }
}

/// One tone of the test signal: a sine of the amplitude, swept linearly from `from_hz` to `to_hz` over the
/// signal (a steady tone when the two are equal).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tone {
    pub from_hz: f64,
    pub to_hz: f64,
    pub amplitude: f64,
}

/// The test signal: tones plus white Gaussian noise, sampled at `sample_rate` for `seconds`.
#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub sample_rate: f64,
    pub seconds: f64,
    pub tones: Vec<Tone>,
    /// RMS of the noise (0 for none).
    pub noise: f64,
}

impl Default for Signal {
    /// A tone at 1 kHz, a small one at 5 kHz (−80 dB: under the leakage of the 1 kHz tone with the
    /// rectangular window, clear of it with Hanning), a sweep from 8 to 20 kHz at −40 dB and noise of RMS
    /// −80 dB.
    fn default() -> Self {
        Signal {
            sample_rate: 48_000.0,
            seconds: 2.0,
            tones: vec![
                Tone { from_hz: 1000.0, to_hz: 1000.0, amplitude: 1.0 },
                Tone { from_hz: 5000.0, to_hz: 5000.0, amplitude: 1e-4 },
                Tone { from_hz: 8000.0, to_hz: 20_000.0, amplitude: 0.01 },
            ],
            noise: 1e-4,
        }
    }
}

/// The longest signal, in samples (10 s at 192 kHz).
pub const MAX_SAMPLES: usize = 1_920_000;

impl Signal {
    /// The number of samples (at most `MAX_SAMPLES`).
    pub fn len(&self) -> usize {
        ((self.sample_rate * self.seconds).round().max(0.0) as usize).min(MAX_SAMPLES)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The samples. The noise comes from a fixed seed, so the same signal gives the same samples.
    pub fn samples(&self) -> Vec<f64> {
        let n = self.len();
        let fs = self.sample_rate;
        let mut x = vec![0.0; n];
        for t in &self.tones {
            let rate = if self.seconds > 0.0 { (t.to_hz - t.from_hz) / self.seconds } else { 0.0 };
            for (i, v) in x.iter_mut().enumerate() {
                let s = i as f64 / fs;
                let cycles = t.from_hz * s + 0.5 * rate * s * s;
                *v += t.amplitude * (2.0 * std::f64::consts::PI * cycles.fract()).sin();
            }
        }
        if self.noise > 0.0 {
            let mut rng = Noise(0x9e37_79b9_7f4a_7c15);
            for v in &mut x {
                *v += self.noise * rng.gaussian();
            }
        }
        x
    }
}

/// xorshift64* and Box–Muller: repeatable noise without a dependency.
struct Noise(u64);

impl Noise {
    fn uniform(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let r = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d);
        // in (0, 1]: never 0, so the logarithm below is finite
        ((r >> 11) + 1) as f64 / (1u64 << 53) as f64
    }

    fn gaussian(&mut self) -> f64 {
        let (u, v) = (self.uniform(), self.uniform());
        (-2.0 * u.ln()).sqrt() * (2.0 * std::f64::consts::PI * v).cos()
    }
}

/// The spectrum and the spectrogram of a signal.
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    /// Spacing of the bins in Hz.
    pub df: f64,
    /// The averaged spectrum, bins 0 to N/2, in the chosen amplitude (linear). The average is of the
    /// powers of the blocks (RMS averaging), whatever the amplitude shown.
    pub spectrum: Vec<f64>,
    /// The spectrum of each block, in the same unit: the rows of the spectrogram.
    pub blocks: Vec<Vec<f64>>,
    /// The time of the middle of each block, in seconds.
    pub times: Vec<f64>,
    /// The noise bandwidth of one bin in Hz (`fs Σw² / (Σw)²`).
    pub enbw: f64,
}

/// Why a signal cannot be analysed.
#[derive(Clone, Debug, PartialEq)]
pub enum SpectrumError {
    /// The signal has fewer samples than one block.
    TooShort { samples: usize, size: usize },
    /// The data size is not one the real FFT takes (an even number from 2).
    Size(usize),
}

impl std::fmt::Display for SpectrumError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpectrumError::TooShort { samples, size } => {
                write!(f, "The signal has {samples} samples, fewer than one block of {size}.")
            }
            SpectrumError::Size(n) => write!(f, "A data size of {n} is not an even number from 2."),
        }
    }
}

/// Transforms the blocks of `x` (sampled at `fs`) as `s` says, with `RealFft` of otfft-rs.
pub fn analyse(x: &[f64], fs: f64, s: &Settings) -> Result<Analysis, SpectrumError> {
    let n = s.size;
    let fft = RealFft::new(n).map_err(|_| SpectrumError::Size(n))?;
    if x.len() < n {
        return Err(SpectrumError::TooShort { samples: x.len(), size: n });
    }
    let w = s.window.coefficients(n);
    let s1: f64 = w.iter().sum();
    let s2: f64 = w.iter().map(|v| v * v).sum();
    let df = fs / n as f64;
    let enbw = fs * s2 / (s1 * s1);
    let bins = n / 2 + 1;
    // the weighting's gain², with the scale that makes a sine on a bin read its mean square (2|X|²/S1², and
    // |X|²/S1² at 0 and N/2, where a real signal has no mirror)
    let gain: Vec<f64> = (0..bins)
        .map(|k| {
            let edge = k == 0 || k == n / 2;
            let g = s.weighting.gain(k as f64 * df);
            g * g * if edge { 1.0 } else { 2.0 } / (s1 * s1)
        })
        .collect();
    let step = s.step();
    let count = (x.len() - n) / step + 1;
    let mut block = vec![0.0; n];
    let mut y = vec![Complex::default(); n];
    let mut sum = vec![0.0; bins];
    let mut blocks = Vec::with_capacity(count);
    let mut times = Vec::with_capacity(count);
    for b in 0..count {
        let start = b * step;
        for ((d, v), c) in block.iter_mut().zip(&x[start..start + n]).zip(&w) {
            *d = v * c;
        }
        fft.fwd0(&block, &mut y);
        let ms: Vec<f64> = (0..bins).map(|k| (y[k].re * y[k].re + y[k].im * y[k].im) * gain[k]).collect();
        for (a, m) in sum.iter_mut().zip(&ms) {
            *a += m;
        }
        blocks.push(ms.iter().enumerate().map(|(k, &m)| from_mean_square(m, k, n, enbw, s.amplitude)).collect());
        times.push((start as f64 + n as f64 / 2.0) / fs);
    }
    let spectrum =
        sum.iter().enumerate().map(|(k, &m)| from_mean_square(m / count as f64, k, n, enbw, s.amplitude)).collect();
    Ok(Analysis { df, spectrum, blocks, times, enbw })
}

/// A bin's mean square in the amplitude asked for.
fn from_mean_square(ms: f64, k: usize, n: usize, enbw: f64, a: Amplitude) -> f64 {
    match a {
        Amplitude::Peak if k == 0 || k == n / 2 => ms.sqrt(),
        Amplitude::Peak => (2.0 * ms).sqrt(),
        Amplitude::Rms => ms.sqrt(),
        Amplitude::Power => ms,
        Amplitude::Psd => ms / enbw,
    }
}

/// The spectrogram reduced to at most `cols` bins by `rows` blocks for drawing: each cell is the greatest
/// value of the bins and blocks it stands for, so a narrow peak is not lost. Returns the columns, the rows
/// and the cells row by row (row 0 is the first block).
pub fn reduce(blocks: &[Vec<f64>], cols: usize, rows: usize) -> (usize, usize, Vec<f64>) {
    let nb = blocks.first().map_or(0, Vec::len);
    if nb == 0 || cols == 0 {
        return (0, 0, Vec::new());
    }
    let per_col = nb.div_ceil(cols);
    let columns: Vec<Range<usize>> = (0..nb.div_ceil(per_col)).map(|c| c * per_col..((c + 1) * per_col).min(nb)).collect();
    reduce_columns(blocks, &columns, rows)
}

/// The edges of the log frequency axis of the spectrogram, in bins: from the lower edge of bin 1 to the upper
/// edge of the last of `bins` (bin 0, at 0 Hz, has no place on a log axis).
pub fn log_edges(bins: usize) -> (f64, f64) {
    (0.5, bins as f64 - 0.5)
}

/// `cols` columns of equal width in log frequency between the edges of `log_edges(bins)`, each as the bins it
/// stands for: those whose centre lies in it, or, where a column is narrower than a bin, the bin under its
/// middle. Together they cover bins 1 to `bins - 1`, in order.
pub fn log_columns(bins: usize, cols: usize) -> Vec<Range<usize>> {
    if bins < 2 || cols == 0 {
        return Vec::new();
    }
    let (lo, hi) = log_edges(bins);
    let edge = |i: usize| lo * (hi / lo).powf(i as f64 / cols as f64);
    (0..cols)
        .map(|i| {
            let (a, b) = (edge(i), edge(i + 1));
            let (first, end) = ((a.ceil() as usize).max(1), (b.ceil() as usize).min(bins));
            if first < end {
                first..end
            } else {
                let k = ((a * b).sqrt().round() as usize).clamp(1, bins - 1);
                k..k + 1
            }
        })
        .collect()
}

/// The spectrogram reduced to the given columns (ranges of bins) by at most `rows` blocks: each cell is the
/// greatest value of its bins and blocks. Returns the columns, the rows and the cells row by row.
pub fn reduce_columns(blocks: &[Vec<f64>], columns: &[Range<usize>], rows: usize) -> (usize, usize, Vec<f64>) {
    if blocks.is_empty() || columns.is_empty() || rows == 0 {
        return (0, 0, Vec::new());
    }
    let per_row = blocks.len().div_ceil(rows);
    let (c, r) = (columns.len(), blocks.len().div_ceil(per_row));
    let mut cells = vec![f64::NEG_INFINITY; c * r];
    for (i, b) in blocks.iter().enumerate() {
        let row = &mut cells[(i / per_row) * c..][..c];
        for (cell, bins) in row.iter_mut().zip(columns) {
            *cell = b[bins.clone()].iter().fold(*cell, |m, &v| m.max(v));
        }
    }
    (c, r, cells)
}
