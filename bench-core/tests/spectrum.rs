//! UI-29: the frequency view's spectrum, spectrogram, windows, weightings and test signal.

use otfft_bench_core::spectrum::{
    Amplitude, Settings, Signal, SpectrumError, Tone, Weighting, Window, analyse, log_columns, log_edges, reduce,
    reduce_columns,
};
use std::f64::consts::PI;

/// |X_k|² of the direct sum `X_k = Σ x_j e^{-2πijk/n}`.
fn direct_power(x: &[f64], k: usize) -> f64 {
    let n = x.len() as f64;
    let (mut re, mut im) = (0.0, 0.0);
    for (j, v) in x.iter().enumerate() {
        let a = -2.0 * PI * (j * k) as f64 / n;
        re += v * a.cos();
        im += v * a.sin();
    }
    re * re + im * im
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs()).max(1e-300)
}

fn one_block(size: usize, window: Window, amplitude: Amplitude) -> Settings {
    Settings { size, window, weighting: Weighting::Z, overlap: 0.0, amplitude }
}

#[test]
fn the_spectrum_of_a_block_is_the_direct_sum_scaled() {
    let n = 64;
    let x: Vec<f64> = (0..n).map(|j| ((j * 7919 % 113) as f64 / 56.0 - 1.0) + 0.3).collect();
    for window in Window::ALL {
        let w = window.coefficients(n);
        let s1: f64 = w.iter().sum();
        let xw: Vec<f64> = x.iter().zip(&w).map(|(a, b)| a * b).collect();
        let a = analyse(&x, 1000.0, &one_block(n, window, Amplitude::Power)).unwrap();
        assert_eq!(a.spectrum.len(), n / 2 + 1);
        assert_eq!(a.blocks.len(), 1);
        for (k, &got) in a.spectrum.iter().enumerate() {
            let edge = if k == 0 || k == n / 2 { 1.0 } else { 2.0 };
            let want = edge * direct_power(&xw, k) / (s1 * s1);
            assert!(close(got, want, 1e-9), "{window:?} bin {k}: {got} vs {want}");
        }
    }
}

#[test]
fn a_sine_on_a_bin_reads_its_amplitude_with_every_window() {
    let (n, fs) = (1024, 1024.0);
    let signal = Signal {
        sample_rate: fs,
        seconds: 4.0,
        tones: vec![Tone { from_hz: 100.0, to_hz: 100.0, amplitude: 0.5 }],
        noise: 0.0,
    };
    let x = signal.samples();
    for window in Window::ALL {
        let peak = analyse(&x, fs, &one_block(n, window, Amplitude::Peak)).unwrap();
        assert!(close(peak.spectrum[100], 0.5, 1e-9), "{window:?}: {}", peak.spectrum[100]);
        let rms = analyse(&x, fs, &one_block(n, window, Amplitude::Rms)).unwrap();
        assert!(close(rms.spectrum[100], 0.5 / 2f64.sqrt(), 1e-9));
        let power = analyse(&x, fs, &one_block(n, window, Amplitude::Power)).unwrap();
        assert!(close(power.spectrum[100], 0.125, 1e-9));
    }
}

#[test]
fn the_psd_of_a_rectangular_block_sums_to_its_mean_square() {
    // Parseval: with no window, Σ PSD·df over the one-sided bins is the mean square of the block
    let n = 256;
    let signal = Signal { sample_rate: 8000.0, seconds: n as f64 / 8000.0, tones: vec![], noise: 1.0 };
    let x = signal.samples();
    assert_eq!(x.len(), n);
    let a = analyse(&x, 8000.0, &one_block(n, Window::Rectangular, Amplitude::Psd)).unwrap();
    let total: f64 = a.spectrum.iter().sum::<f64>() * a.df;
    let ms = x.iter().map(|v| v * v).sum::<f64>() / n as f64;
    assert!(close(total, ms, 1e-9), "{total} vs {ms}");
    assert!(close(a.enbw, a.df, 1e-12));
}

#[test]
fn the_psd_of_noise_is_its_variance_per_hertz_with_any_window() {
    let fs = 10_000.0;
    let signal = Signal { sample_rate: fs, seconds: 20.0, tones: vec![], noise: 0.5 };
    let x = signal.samples();
    for window in Window::ALL {
        let s = Settings { size: 512, window, weighting: Weighting::Z, overlap: 50.0, amplitude: Amplitude::Psd };
        let a = analyse(&x, fs, &s).unwrap();
        let inner = &a.spectrum[1..a.spectrum.len() - 1];
        let mean = inner.iter().sum::<f64>() / inner.len() as f64;
        // one-sided: the variance 0.25 spread over fs/2
        let want = 0.25 / (fs / 2.0);
        assert!(close(mean, want, 0.05), "{window:?}: {mean} vs {want}");
    }
}

#[test]
fn the_side_lobes_of_each_window_are_as_named() {
    let n = 256;
    for window in Window::ALL {
        let w = window.coefficients(n);
        // the transform of the window, 32 points per bin, out to 64 bins
        let mag = |f: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (k, v) in w.iter().enumerate() {
                let a = -2.0 * PI * f * k as f64 / n as f64;
                re += v * a.cos();
                im += v * a.sin();
            }
            (re * re + im * im).sqrt()
        };
        let db: Vec<f64> = (0..64 * 32).map(|i| 20.0 * (mag(i as f64 / 32.0) / mag(0.0)).log10()).collect();
        let first_min = (1..db.len() - 1).find(|&i| db[i] <= db[i - 1] && db[i] <= db[i + 1]).unwrap();
        let side = db[first_min..].iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        assert!((side - window.side_lobe_db()).abs() < 1.0, "{window:?}: {side:.2} dB, named {}", window.side_lobe_db());
    }
    assert_eq!(Window::Hanning.label(), "Hanning (-31dB)");
}

#[test]
fn a_and_c_weighting_match_the_table_of_the_standard() {
    // IEC 61672-1, table 3 (nominal frequencies), to the 0.1 dB of the table
    let table = [
        (31.5, -39.4, -3.0),
        (63.0, -26.2, -0.8),
        (125.0, -16.1, -0.2),
        (250.0, -8.6, 0.0),
        (500.0, -3.2, 0.0),
        (1000.0, 0.0, 0.0),
        (2000.0, 1.2, -0.2),
        (4000.0, 1.0, -0.8),
        (8000.0, -1.1, -3.0),
        (16000.0, -6.6, -8.5),
    ];
    for (f, a, c) in table {
        // the table is at the exact base-ten frequencies of which these are the nominal names
        let exact = 1000.0 * 10f64.powf((f / 1000.0f64).log2().round() * 0.3);
        assert!((Weighting::A.gain_db(exact) - a).abs() < 0.1, "A at {f}: {}", Weighting::A.gain_db(exact));
        assert!((Weighting::C.gain_db(exact) - c).abs() < 0.1, "C at {f}: {}", Weighting::C.gain_db(exact));
        assert_eq!(Weighting::Z.gain_db(exact), 0.0);
    }
    assert_eq!(Weighting::A.gain(0.0), 0.0);
}

#[test]
fn the_weighting_is_applied_to_each_bin() {
    let (n, fs) = (1024, 8192.0);
    let signal = Signal {
        sample_rate: fs,
        seconds: 1.0,
        tones: vec![Tone { from_hz: 128.0, to_hz: 128.0, amplitude: 1.0 }],
        noise: 0.0,
    };
    let x = signal.samples();
    let mut s = one_block(n, Window::Hanning, Amplitude::Peak);
    let z = analyse(&x, fs, &s).unwrap();
    s.weighting = Weighting::A;
    let a = analyse(&x, fs, &s).unwrap();
    let bin = 16; // 128 Hz at 8 Hz per bin
    assert!(close(a.spectrum[bin], z.spectrum[bin] * Weighting::A.gain(128.0), 1e-12));
    assert_eq!(a.spectrum[0], 0.0);
}

#[test]
fn blocks_step_by_the_overlap_and_are_timed_at_their_middle() {
    let fs = 1000.0;
    let x = vec![0.0; 1000];
    for overlap in [0.0, 50.0, 75.0, 90.0, 99.0] {
        let s = Settings { size: 128, overlap, ..Settings::default() };
        assert_eq!(s.step(), (128.0 * (1.0 - overlap.min(90.0) / 100.0)).round() as usize);
        let a = analyse(&x, fs, &s).unwrap();
        assert_eq!(a.blocks.len(), (1000 - 128) / s.step() + 1, "overlap {overlap}");
        assert_eq!(a.times[0], 0.064);
        assert!(close(a.times[1] - a.times[0], s.step() as f64 / fs, 1e-12));
    }
}

#[test]
fn the_average_is_of_the_powers_of_the_blocks() {
    let fs = 1000.0;
    let x = Signal { sample_rate: fs, seconds: 1.0, tones: vec![], noise: 1.0 }.samples();
    let s = Settings { size: 64, overlap: 0.0, amplitude: Amplitude::Peak, ..Settings::default() };
    let a = analyse(&x, fs, &s).unwrap();
    for k in [0, 5, 32] {
        let mean_square = a.blocks.iter().map(|b| b[k] * b[k]).sum::<f64>() / a.blocks.len() as f64;
        assert!(close(a.spectrum[k], mean_square.sqrt(), 1e-12));
    }
}

#[test]
fn a_sweep_moves_up_in_the_spectrogram() {
    let signal = Signal {
        sample_rate: 8000.0,
        seconds: 2.0,
        tones: vec![Tone { from_hz: 100.0, to_hz: 3000.0, amplitude: 1.0 }],
        noise: 0.0,
    };
    let a = analyse(&signal.samples(), 8000.0, &Settings { size: 256, ..Settings::default() }).unwrap();
    let peak = |b: &Vec<f64>| (0..b.len()).max_by(|&i, &j| b[i].total_cmp(&b[j])).unwrap();
    let bins: Vec<usize> = a.blocks.iter().map(peak).collect();
    assert!(bins.windows(2).all(|w| w[1] >= w[0]), "{bins:?}");
    // the frequency at the middle of each block, within a bin
    for (b, t) in bins.iter().zip(&a.times) {
        let f = 100.0 + 2900.0 * t / 2.0;
        assert!((*b as f64 * a.df - f).abs() <= a.df, "{t} s: bin {b}, {f} Hz");
    }
}

#[test]
fn a_signal_shorter_than_a_block_or_an_odd_size_is_refused() {
    let s = Settings { size: 1024, ..Settings::default() };
    assert_eq!(analyse(&[0.0; 100], 1.0, &s), Err(SpectrumError::TooShort { samples: 100, size: 1024 }));
    assert!(matches!(analyse(&[0.0; 2000], 1.0, &Settings { size: 1001, ..s }), Err(SpectrumError::Size(1001))));
}

#[test]
fn the_reduced_grid_keeps_the_greatest_value_of_each_cell() {
    let blocks: Vec<Vec<f64>> = (0..5).map(|r| (0..7).map(|c| (r * 10 + c) as f64).collect()).collect();
    let (c, r, cells) = reduce(&blocks, 3, 2);
    // 7 bins by 3 = 3 per column, so 3 columns; 5 blocks by 2 = 3 per row, so 2 rows
    assert_eq!((c, r), (3, 2));
    assert_eq!(cells, vec![22.0, 25.0, 26.0, 42.0, 45.0, 46.0]);
    assert_eq!(reduce(&blocks, 100, 100), (7, 5, blocks.concat()));
    assert_eq!(reduce(&[], 3, 2), (0, 0, vec![]));
}

#[test]
fn the_test_signal_is_repeatable_and_its_noise_has_the_rms_asked_for() {
    let s = Signal { sample_rate: 48_000.0, seconds: 1.0, tones: vec![], noise: 0.1 };
    let x = s.samples();
    assert_eq!(x, s.samples());
    let rms = (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt();
    assert!(close(rms, 0.1, 0.01), "{rms}");
    assert_eq!(Signal::default().samples().len(), 96_000);
}

#[test]
fn the_default_signal_shows_the_small_tone_with_hanning_and_hides_it_with_no_window() {
    // the reason for the default (D158): the window choice makes a visible difference
    let signal = Signal::default();
    let x = signal.samples();
    let level = |window| {
        let a = analyse(&x, signal.sample_rate, &Settings { window, ..Settings::default() }).unwrap();
        let k = (5000.0 / a.df).round() as usize;
        let at = Amplitude::Peak.db(a.spectrum[k - 1..=k + 1].iter().cloned().fold(0.0, f64::max));
        let around = Amplitude::Peak.db(a.spectrum[k - 40..k - 10].iter().cloned().fold(0.0, f64::max));
        at - around
    };
    assert!(level(Window::Hanning) > 15.0, "Hanning: {:.1} dB above its neighbours", level(Window::Hanning));
    assert!(level(Window::Rectangular) < 3.0, "Rectangular: {:.1} dB above its neighbours", level(Window::Rectangular));
}

#[test]
fn log_columns_cover_every_bin_from_one_in_order_at_equal_log_widths() {
    for (bins, cols) in [(33, 1024), (2049, 1024), (32769, 1024), (5, 3)] {
        let columns = log_columns(bins, cols);
        assert_eq!(columns.len(), cols);
        assert_eq!(columns[0].start, 1, "bin 0 (0 Hz) is left out");
        assert_eq!(columns[cols - 1].end, bins);
        for w in columns.windows(2) {
            assert!(!w[0].is_empty());
            // in order, no bin skipped; a bin wider than a column repeats in the next
            assert!(w[1].start == w[0].end || w[1] == w[0] || (w[1].start == w[0].end - 1 && w[1].len() == 1), "{w:?}");
        }
        let (lo, hi) = log_edges(bins);
        // each column is the bins whose centre is in its log span, or the one under its middle
        for (i, c) in columns.iter().enumerate() {
            let a = lo * (hi / lo).powf(i as f64 / cols as f64);
            let b = lo * (hi / lo).powf((i + 1) as f64 / cols as f64);
            for k in c.clone() {
                assert!((k as f64 >= a - 0.5 && (k as f64) < b + 0.5), "column {i} [{a:.3}, {b:.3}) has bin {k}");
            }
        }
    }
    assert!(log_columns(1, 10).is_empty());
}

#[test]
fn a_log_grid_keeps_the_greatest_value_of_its_bins() {
    let blocks: Vec<Vec<f64>> = (0..4).map(|r| (0..9).map(|k| (r * 100 + k) as f64).collect()).collect();
    let columns = vec![1..2, 2..5, 5..9];
    let (c, r, cells) = reduce_columns(&blocks, &columns, 2);
    assert_eq!((c, r), (3, 2));
    assert_eq!(cells, vec![101.0, 104.0, 108.0, 301.0, 304.0, 308.0]);
    // a narrow line at a high bin is in the last column of a log grid of a long block
    let mut wide = vec![vec![0.0; 2049]];
    wide[0][2000] = 1.0;
    let (_, _, cells) = reduce_columns(&wide, &log_columns(2049, 64), 1);
    assert_eq!(cells.iter().filter(|&&v| v == 1.0).count(), 1);
}
