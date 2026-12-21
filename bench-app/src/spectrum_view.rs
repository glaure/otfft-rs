//! The *Spectrum* view of the window (UI-29, D158): the FFT settings of a measuring channel and a test
//! signal on the left, the averaged spectrum and the spectrogram they give in the middle. The transforms
//! run on a thread of their own (`otfft_bench_core::spectrum`), so the window keeps drawing while a long
//! signal is analysed; a change of a setting starts the next analysis when the running one is done.

use crate::style::{self, Tone, hint, lib_color, section, status};
use egui::{Color32, ColorImage, TextureHandle, TextureOptions};
use egui_plot::{GridInput, GridMark, HoverPosition, Line, Plot, PlotImage, PlotPoint, PlotPoints};
use otfft_bench_core::spectrum::{
    Amplitude, Analysis, MAX_OVERLAP, SIZES, Settings, Signal, SpectrumError, Tone as SignalTone, Weighting, Window,
    analyse, log_columns, log_edges, reduce, reduce_columns,
};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// The sample rates offered.
const RATES: [f64; 6] = [8_000.0, 16_000.0, 44_100.0, 48_000.0, 96_000.0, 192_000.0];
/// The longest signal in seconds.
const MAX_SECONDS: f64 = 10.0;
/// The spectrogram is drawn from at most this many columns (bins) and rows (blocks).
const IMAGE_COLS: usize = 1024;
const IMAGE_ROWS: usize = 512;

type Input = (Settings, Signal);
type Output = (Input, Result<Arc<Analysis>, SpectrumError>);

/// The spectrogram as drawn: the reduced grid in dB and its texture.
struct Picture {
    cols: usize,
    rows: usize,
    /// Cells in dB, row 0 the first block.
    db: Vec<f64>,
    top_db: f64,
    texture: TextureHandle,
    /// The range, the theme and the axis (log or not) the texture was made for.
    key: (u32, bool, bool),
}

pub struct SpectrumView {
    settings: Settings,
    signal: Signal,
    /// The spectrum in dB (the spectrogram is always in dB).
    db: bool,
    /// A logarithmic frequency axis, for both diagrams.
    log: bool,
    /// The span of the spectrogram's colours below its greatest value, in dB.
    range_db: f64,
    /// The last finished analysis and what it was made from.
    done: Option<Output>,
    /// The analysis on its thread, if one runs.
    running: Option<Receiver<Output>>,
    picture: Option<Picture>,
}

impl Default for SpectrumView {
    fn default() -> Self {
        SpectrumView {
            settings: Settings::default(),
            signal: Signal::default(),
            db: true,
            log: false,
            range_db: 100.0,
            done: None,
            running: None,
            picture: None,
        }
    }
}

impl SpectrumView {
    /// The analysis that fits the settings shown, if it is there.
    fn current(&self) -> Option<&Result<Arc<Analysis>, SpectrumError>> {
        self.done.as_ref().filter(|(input, _)| input.0 == self.settings && input.1 == self.signal).map(|(_, r)| r)
    }

    /// Takes a finished analysis and starts the next one when the settings changed (one at a time).
    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.running
            && let Ok(out) = rx.try_recv()
        {
            self.running = None;
            self.done = Some(out);
            self.picture = None;
        }
        if self.running.is_none() && self.current().is_none() {
            let input = (self.settings, self.signal.clone());
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let x = input.1.samples();
                let result = analyse(&x, input.1.sample_rate, &input.0).map(Arc::new);
                // the window may be gone; then nobody waits for it
                let _ = tx.send((input, result));
                ctx.request_repaint();
            });
            self.running = Some(rx);
        }
    }

    /// Whether an analysis is still to come for what is shown (for the tests).
    #[cfg(test)]
    fn is_busy(&self) -> bool {
        self.running.is_some()
    }

    /// The left panel: the FFT settings and the signal.
    pub fn settings_panel(&mut self, ui: &mut egui::Ui) {
        self.poll(ui.ctx());
        section(ui, "FFT settings", |ui| {
            let s = &mut self.settings;
            egui::Grid::new("fft_settings").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Data size");
                egui::ComboBox::from_id_salt("size").selected_text(format!("{} samples", s.size)).show_ui(ui, |ui| {
                    for n in SIZES {
                        ui.selectable_value(&mut s.size, n, format!("{n} samples"));
                    }
                });
                ui.end_row();
                ui.label("Window type");
                egui::ComboBox::from_id_salt("window").selected_text(s.window.label()).show_ui(ui, |ui| {
                    for w in Window::ALL {
                        ui.selectable_value(&mut s.window, w, w.label());
                    }
                });
                ui.end_row();
                ui.label("Frequency weighting");
                egui::ComboBox::from_id_salt("weighting").selected_text(s.weighting.label()).show_ui(ui, |ui| {
                    for w in Weighting::ALL {
                        ui.selectable_value(&mut s.weighting, w, w.label());
                    }
                });
                ui.end_row();
                ui.label("Overlap");
                ui.add(egui::DragValue::new(&mut s.overlap).range(0.0..=MAX_OVERLAP).speed(1.0).suffix(" %"));
                ui.end_row();
                ui.label("Amplitude spectrum");
                egui::ComboBox::from_id_salt("amplitude").selected_text(s.amplitude.label()).show_ui(ui, |ui| {
                    for a in Amplitude::ALL {
                        ui.selectable_value(&mut s.amplitude, a, a.label());
                    }
                });
                ui.end_row();
                ui.label("Scale");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.db, true, "dB");
                    ui.radio_value(&mut self.db, false, "Linear");
                });
                ui.end_row();
                ui.label("Frequency axis");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut self.log, false, "Linear");
                    ui.radio_value(&mut self.log, true, "Log");
                });
                ui.end_row();
            });
            let fs = self.signal.sample_rate;
            let n = self.settings.size as f64;
            hint(
                ui,
                &format!(
                    "Δf {}  ·  block {}  ·  step {} samples",
                    style::frequency(fs / n),
                    style::time(n / fs * 1e9),
                    self.settings.step()
                ),
            );
        });
        section(ui, "Signal", |ui| {
            let g = &mut self.signal;
            let nyquist = g.sample_rate / 2.0;
            egui::Grid::new("signal").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label("Sample rate");
                egui::ComboBox::from_id_salt("rate").selected_text(style::frequency(g.sample_rate)).show_ui(ui, |ui| {
                    for r in RATES {
                        ui.selectable_value(&mut g.sample_rate, r, style::frequency(r));
                    }
                });
                ui.end_row();
                ui.label("Length");
                ui.add(egui::DragValue::new(&mut g.seconds).range(0.01..=MAX_SECONDS).speed(0.05).max_decimals(2).suffix(" s"));
                ui.end_row();
                ui.label("Noise RMS");
                ui.add(egui::DragValue::new(&mut g.noise).range(0.0..=10.0).speed(1e-4).max_decimals(6));
                ui.end_row();
            });
            ui.add_space(4.0);
            hint(ui, "Tones: from, to (a sweep when they differ), amplitude");
            let mut remove = None;
            egui::Grid::new("tones").num_columns(4).spacing([6.0, 6.0]).show(ui, |ui| {
                for (i, t) in g.tones.iter_mut().enumerate() {
                    for v in [&mut t.from_hz, &mut t.to_hz] {
                        ui.add(egui::DragValue::new(v).range(0.0..=nyquist).speed(10.0).max_decimals(1).suffix(" Hz"));
                    }
                    ui.add(egui::DragValue::new(&mut t.amplitude).range(0.0..=10.0).speed(1e-3).max_decimals(6));
                    if ui.small_button("✕").on_hover_text("Remove this tone").clicked() {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
            if let Some(i) = remove {
                g.tones.remove(i);
            }
            // a lower sample rate leaves no tone above the new Nyquist frequency
            for t in &mut g.tones {
                t.from_hz = t.from_hz.min(nyquist);
                t.to_hz = t.to_hz.min(nyquist);
            }
            ui.horizontal(|ui| {
                if ui.button("Add tone").clicked() {
                    g.tones.push(SignalTone { from_hz: nyquist / 4.0, to_hz: nyquist / 4.0, amplitude: 0.1 });
                }
                if ui.button("Reset").on_hover_text("The settings and the signal the view starts with").clicked() {
                    self.settings = Settings::default();
                    *g = Signal::default();
                }
            });
            hint(ui, &format!("{} samples, the noise from a fixed seed", g.len()));
        });
        self.poll(ui.ctx());
    }

    /// The middle: the spectrum above, the spectrogram below, on one frequency axis.
    pub fn diagrams(&mut self, ui: &mut egui::Ui) {
        // the analysis of the settings shown, or the last one until that is there
        let (s, fs, analysis) = match (self.current(), &self.done) {
            (Some(Err(e)), _) => {
                status(ui, Tone::Warn, &e.to_string());
                return;
            }
            (_, Some(((s, signal), Ok(a)))) => (*s, signal.sample_rate, Arc::clone(a)),
            _ => {
                ui.centered_and_justified(|ui| hint(ui, "Computing the spectrum."));
                return;
            }
        };
        let dark = ui.visuals().dark_mode;
        let busy = self.running.is_some();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Spectrum").strong());
            hint(
                ui,
                &format!(
                    "{}, {} of {} blocks  ·  {}  ·  {}{}",
                    s.amplitude.label(),
                    if s.amplitude == Amplitude::Psd { "power average" } else { "RMS average" },
                    analysis.blocks.len(),
                    s.window.name(),
                    match s.weighting {
                        Weighting::Z => "no weighting".to_string(),
                        w => format!("{}-weighted", w.label()),
                    },
                    if busy { "  ·  updating" } else { "" }
                ),
            );
        });
        // the plots' x is the frequency, or its log10 on a log axis; each axis has its own plots and link, so
        // the bounds of one are not taken for the other's
        let log = self.log;
        let axis = if log { "log" } else { "linear" };
        let link = egui::Id::unique(("spectrum_frequency_axis", axis));
        let hz = move |x: f64| if log { 10f64.powf(x) } else { x };
        let a = s.amplitude;
        let db = self.db;
        let value = move |v: f64| if db { a.db(v) } else { v };
        let unit = a.unit(db);
        let points: Vec<[f64; 2]> = analysis
            .spectrum
            .iter()
            .enumerate()
            // 0 Hz has no place on a log axis
            .skip(usize::from(log))
            .map(|(k, &v)| {
                let f = k as f64 * analysis.df;
                [if log { f.log10() } else { f }, value(v)]
            })
            .collect();
        // the x of the edges of the spectrogram's image, which both diagrams start with
        let fmax = (analysis.spectrum.len() - 1) as f64 * analysis.df;
        let (f0, f1) = if log {
            let (lo, hi) = log_edges(analysis.spectrum.len());
            ((lo * analysis.df).log10(), (hi * analysis.df).log10())
        } else {
            (-analysis.df / 2.0, fmax + analysis.df / 2.0)
        };
        let half = ((ui.available_height() - 60.0) / 2.0).max(120.0);
        let mut plot = frequency_axis(Plot::new(("spectrum", axis)), log, (f0, f1))
            .height(half)
            .link_axis(link, [true, false])
            .y_axis_label(unit)
            .label_formatter(move |pos| match pos {
                HoverPosition::NearDataPoint { position, .. } => {
                    Some(format!("{}\n{:.4} {unit}", style::frequency(hz(position.x)), position.y))
                }
                HoverPosition::Elsewhere { .. } => None,
            });
        let mut points = points;
        if db {
            // nothing drawn below 160 dB under the top, so a bin of zero (the DC bin with A weighting) does
            // not stretch the axis to -3000 dB
            let top = points.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
            let floor = top - 160.0;
            for p in &mut points {
                p[1] = p[1].max(floor);
            }
            let low = points.iter().map(|p| p[1]).fold(top, f64::min);
            plot = plot.default_y_bounds(low - 5.0, top + 5.0);
        }
        plot.show(ui, |plot| {
            plot.line(Line::new("spectrum", PlotPoints::from(points)).color(lib_color("otfft-rs", dark)).width(1.5));
        });

        // the spectrogram
        let surface = ui.visuals().extreme_bg_color;
        let key = (self.range_db.round() as u32, dark, log);
        if self.picture.as_ref().is_none_or(|p| p.key != key) {
            self.picture = Some(picture_of(ui.ctx(), &analysis, a, key, surface));
        }
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Spectrogram").strong());
            ui.label("Range");
            ui.add(egui::DragValue::new(&mut self.range_db).range(20.0..=200.0).speed(1.0).suffix(" dB"));
            if let Some(p) = &self.picture {
                legend(ui, p.top_db - self.range_db, p.top_db, a.unit(true), dark, surface);
            }
        });
        let Some(p) = &self.picture else { return };
        let dt = if analysis.times.len() > 1 { analysis.times[1] - analysis.times[0] } else { s.size as f64 / fs };
        let (t0, t1) = (analysis.times[0] - dt / 2.0, analysis.times[analysis.times.len() - 1] + dt / 2.0);
        let (cols, rows, cells, unit_db) = (p.cols, p.rows, &p.db, a.unit(true));
        frequency_axis(Plot::new(("spectrogram", axis)), log, (f0, f1))
            .height((ui.available_height() - 8.0).max(120.0))
            .link_axis(link, [true, false])
            .y_axis_label("time")
            .y_axis_formatter(|m, _| if m.value >= 0.0 { format!("{:.2} s", m.value) } else { String::new() })
            .allow_drag([true, false])
            .allow_zoom([true, false])
            .label_formatter(move |pos| {
                let pos = match pos {
                    HoverPosition::NearDataPoint { position, .. } | HoverPosition::Elsewhere { position } => position,
                };
                let c = ((pos.x - f0) / (f1 - f0) * cols as f64).floor();
                let r = ((pos.y - t0) / (t1 - t0) * rows as f64).floor();
                if c < 0.0 || r < 0.0 || c >= cols as f64 || r >= rows as f64 {
                    return None;
                }
                let v = cells[r as usize * cols + c as usize];
                Some(format!("{}\n{:.3} s\n{v:.1} {unit_db}", style::frequency(hz(pos.x)), pos.y))
            })
            .show(ui, |plot| {
                plot.image(PlotImage::new(
                    "spectrogram",
                    p.texture.id(),
                    PlotPoint::new((f0 + f1) / 2.0, (t0 + t1) / 2.0),
                    [(f1 - f0) as f32, (t1 - t0) as f32],
                ));
            });
    }

}

/// The spectrogram of `a` as a texture: the blocks reduced to at most `IMAGE_COLS` by `IMAGE_ROWS` (on a log
/// axis, `IMAGE_COLS` columns of equal log width), in dB of `amp`, coloured from the surface (the range of `key`
/// below the greatest value, and less) to the strongest step.
fn picture_of(ctx: &egui::Context, a: &Analysis, amp: Amplitude, key: (u32, bool, bool), surface: Color32) -> Picture {
    let (range, dark, log) = (key.0 as f64, key.1, key.2);
    let (cols, rows, cells) = if log {
        reduce_columns(&a.blocks, &log_columns(a.spectrum.len(), IMAGE_COLS), IMAGE_ROWS)
    } else {
        reduce(&a.blocks, IMAGE_COLS, IMAGE_ROWS)
    };
    let db: Vec<f64> = cells.iter().map(|&v| amp.db(v)).collect();
    let top_db = db.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    // the first block at the bottom: the image's first row is the last block
    let pixels = (0..rows)
        .rev()
        .flat_map(|r| db[r * cols..(r + 1) * cols].iter())
        .map(|&v| style::heat((v - (top_db - range)) / range, dark, surface))
        .collect();
    let image = ColorImage::new([cols, rows], pixels);
    let texture = ctx.load_texture("spectrogram", image, TextureOptions::NEAREST);
    Picture { cols, rows, db, top_db, texture, key }
}

/// The frequency axis of both diagrams: hertz, or on a log axis log10 of hertz with lines at 1, 2 and 5 of each
/// decade (the decades stronger) and the frequencies written in hertz, from `x0` to `x1` at first; and a y axis
/// of the same width.
fn frequency_axis(plot: Plot<'_>, log: bool, (x0, x1): (f64, f64)) -> Plot<'_> {
    // the same start and the same width of the y axis for both, so their frequencies line up (unless a label
    // is wider still); each fitting its own data would not, as the link only acts once one is dragged or zoomed
    let plot = plot.x_axis_label("frequency").default_x_bounds(x0, x1).y_axis_min_width(80.0);
    if !log {
        return plot.x_axis_formatter(|m, _| if m.value >= 0.0 { style::frequency(m.value) } else { String::new() });
    }
    plot.x_grid_spacer(log_marks).x_axis_formatter(|m, _| style::frequency(10f64.powf(m.value)))
}

/// Grid marks of a log10 axis: every decade, and 2 and 5 of each with a smaller step so they are drawn fainter
/// (and their labels only when there is room).
fn log_marks(input: GridInput) -> Vec<GridMark> {
    let (lo, hi) = input.bounds;
    if !(lo.is_finite() && hi.is_finite()) || hi - lo > 12.0 {
        return Vec::new();
    }
    let mut marks = Vec::new();
    for e in lo.floor() as i32..=hi.ceil() as i32 {
        for (m, step) in [(1.0f64, 1.0), (2.0, 0.3), (5.0, 0.3)] {
            let value = e as f64 + m.log10();
            if (lo..=hi).contains(&value) {
                marks.push(GridMark { value, step_size: step });
            }
        }
    }
    marks
}

/// The colours of the spectrogram, from `lo` to `hi` dB, as a strip with its two ends named.
fn legend(ui: &mut egui::Ui, lo: f64, hi: f64, unit: &str, dark: bool, surface: Color32) {
    hint(ui, &format!("{lo:.0}"));
    let (rect, _) = ui.allocate_exact_size(egui::vec2(120.0, 12.0), egui::Sense::hover());
    let steps = 48;
    for i in 0..steps {
        let x0 = rect.left() + rect.width() * i as f32 / steps as f32;
        let x1 = rect.left() + rect.width() * (i + 1) as f32 / steps as f32;
        let r = egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x1, rect.bottom()));
        ui.painter().rect_filled(r, 0.0, style::heat((i as f64 + 0.5) / steps as f64, dark, surface));
    }
    ui.painter().rect_stroke(rect, 0.0, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
    hint(ui, &format!("{hi:.0} {unit}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(view: &mut SpectrumView, ctx: &egui::Context) {
        style::apply(ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::Panel::left("setup").show(ui, |ui| view.settings_panel(ui));
            egui::CentralPanel::default().show(ui, |ui| view.diagrams(ui));
        });
        out.textures_delta.clear();
    }

    /// Draws until the analysis for the settings shown is there.
    fn settle(view: &mut SpectrumView, ctx: &egui::Context) {
        let start = std::time::Instant::now();
        frame(view, ctx);
        while view.is_busy() || view.current().is_none() {
            assert!(start.elapsed().as_secs() < 30, "the analysis did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
            frame(view, ctx);
        }
        frame(view, ctx);
    }

    #[test]
    fn the_view_draws_the_spectrum_of_the_default_signal() {
        let ctx = egui::Context::default();
        let mut view = SpectrumView::default();
        settle(&mut view, &ctx);
        let Some(Ok(a)) = view.current() else { panic!("no analysis") };
        // the 1 kHz tone of amplitude 1 sits near bin 1000 / Δf, read at about 1 by the Hanning window
        let k = (1000.0 / a.df).round() as usize;
        let peak = a.spectrum[k - 2..=k + 2].iter().cloned().fold(0.0, f64::max);
        assert!((0.8..=1.05).contains(&peak), "{peak}");
        let p = view.picture.as_ref().expect("a spectrogram");
        assert!(p.cols <= IMAGE_COLS && p.rows <= IMAGE_ROWS && p.cols > 0 && p.rows > 0);
    }

    #[test]
    fn every_setting_gives_a_spectrum_that_draws() {
        let ctx = egui::Context::default();
        let mut view = SpectrumView { signal: Signal { seconds: 0.5, ..Signal::default() }, ..SpectrumView::default() };
        for window in Window::ALL {
            for amplitude in Amplitude::ALL {
                view.settings.window = window;
                view.settings.amplitude = amplitude;
                view.settings.weighting = Weighting::ALL[amplitude as usize % 3];
                view.db = !view.db;
                settle(&mut view, &ctx);
                assert!(matches!(view.current(), Some(Ok(_))), "{window:?} {amplitude:?}");
            }
        }
        for size in [64, 65536] {
            view.settings.size = size;
            settle(&mut view, &ctx);
        }
        // 65536 samples are more than half a second at 48 kHz
        assert!(matches!(view.current(), Some(Err(SpectrumError::TooShort { .. }))));
    }

    #[test]
    fn the_spectrogram_is_coloured_again_for_a_new_range_or_theme() {
        let ctx = egui::Context::default();
        let mut view = SpectrumView::default();
        settle(&mut view, &ctx);
        let first = view.picture.as_ref().unwrap().key;
        view.range_db = 60.0;
        frame(&mut view, &ctx);
        assert_eq!(view.picture.as_ref().unwrap().key, (60, first.1, false));
        ctx.set_theme(if first.1 { egui::Theme::Light } else { egui::Theme::Dark });
        frame(&mut view, &ctx);
        assert_eq!(view.picture.as_ref().unwrap().key, (60, !first.1, false));
        view.log = true;
        frame(&mut view, &ctx);
        let p = view.picture.as_ref().unwrap();
        assert_eq!(p.key, (60, !first.1, true));
        assert_eq!(p.cols, IMAGE_COLS, "a log axis has columns of equal log width");
    }

    #[test]
    fn a_change_while_an_analysis_runs_is_analysed_after_it() {
        let ctx = egui::Context::default();
        let mut view = SpectrumView::default();
        // the first analysis is started, and may even be done within the frame
        frame(&mut view, &ctx);
        assert!(view.done.is_some() || view.is_busy());
        view.settings.size = 1024;
        settle(&mut view, &ctx);
        let Some(Ok(a)) = view.current() else { panic!("no analysis") };
        assert_eq!(a.spectrum.len(), 513);
    }

    #[test]
    fn the_log_axis_has_lines_at_one_two_and_five_of_each_decade() {
        let marks = log_marks(GridInput { bounds: (1.5, 3.2), base_step_size: 0.01 });
        let hz: Vec<f64> = marks.iter().map(|m| (10f64.powf(m.value) * 1e6).round() / 1e6).collect();
        assert_eq!(hz, vec![50.0, 100.0, 200.0, 500.0, 1000.0]);
        assert!(marks.iter().all(|m| m.step_size == if m.value.fract() == 0.0 { 1.0 } else { 0.3 }));
        assert!(log_marks(GridInput { bounds: (f64::NEG_INFINITY, 3.0), base_step_size: 0.01 }).is_empty());
    }

    #[test]
    fn the_log_axis_draws_with_every_data_size() {
        let ctx = egui::Context::default();
        let mut view = SpectrumView { log: true, signal: Signal { seconds: 1.5, ..Signal::default() }, ..SpectrumView::default() };
        for size in SIZES {
            view.settings.size = size;
            settle(&mut view, &ctx);
            assert!(matches!(view.current(), Some(Ok(_))), "{size}");
        }
    }
}
