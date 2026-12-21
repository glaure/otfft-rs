//! The one look of the window (UI-24, D88): names and colours of the libraries, the status tones, the
//! number formats, and the building blocks every part of the window is drawn with (sections, status
//! lines, dialogs). A part of the window does not pick a colour, a unit or a library name itself.

use egui::{Color32, RichText, Ui};
use otfft_bench_core::run::{CPP, FFTW};

/// Width of every dialog.
pub const DIALOG_WIDTH: f32 = 560.0;
/// Height of every chart.
pub const CHART_HEIGHT: f32 = 300.0;

/// Sets spacing and text sizes for the light and the dark theme (the window follows the system's).
pub fn apply(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        use egui::{FontFamily::Proportional, FontId, TextStyle};
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.text_styles.insert(TextStyle::Heading, FontId::new(20.0, Proportional));
        s.text_styles.insert(TextStyle::Body, FontId::new(14.0, Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.0, Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, Proportional));
        s.text_styles.insert(TextStyle::Monospace, FontId::new(13.0, egui::FontFamily::Monospace));
        let dark = s.visuals.dark_mode;
        s.visuals.error_fg_color = Tone::Error.color(dark);
        s.visuals.warn_fg_color = Tone::Warn.color(dark);
    });
}

/// The name a library has in the window, from its name in the profile.
pub fn lib_name(id: &str) -> &str {
    match id {
        "otfft-rs" => "otfft-rs",
        "rustfft" => "RustFFT",
        "realfft" => "realfft",
        CPP => "C++ OTFFT",
        FFTW => "FFTW",
        other => other,
    }
}

/// The colour of a library in every chart and table, light and dark (the default categorical palette
/// of the dataviz guidance, slots 1 to 4, checked on egui's surfaces). A library keeps its colour
/// whatever else is shown; RustFFT and `realfft` are one role, the Rust reference, and share theirs.
pub fn lib_color(id: &str, dark: bool) -> Color32 {
    let (light, dark_step) = match id {
        "otfft-rs" => (0x257de0, 0x338ced),
        "rustfft" | "realfft" => (0xf47230, 0xe76624),
        CPP => (0x00b894, 0x00a888),
        FFTW => (0xf2a600, 0xd28e05),
        _ => (0x666666, 0x9c9c9c),
    };
    hex(if dark { dark_step } else { light })
}

fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// A small square in a library's colour, next to its name in a table.
pub fn swatch(ui: &mut Ui, id: &str) {
    let color = lib_color(id, ui.visuals().dark_mode);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, color);
}

/// The state a message tells of. The colour is only on the icon; the text keeps the text colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Info,
    Ok,
    Warn,
    Error,
}

impl Tone {
    pub fn icon(self) -> &'static str {
        match self {
            Tone::Info => "ℹ",
            Tone::Ok => "✔",
            Tone::Warn => "⚠",
            Tone::Error => "✖",
        }
    }
    /// The status colours of the dataviz guidance (good, warning, critical); never a library's colour.
    pub fn color(self, dark: bool) -> Color32 {
        match self {
            Tone::Info => hex(if dark { 0x9c9c9c } else { 0x666666 }),
            Tone::Ok => hex(0x0aac23),
            Tone::Warn => hex(0xfbb315),
            Tone::Error => hex(0xdc3c3d),
        }
    }
}

/// A message with its tone. It reads as text (`contains`, `{}`), so callers and tests can look into it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub tone: Tone,
    pub text: String,
}

impl Note {
    pub fn new(tone: Tone, text: impl Into<String>) -> Self {
        Note { tone, text: text.into() }
    }
    pub fn clear(&mut self) {
        self.text.clear();
    }
    /// Draws it as a status line; nothing when it is empty.
    pub fn show(&self, ui: &mut Ui) {
        if !self.text.is_empty() {
            status(ui, self.tone, &self.text);
        }
    }
}

impl std::ops::Deref for Note {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl std::fmt::Display for Note {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// An icon in the tone's colour and the text beside it, wrapped.
pub fn status(ui: &mut Ui, tone: Tone, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(tone.icon()).color(tone.color(ui.visuals().dark_mode)));
        ui.label(text);
    });
}

/// Secondary text: descriptions and captions.
pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).weak());
}

/// A titled block of the window: the title, then the content in a frame.
pub fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(4.0);
    ui.label(RichText::new(title).strong());
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// The button of the action a part of the window is for (Start, Save, Download).
pub fn primary(ui: &mut Ui, enabled: bool, text: &str) -> bool {
    let fill = ui.visuals().selection.bg_fill;
    let button = egui::Button::new(RichText::new(text).strong().color(Color32::WHITE)).fill(fill);
    ui.add_enabled(enabled, button).clicked()
}

/// A dialog: same width and place for every one, not collapsible.
pub fn dialog(title: &str) -> egui::Window<'_> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .default_width(DIALOG_WIDTH)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
}

/// The last row of a dialog: its buttons at the right, the closing one last.
pub fn footer(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.add_space(4.0);
    ui.separator();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
}

/// A time per transform with a unit that keeps three significant digits: `812 ns`, `12.3 µs`, `4.56 ms`.
pub fn time(ns: f64) -> String {
    let (v, unit) = match ns {
        t if t < 1e3 => (t, "ns"),
        t if t < 1e6 => (t / 1e3, "µs"),
        t if t < 1e9 => (t / 1e6, "ms"),
        t => (t / 1e9, "s"),
    };
    let digits = if v >= 100.0 { 0 } else if v >= 10.0 { 1 } else { 2 };
    format!("{v:.digits$} {unit}")
}

/// A ratio of two times or a speed-up: `1.23×`.
pub fn ratio(r: f64) -> String {
    format!("{r:.2}×")
}

/// A length: a power of two as `2^k` from 2^10, where the digits get hard to read, else the number.
pub fn length(n: usize) -> String {
    if n.is_power_of_two() && n >= 1 << 10 { format!("2^{}", n.ilog2()) } else { n.to_string() }
}

/// A frequency with three significant digits: `812 Hz`, `1.00 kHz`, `12.3 kHz`.
pub fn frequency(hz: f64) -> String {
    let (v, unit) = if hz.abs() < 1e3 { (hz, "Hz") } else { (hz / 1e3, "kHz") };
    let digits = if v.abs() >= 100.0 || v == 0.0 { 0 } else if v.abs() >= 10.0 { 1 } else { 2 };
    format!("{v:.digits$} {unit}")
}

/// The sequential ramp of the spectrogram (UI-29): one hue, the blue of the dataviz guidance, from the
/// surface at `t = 0` (nothing) to its strongest step at `t = 1` (darkest on light, lightest on dark).
pub fn heat(t: f64, dark: bool, surface: Color32) -> Color32 {
    // steps 100, 300, 450, 600, 700 of the sequential blue
    const LIGHT: [u32; 5] = [0xcce3fd, 0x6aabf1, 0x257de0, 0x1757ac, 0x0e3d7e];
    let steps: Vec<Color32> = std::iter::once(surface)
        .chain(if dark { LIGHT.iter().rev().copied().map(hex).collect::<Vec<_>>() } else { LIGHT.map(hex).to_vec() })
        .collect();
    let x = t.clamp(0.0, 1.0) * (steps.len() - 1) as f64;
    let i = (x.floor() as usize).min(steps.len() - 2);
    let f = (x - i as f64) as f32;
    let (a, b) = (steps[i], steps[i + 1]);
    let mix = |p: u8, q: u8| (p as f32 + (q as f32 - p as f32) * f).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// The name of a transform kind for the window.
pub fn kind_name(kind: &str) -> &str {
    match kind {
        "complex" => "Complex",
        "real" => "Real",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_keep_three_digits_and_change_unit() {
        assert_eq!(time(8.123), "8.12 ns");
        assert_eq!(time(812.4), "812 ns");
        assert_eq!(time(12_345.0), "12.3 µs");
        assert_eq!(time(4_560_000.0), "4.56 ms");
        assert_eq!(time(45_000_000.0), "45.0 ms");
        assert_eq!(time(1.5e9), "1.50 s");
        assert_eq!(ratio(1.234), "1.23×");
    }

    #[test]
    fn lengths_are_powers_from_two_to_the_ten() {
        assert_eq!(length(512), "512");
        assert_eq!(length(1024), "2^10");
        assert_eq!(length(1 << 22), "2^22");
        assert_eq!(length(100_003), "100003");
    }

    #[test]
    fn every_library_of_a_profile_has_one_name_and_one_colour() {
        for id in ["otfft-rs", "rustfft", "realfft", CPP, FFTW] {
            assert_ne!(lib_name(id), "", "{id}");
            for dark in [false, true] {
                assert_ne!(lib_color(id, dark), lib_color("unknown", dark), "{id} has its own colour");
            }
        }
        assert_eq!(lib_name(CPP), "C++ OTFFT");
        assert_eq!(lib_color("rustfft", true), lib_color("realfft", true), "one role, one colour");
        let mut colours: Vec<_> = ["otfft-rs", "rustfft", CPP, FFTW].map(|l| lib_color(l, false)).to_vec();
        colours.dedup();
        assert_eq!(colours.len(), 4);
    }

    #[test]
    fn a_status_colour_is_never_a_library_colour() {
        for tone in [Tone::Ok, Tone::Warn, Tone::Error] {
            for id in ["otfft-rs", "rustfft", CPP, FFTW] {
                for dark in [false, true] {
                    assert_ne!(tone.color(dark), lib_color(id, dark));
                }
            }
        }
        let n = Note::new(Tone::Error, "cannot load");
        assert!(n.contains("load") && n.to_string() == "cannot load");
    }

    #[test]
    fn the_style_applies_to_both_themes() {
        let ctx = egui::Context::default();
        apply(&ctx);
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let s = ctx.style_of(theme);
            assert_eq!(s.visuals.error_fg_color, Tone::Error.color(s.visuals.dark_mode));
            assert_eq!(s.spacing.item_spacing, egui::vec2(8.0, 6.0));
        }
    }

    #[test]
    fn frequencies_keep_three_digits_and_change_unit() {
        assert_eq!(frequency(0.0), "0 Hz");
        assert_eq!(frequency(5.86), "5.86 Hz");
        assert_eq!(frequency(812.4), "812 Hz");
        assert_eq!(frequency(1000.0), "1.00 kHz");
        assert_eq!(frequency(12_345.0), "12.3 kHz");
    }

    #[test]
    fn the_heat_ramp_starts_at_the_surface_and_goes_one_way() {
        for (dark, surface) in [(false, Color32::from_gray(248)), (true, Color32::from_gray(27))] {
            assert_eq!(heat(0.0, dark, surface), surface);
            assert_eq!(heat(-1.0, dark, surface), surface);
            assert_eq!(heat(1.0, dark, surface), heat(2.0, dark, surface));
            // the lightness moves away from the surface's all the way (darker on light, lighter on dark)
            let l = |c: Color32| c.r() as u32 + c.g() as u32 + c.b() as u32;
            let ls: Vec<u32> = (0..=20).map(|i| l(heat(i as f64 / 20.0, dark, surface))).collect();
            assert!(ls.windows(2).all(|w| if dark { w[1] >= w[0] } else { w[1] <= w[0] }), "{dark}: {ls:?}");
        }
    }
}
