//! The window (UI-1): the machine in a header, the run and the libraries to compare with on the left, the
//! results as a chart and tables in the middle (UI-6), and saving and sending the profile in the status
//! bar (UI-11, UI-12). The measuring runs on its own thread (`otfft-bench-core`); the window only draws
//! and reads messages. Every part is drawn with the pieces of `style` (UI-24).

use crate::style::{self, Note, Tone, hint, lib_color, lib_name, section, status};
use egui::RichText;
use egui_plot::{Bar, BarChart, GridMark, HLine, HoverPosition, Legend, Line, Plot, PlotPoints, Points};
use otfft_bench_core::cpp::{Backend, Cpp};
use otfft_bench_core::custom::Custom;
use otfft_bench_core::fetch;
use otfft_bench_core::fftw::{self, Fftw};
use otfft_bench_core::kpi;
use otfft_bench_core::machine::MachineInfo;
use otfft_bench_core::profile::{Measurement, Profile, Settings};
use otfft_bench_core::run::{CPP, Event, FFTW, Job, Options, Preset, Progress, Scope, noisy_jobs, replace_noisy, run_live_scoped};
use otfft_bench_core::share;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

enum Msg {
    Progress(Progress),
    Measured(Vec<Measurement>),
    Done(Box<Profile>),
}

/// Answers of the thread that talks to the release page of the C++ project (UI-21).
enum FetchMsg {
    Plan(Result<fetch::Plan, String>),
    Done(Result<PathBuf, String>),
}

/// The *Get FFTW* dialog (UI-23).
#[derive(Default)]
struct GetFftw {
    open: bool,
    rx: Option<Receiver<Result<PathBuf, String>>>,
    status: Note,
}

/// The *Get C++ OTFFT* dialog (UI-21): what it is doing and what it found.
#[derive(Default)]
struct Get {
    open: bool,
    prerelease: bool,
    rx: Option<Receiver<FetchMsg>>,
    plan: Option<fetch::Plan>,
    status: Note,
}

/// What a file dialog is choosing: a library, or a saved profile to open (UI-25).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    Cpp,
    Fftw,
    Profile,
}

struct Running {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    progress: Option<Progress>,
    started: Instant,
    /// How long the whole run will take, estimated when the last length began.
    estimate: Option<Duration>,
    /// The measurements of the lengths that are finished, to show while the run goes. When the run
    /// repeats noisy rows, the profile being repaired.
    partial: Profile,
    /// The run measures the noisy rows of `partial` again (UI-5).
    repeat: bool,
    /// The rows replaced so far by a repeat.
    replaced: usize,
}

/// A loop (UI-28): the same run again and again until *Stop* is pressed; the scores of the runs so far.
struct LoopRuns {
    jobs: Vec<Job>,
    scores: Vec<f64>,
}

/// What the score popup says (UI-28).
enum Popup {
    /// The score of the run that just ended.
    Run(kpi::Score),
    /// The scores of the runs of a loop that was stopped.
    Loop(Vec<f64>),
}

/// The least, the mean and the greatest of the scores of a loop.
fn loop_stats(scores: &[f64]) -> Option<(f64, f64, f64)> {
    if scores.is_empty() {
        return None;
    }
    let min = scores.iter().copied().fold(f64::INFINITY, f64::min);
    let max = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some((min, scores.iter().sum::<f64>() / scores.len() as f64, max))
}

/// The short name of a preset, for the list.
fn preset_title(p: Preset) -> &'static str {
    match p {
        Preset::Quick => "Quick",
        Preset::Standard => "Standard",
        Preset::Profile => "Profile",
        Preset::Custom => "Custom",
    }
}

/// What a preset covers: its description without the name in front.
fn preset_detail(p: Preset) -> &'static str {
    let d = p.description();
    d.split_once(": ").map_or(d, |(_, rest)| rest)
}

/// What the window shows: the benchmark, or the frequency view (UI-29).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Benchmark,
    Spectrum,
}

pub struct App {
    machine: MachineInfo,
    mode: Mode,
    spectrum: crate::spectrum_view::SpectrumView,
    preset: Preset,
    /// The form of the *Custom* preset (UI-2).
    custom: Custom,
    /// Pin the measuring thread and raise its priority (D76); on by default.
    pin_and_raise: bool,
    /// The C++ OTFFT library to compare with, once loaded (UI-7, UI-20), and whether it is used.
    cpp: Option<Arc<Cpp>>,
    use_cpp: bool,
    /// The path the library is loaded from.
    cpp_path: String,
    cpp_message: Note,
    /// The file dialog, open on its own thread so the window keeps drawing.
    picking: Option<(Pick, Receiver<Option<PathBuf>>)>,
    get: Get,
    /// FFTW, if one was found or chosen (UI-7, UI-23), whether it is used, and what to tell the user.
    fftw: Option<Arc<Fftw>>,
    use_fftw: bool,
    fftw_message: Note,
    fftw_get: GetFftw,
    running: Option<Running>,
    /// Set while the *Loop* button's runs go on (UI-28).
    looping: Option<LoopRuns>,
    /// The loop has a run to start (a run ended and it was not stopped).
    loop_next: bool,
    popup: Option<Popup>,
    /// The scope and options of the last run, for repeating its noisy rows (UI-5).
    last_run: Option<(Scope, Options)>,
    profile: Option<Profile>,
    view: View,
    cancelled: bool,
    /// The text of the profile shown for review before it is written (UI-11).
    review: Option<String>,
    save_path: String,
    /// The file the results go to as CSV, while the export dialog is open (UI-6).
    csv_path: Option<String>,
    saved: Option<PathBuf>,
    /// The file the results on screen were opened from, not measured in this window (UI-25).
    opened: Option<PathBuf>,
    message: Note,
    /// A picture of the window to write and then close, for the documentation (UI-26).
    pub(crate) screenshot: Option<crate::shot::Screenshot>,
}

impl App {
    pub fn new() -> Self {
        App {
            machine: MachineInfo::detect(),
            mode: Mode::Benchmark,
            spectrum: Default::default(),
            preset: Preset::Quick,
            custom: Custom::default(),
            pin_and_raise: true,
            cpp: None,
            use_cpp: true,
            cpp_path: String::new(),
            cpp_message: Note::new(Tone::Info, "Not loaded."),
            picking: None,
            get: Get::default(),
            fftw: None,
            use_fftw: true,
            fftw_message: Note::new(Tone::Info, "Not loaded."),
            fftw_get: GetFftw::default(),
            running: None,
            looping: None,
            loop_next: false,
            popup: None,
            opened: None,
            screenshot: None,
            last_run: None,
            profile: None,
            view: View::default(),
            cancelled: false,
            review: None,
            save_path: String::new(),
            csv_path: None,
            saved: None,
            message: Note::default(),
        }
    }

    /// Shows the *Spectrum* view (UI-29), for the picture of UI-26.
    pub(crate) fn show_spectrum(&mut self) {
        self.mode = Mode::Spectrum;
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Starts a run on its own thread. `ctx` is woken when something arrives.
    pub fn start(&mut self, ctx: &egui::Context) {
        self.looping = None;
        self.start_plan(ctx);
    }

    /// Starts the *Loop* (UI-28): the run of *Start*, again and again until *Stop*.
    pub fn start_loop(&mut self, ctx: &egui::Context) {
        self.looping = None;
        self.popup = None;
        if let Some(jobs) = self.start_plan(ctx) {
            self.looping = Some(LoopRuns { jobs, scores: Vec::new() });
        }
    }

    /// Starts the next run of the loop, with the jobs, scope and options of the first.
    fn continue_loop(&mut self, ctx: &egui::Context) {
        let (Some(l), Some((scope, options))) = (&self.looping, self.last_run.clone()) else { return };
        let (jobs, n) = (l.jobs.clone(), l.scores.len());
        self.start_scoped(ctx, jobs, scope, options, None);
        self.message = Note::new(Tone::Info, format!("Loop: run {} (runs so far: {n})", n + 1));
    }

    /// The jobs of the run the window stands for, once started; `None` if the form is wrong.
    fn start_plan(&mut self, ctx: &egui::Context) -> Option<Vec<Job>> {
        let (jobs, scope) = if self.preset == Preset::Custom {
            match self.custom.plan() {
                Ok(plan) => plan,
                Err(e) => {
                    self.message = Note::new(Tone::Error, e);
                    return None;
                }
            }
        } else {
            (self.preset.jobs(), self.preset.scope(self.machine.logical_cpus))
        };
        let options = self.options(otfft_bench_core::measure::SAMPLE_SECONDS);
        self.start_scoped(ctx, jobs.clone(), scope, options, None);
        Some(jobs)
    }

    #[cfg(test)]
    fn start_with(&mut self, ctx: &egui::Context, jobs: Vec<Job>, sample_seconds: f64) {
        let scope = self.preset.scope(self.machine.logical_cpus);
        let options = self.options(sample_seconds);
        self.start_scoped(ctx, jobs, scope, options, None);
    }

    /// The options the window's settings stand for.
    fn options(&self, sample_seconds: f64) -> Options {
        Options {
            sample_seconds,
            pin_and_raise: self.pin_and_raise,
            cpp: self.cpp.clone().filter(|_| self.use_cpp),
            fftw: self.fftw.clone().filter(|_| self.use_fftw),
        }
    }

    /// The number of noisy rows the results have, and so whether a repeat can be offered (UI-5).
    fn noisy_rows(&self) -> usize {
        match (&self.profile, &self.last_run) {
            (Some(p), Some(_)) if !self.is_running() => p.measurements.iter().filter(|m| m.noisy).count(),
            _ => 0,
        }
    }

    /// Measures the lengths with a noisy row again, with the scope and options of the last run, and puts
    /// the new rows in place of the noisy ones (UI-5).
    pub fn repeat_noisy(&mut self, ctx: &egui::Context) {
        let (Some(p), Some((scope, options))) = (self.profile.clone(), self.last_run.clone()) else { return };
        let jobs = noisy_jobs(&p);
        if !jobs.is_empty() {
            self.start_scoped(ctx, jobs, scope, options, Some(p));
        }
    }

    fn start_scoped(&mut self, ctx: &egui::Context, jobs: Vec<Job>, scope: Scope, options: Options, repeat_of: Option<Profile>) {
        if self.running.is_some() {
            return;
        }
        self.last_run = Some((scope.clone(), options.clone()));
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (preset, ctx2, cancel2) = (self.preset, ctx.clone(), cancel.clone());
        std::thread::spawn(move || {
            let progress_tx = tx.clone();
            let ctx3 = ctx2.clone();
            let profile = run_live_scoped(preset, &scope, &jobs, &options, &cancel2, &mut |e| {
                let _ = progress_tx.send(match e {
                    Event::Started(p) => Msg::Progress(p),
                    Event::Measured(rows) => Msg::Measured(rows.to_vec()),
                });
                ctx3.request_repaint();
            });
            let _ = tx.send(Msg::Done(Box::new(profile)));
            ctx2.request_repaint();
        });
        let settings = Settings {
            preset: preset.name().to_string(),
            kinds: Vec::new(),
            lengths: Vec::new(),
            pin_and_raise: self.pin_and_raise,
            pinned_cpu: None,
            priority_raised: false,
            power: Default::default(),
            cpp_backend: self.cpp.as_ref().filter(|_| self.use_cpp).map(|c| c.requested_backend().name().to_string()),
        };
        let repeat = repeat_of.is_some();
        let partial = repeat_of.unwrap_or_else(|| Profile::new(self.machine.clone(), settings, Vec::new(), Vec::new()));
        self.running = Some(Running { rx, cancel, progress: None, started: Instant::now(), estimate: None, partial, repeat, replaced: 0 });
        self.profile = None;
        self.saved = None;
        self.opened = None;
        self.review = None;
        self.cancelled = false;
        self.message.clear();
    }

    pub fn cancel(&mut self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
            self.cancelled = true;
        }
    }

    /// Reads what the measuring thread has sent.
    pub fn poll(&mut self) {
        let Some(r) = &mut self.running else { return };
        let mut done = None;
        while let Ok(m) = r.rx.try_recv() {
            match m {
                Msg::Progress(p) => {
                    r.estimate = crate::clock::estimate_total(r.started.elapsed(), p.fraction).or(r.estimate);
                    r.progress = Some(p);
                }
                Msg::Measured(rows) if r.repeat => r.replaced += replace_noisy(&mut r.partial, &rows),
                Msg::Measured(rows) => r.partial.measurements.extend(rows),
                Msg::Done(p) => done = Some(*p),
            }
        }
        if let Some(p) = done {
            let r = self.running.take().expect("a run was going");
            let p = if r.repeat { r.partial } else { p };
            let wrong = p.measurements.iter().filter(|m| !m.correct).count();
            let noisy = p.measurements.iter().filter(|m| m.noisy).count();
            self.message = match (self.cancelled, wrong, noisy) {
                _ if r.repeat => Note::new(
                    if noisy > 0 { Tone::Warn } else { Tone::Ok },
                    format!(
                        "{}{} measured again, {noisy} still noisy.",
                        if self.cancelled { "Repeat cancelled: " } else { "Repeated: " },
                        r.replaced
                    ),
                ),
                (true, _, _) => Note::new(Tone::Warn, "Cancelled: the results so far are kept."),
                (_, w, _) if w > 0 => Note::new(Tone::Error, format!("Done: {w} wrong result(s), marked in the table.")),
                (_, _, n) if n > 0 => Note::new(Tone::Warn, format!("Done: {n} noisy measurement(s), marked in the table.")),
                _ => Note::new(Tone::Ok, format!("Done: {} measurements, all correct.", p.measurements.len())),
            };
            self.after_run(&p, r.repeat);
            self.profile = Some(p);
        }
    }

    /// The score of a run that ended: a popup for a run, a note for a run of a loop, and the next run (UI-28).
    fn after_run(&mut self, p: &Profile, repeat: bool) {
        let score = kpi::score(p);
        if repeat {
            return;
        }
        let Some(l) = &mut self.looping else {
            if let (false, Some(s)) = (self.cancelled, score) {
                self.popup = Some(Popup::Run(s));
            }
            return;
        };
        if self.cancelled {
            let scores = std::mem::take(&mut l.scores);
            self.looping = None;
            if !scores.is_empty() {
                self.message = Note::new(Tone::Info, format!("Loop stopped after {} run(s).", scores.len()));
                self.popup = Some(Popup::Loop(scores));
            }
            return;
        }
        match score {
            Some(s) => {
                l.scores.push(s.value);
                self.loop_next = true;
            }
            // a run with no score would never get one: stop instead of looping for nothing
            None => {
                self.message = Note::new(Tone::Warn, "Loop stopped: the run has no system score.");
                let scores = std::mem::take(&mut l.scores);
                self.looping = None;
                if !scores.is_empty() {
                    self.popup = Some(Popup::Loop(scores));
                }
            }
        }
    }

    fn open_review(&mut self) {
        if let Some(p) = &self.profile {
            if self.save_path.is_empty() {
                let dir = std::env::current_dir().unwrap_or_default();
                self.save_path = dir.join(share::file_name(p, &share::today())).to_string_lossy().into_owned();
            }
            self.review = Some(p.to_json());
        }
    }

    /// Shows a saved profile in place of the results (UI-25): its rows, charts and conditions, as they were
    /// measured. A repeat of its noisy rows is not offered, as they were measured elsewhere or earlier.
    pub(crate) fn open_profile(&mut self, path: &std::path::Path) {
        if self.is_running() {
            return;
        }
        let read = std::fs::read_to_string(path).map_err(|e| e.to_string());
        match read.and_then(|t| Profile::from_json(&t).map_err(|e| e.to_string())) {
            Ok(p) => {
                let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                self.message = Note::new(Tone::Ok, format!("Opened {name}: {} measurements", p.measurements.len()));
                self.profile = Some(p);
                self.saved = Some(path.to_path_buf());
                self.opened = Some(path.to_path_buf());
                self.save_path = path.display().to_string();
                self.last_run = None;
            }
            Err(e) => self.message = Note::new(Tone::Error, format!("Cannot open {}: {e}", path.display())),
        }
    }

    /// Starts the export dialog with a file name next to the profile's (UI-6).
    fn open_csv(&mut self) {
        let Some(p) = &self.profile else { return };
        let dir = std::env::current_dir().unwrap_or_default();
        let name = share::file_name(p, &share::today()).replacen("otfft-profile-", "otfft-results-", 1).replace(".json", ".csv");
        self.csv_path = Some(dir.join(name).to_string_lossy().into_owned());
    }

    /// Opens a new issue for the saved profile and shows the file to attach (UI-12).
    fn report(&mut self) {
        let (Some(p), Some(path)) = (&self.profile, &self.saved) else { return };
        open_url(&share::issue_url(&share::issue_title(p)));
        show_file(path);
        self.message = Note::new(
            Tone::Info,
            "Your browser opens a new issue: drag the saved file into it and submit (needs a GitHub account).",
        );
    }

    fn save(&mut self) {
        let Some(text) = self.review.take() else { return };
        match std::fs::write(&self.save_path, text) {
            Ok(()) => {
                self.saved = Some(PathBuf::from(&self.save_path));
                self.message = Note::new(Tone::Ok, format!("Saved {}", self.save_path));
            }
            Err(e) => self.message = Note::new(Tone::Error, format!("Cannot write {}: {e}", self.save_path)),
        }
    }

    /// The whole window, drawn into `ui`.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.poll();
        if std::mem::take(&mut self.loop_next) {
            let ctx = ui.ctx().clone();
            self.continue_loop(&ctx);
        }
        self.poll_picking(ui.ctx());
        self.shortcuts(ui.ctx());
        egui::Panel::top("menu").show(ui, |ui| self.menu(ui));
        if self.is_running() {
            // no analysis next to a measurement (UI-5)
            self.mode = Mode::Benchmark;
        }
        let running = self.is_running();
        egui::Panel::top("header").show(ui, |ui| self.header(ui, running));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("setup").resizable(true).default_size(340.0).min_size(300.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| match self.mode {
                Mode::Benchmark => {
                    self.run_section(ui);
                    self.libraries_section(ui);
                }
                Mode::Spectrum => self.spectrum.settings_panel(ui),
            });
        });
        if self.mode == Mode::Spectrum {
            egui::CentralPanel::default().show(ui, |ui| self.spectrum.diagrams(ui));
        } else {
            self.results_panel(ui);
        }
        self.review_window(ui.ctx());
        self.other_windows(ui);
    }

    /// The results of the benchmark, in the middle (UI-6).
    fn results_panel(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            let partial = self.running.as_ref().map(|r| &r.partial).filter(|p| !p.measurements.is_empty());
            if let Some(p) = self.profile.as_ref().or(partial).cloned() {
                if let Some(path) = &self.opened {
                    opened_note(ui, path, &p, &self.machine);
                }
                results(ui, &p, &mut self.view);
            } else {
                let text = if self.is_running() {
                    "The results appear here as each length is finished."
                } else {
                    "No results yet. Choose a preset and press Start."
                };
                ui.centered_and_justified(|ui| hint(ui, text));
            }
        });
    }

    /// The dialogs and the popup, over either view.
    fn other_windows(&mut self, ui: &mut egui::Ui) {
        self.csv_window(ui.ctx());
        self.score_window(ui.ctx());
        if let Some(shot) = &mut self.screenshot {
            shot.frame(ui.ctx());
        }
        self.get_window(ui.ctx());
        self.fftw_window(ui.ctx());
    }

    /// Whether a file can be opened now: not during a run or while a file dialog is open.
    fn can_open(&self) -> bool {
        !self.is_running() && self.picking.is_none()
    }

    /// Whether there are results to save or export.
    fn has_results(&self) -> bool {
        self.profile.as_ref().is_some_and(|p| !p.measurements.is_empty()) && !self.is_running()
    }

    /// Ctrl+O and Ctrl+S (Cmd on macOS) do what *Open profile...* and *Save profile...* do (UI-25).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_shortcut(&OPEN)) && self.can_open() {
            self.choose_file(Pick::Profile);
        }
        if ctx.input_mut(|i| i.consume_shortcut(&SAVE)) && self.has_results() && self.review.is_none() {
            self.open_review();
        }
    }

    /// The menu bar (UI-25): files under *File*, how to measure and how it looks under *Settings*.
    fn menu(&mut self, ui: &mut egui::Ui) {
        let running = self.is_running();
        let has_results = self.has_results();
        let (open_keys, save_keys) = (ui.ctx().format_shortcut(&OPEN), ui.ctx().format_shortcut(&SAVE));
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.add_enabled(self.can_open(), egui::Button::new("Open profile...").shortcut_text(open_keys)).clicked() {
                    self.choose_file(Pick::Profile);
                }
                if ui.add_enabled(has_results, egui::Button::new("Save profile...").shortcut_text(save_keys)).clicked() {
                    self.open_review();
                }
                if ui.add_enabled(has_results, egui::Button::new("Export CSV...")).clicked() {
                    self.open_csv();
                }
                ui.separator();
                let saved = self.saved.is_some() && !running;
                if ui
                    .add_enabled(saved, egui::Button::new("Report on GitHub"))
                    .on_hover_text("Opens a new public issue in the otfft-rs repository; you attach the saved file there.")
                    .on_disabled_hover_text("Save the profile first.")
                    .clicked()
                {
                    self.report();
                }
                if ui.add_enabled(saved, egui::Button::new("Show file")).clicked()
                    && let Some(path) = &self.saved
                {
                    show_file(path);
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    if let Some(r) = &self.running {
                        r.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    ui.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Settings", |ui| {
                ui.add_enabled_ui(!running, |ui| {
                    ui.checkbox(&mut self.pin_and_raise, "Pin to one CPU and raise priority")
                        .on_hover_text("Steadier numbers: the measuring thread stays on one core and runs at higher priority. Only that thread is changed, and only during the run.");
                });
                ui.separator();
                ui.label("Theme");
                let mut theme = ui.ctx().options(|o| o.theme_preference);
                let before = theme;
                ui.radio_value(&mut theme, egui::ThemePreference::System, "System");
                ui.radio_value(&mut theme, egui::ThemePreference::Light, "Light");
                ui.radio_value(&mut theme, egui::ThemePreference::Dark, "Dark");
                if theme != before {
                    ui.ctx().set_theme(theme);
                    // kept for the next start (D104); a failure only costs that
                    if let Some(file) = crate::settings::path()
                        && let Err(e) = crate::settings::save_theme(&file, theme)
                    {
                        self.message = Note::new(Tone::Warn, format!("The theme is not kept for the next start: {e}"));
                    }
                }
            });
        });
    }

    /// The machine, in one line: what the numbers belong to.
    fn header(&mut self, ui: &mut egui::Ui, running: bool) {
        let m = &self.machine;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading("otfft-bench");
            ui.selectable_value(&mut self.mode, Mode::Benchmark, "Benchmark");
            ui.add_enabled_ui(!running, |ui| {
                ui.selectable_value(&mut self.mode, Mode::Spectrum, "Spectrum")
                    .on_hover_text("The spectrum and the spectrogram of a test signal, for the settings of an FFT channel.")
                    .on_disabled_hover_text("After the run: an analysis next to it would disturb the measurement.");
            });
            ui.separator();
            ui.label(&m.cpu_brand);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let cores = match m.physical_cores {
                    Some(p) => format!("{p} cores, {} threads", m.logical_cpus),
                    None => format!("{} logical CPUs", m.logical_cpus),
                };
                let memory = m.memory_bytes.map(|b| format!("  ·  {}", otfft_bench_core::machine::binary_size(b))).unwrap_or_default();
                ui.label(RichText::new(format!("{} {}  ·  {cores}{memory}  ·  otfft-rs uses {}", m.os, m.arch, m.detected_isa)).weak())
                    .on_hover_ui(|ui| {
                        ui.set_max_width(style::DIALOG_WIDTH);
                        details(ui, "machine_details", &m.details());
                    });
            });
        });
        if let Some(e) = &m.emulation {
            status(ui, Tone::Warn, &format!("Runs under {e}: the numbers are those of the emulation, not of the CPU."));
        }
        ui.add_space(2.0);
    }

    /// What to run, start and cancel, and the progress.
    fn run_section(&mut self, ui: &mut egui::Ui) {
        let running = self.is_running();
        section(ui, "Run", |ui| {
            ui.add_enabled_ui(!running, |ui| {
                egui::ComboBox::from_id_salt("preset")
                    .selected_text(preset_title(self.preset))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for p in [Preset::Quick, Preset::Standard, Preset::Profile, Preset::Custom] {
                            ui.selectable_value(&mut self.preset, p, preset_title(p)).on_hover_text(preset_detail(p));
                        }
                    });
                hint(ui, preset_detail(self.preset));
                if self.preset == Preset::Custom {
                    custom_form(ui, &mut self.custom);
                }
                if !self.pin_and_raise {
                    hint(ui, "Not pinned (Settings): the numbers may be noisier.");
                }
            });
            ui.add_space(4.0);
            if let Some(r) = &self.running {
                let (frac, now) = match &r.progress {
                    Some(p) => (
                        p.fraction as f32,
                        format!("{} N = {}  ·  {} of {}", style::kind_name(p.kind), style::length(p.length), p.done + 1, p.total),
                    ),
                    None => (0.0, "Starting".to_string()),
                };
                ui.add(egui::ProgressBar::new(frac).show_percentage());
                hint(ui, &now);
                if self.cancelled {
                    status(ui, Tone::Warn, "Cancelling: stops before the next sample.");
                } else {
                    hint(ui, &crate::clock::time_left(r.estimate, r.started.elapsed(), crate::clock::seconds_of_day()));
                }
                // the time left counts down between two lengths
                ui.ctx().request_repaint_after(Duration::from_secs(1));
                if let Some(l) = &self.looping {
                    let last = l.scores.last().map_or(String::new(), |v| format!(", last {}", kpi::format_value(*v)));
                    hint(ui, &format!("Loop: run {}{last}", l.scores.len() + 1));
                }
                let label = if self.looping.is_some() { "Stop" } else { "Cancel" };
                if ui.add_enabled(!self.cancelled, egui::Button::new(label)).clicked() {
                    self.cancel();
                }
            } else {
                let plan = (self.preset == Preset::Custom).then(|| self.custom.plan());
                let ok = !matches!(plan, Some(Err(_)));
                ui.horizontal(|ui| {
                    if style::primary(ui, ok, "Start") {
                        self.start(&ui.ctx().clone());
                    }
                    if ui
                        .add_enabled(ok, egui::Button::new("Loop"))
                        .on_hover_text("Runs this again and again until you press Stop, then shows the scores of all runs.")
                        .clicked()
                    {
                        self.start_loop(&ui.ctx().clone());
                    }
                });
            }
        });
    }

    /// The libraries that are timed next to otfft-rs, each in a row of the same form (UI-7).
    fn libraries_section(&mut self, ui: &mut egui::Ui) {
        let running = self.is_running();
        let (mut get_cpp, mut get_fftw, mut pick) = (false, false, None);
        let mut cpp_backend = None;
        section(ui, "Compare with", |ui| {
            ui.add_enabled_ui(!running, |ui| {
                library_header(ui, "rustfft", "RustFFT and realfft", "built in");
                status(ui, Tone::Ok, "Always loaded: every result is checked against it.");
                ui.separator();

                let version = self.cpp.as_ref().map(|c| c.version().to_string());
                library_header(ui, CPP, lib_name(CPP), version.as_deref().unwrap_or("not loaded"));
                let action = library_actions(ui, version.is_some(), &mut self.use_cpp, self.picking.is_none());
                get_cpp = action == Some(LibAction::Get);
                if action == Some(LibAction::Choose) {
                    pick = Some(Pick::Cpp);
                }
                if let Some(cpp) = &self.cpp {
                    cpp_backend = backend_choice(ui, cpp);
                }
                self.cpp_message.show(ui);
                ui.separator();

                let version = self.fftw.as_ref().map(|f| f.short_version().to_string());
                library_header(ui, FFTW, lib_name(FFTW), version.as_deref().unwrap_or("not loaded"));
                let action = library_actions(ui, version.is_some(), &mut self.use_fftw, self.picking.is_none());
                get_fftw = action == Some(LibAction::Get);
                if action == Some(LibAction::Choose) {
                    pick = Some(Pick::Fftw);
                }
                self.fftw_message.show(ui);
            });
        });
        self.get.open |= get_cpp;
        self.fftw_get.open |= get_fftw;
        if let Some(b) = cpp_backend {
            self.set_cpp_backend(b);
        }
        if let Some(p) = pick {
            self.choose_file(p);
        }
    }

    /// Opens the file dialog for a library (UI-21, UI-23: *Choose file...*) on its own thread.
    fn choose_file(&mut self, pick: Pick) {
        let (tx, rx) = channel();
        let (title, filter, extensions): (&str, &str, &[&str]) = match pick {
            Pick::Cpp => ("C++ OTFFT library (otfft_c)", "shared library", &["dll", "so", "dylib"]),
            Pick::Fftw => ("FFTW 3 library (libfftw3)", "shared library", &["dll", "so", "dylib"]),
            Pick::Profile => ("Open a saved profile", "profile", &["json"]),
        };
        std::thread::spawn(move || {
            let file = rfd::FileDialog::new()
                .set_title(title)
                .add_filter(filter, extensions)
                .add_filter("all files", &["*"])
                .pick_file();
            let _ = tx.send(file);
        });
        self.picking = Some((pick, rx));
    }

    fn poll_picking(&mut self, ctx: &egui::Context) {
        let Some((pick, rx)) = &self.picking else { return };
        match rx.try_recv() {
            Ok(file) => {
                let pick = *pick;
                self.picking = None;
                match (pick, file) {
                    (Pick::Cpp, Some(f)) => {
                        self.cpp_path = f.display().to_string();
                        self.load_cpp();
                    }
                    (Pick::Fftw, Some(f)) => self.load_fftw_file(&f),
                    (Pick::Profile, Some(f)) => self.open_profile(&f),
                    (_, None) => {}
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
            Err(_) => self.picking = None,
        }
    }

    /// Looks for an FFTW on this system (a copy this app downloaded, then the system's), as the window opens
    /// and when the user presses *Look again*.
    pub fn find_fftw(&mut self) {
        match Fftw::find() {
            Some(f) => {
                self.fftw_message = Note::new(Tone::Ok, format!("Found {}.", f.version()));
                self.fftw = Some(Arc::new(f));
                self.use_fftw = true;
            }
            None => {
                self.fftw = None;
                self.fftw_message = Note::new(Tone::Info, "Not found on this system.");
            }
        }
    }

    fn load_fftw_file(&mut self, path: &std::path::Path) {
        match Fftw::load(path) {
            Ok(f) => {
                self.fftw_message = Note::new(Tone::Ok, format!("Loaded {}.", f.version()));
                self.fftw = Some(Arc::new(f));
                self.use_fftw = true;
            }
            Err(e) => self.fftw_message = Note::new(Tone::Error, e.to_string()),
        }
    }

    fn download_fftw(&mut self, ctx: &egui::Context) {
        let Some(archive) = fftw::archive_for(std::env::consts::OS, std::env::consts::ARCH) else { return };
        let Some(dir) = fetch::data_dir() else {
            self.fftw_get.status = Note::new(Tone::Error, "No data folder found for this user.");
            return;
        };
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fftw::download(&fetch::Web, archive, &dir).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        self.fftw_get.rx = Some(rx);
        self.fftw_get.status = Note::new(Tone::Info, "Downloading and checking the archive...");
    }

    fn fftw_window(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.fftw_get.rx
            && let Ok(r) = rx.try_recv()
        {
            self.fftw_get.rx = None;
            match r {
                Ok(path) => {
                    self.load_fftw_file(&path);
                    self.fftw_get.status = self.fftw_message.clone();
                    if self.fftw.is_some() {
                        self.fftw_get.open = false;
                    }
                }
                Err(e) => self.fftw_get.status = Note::new(Tone::Error, e),
            }
        }
        if !self.fftw_get.open {
            return;
        }
        let busy = self.fftw_get.rx.is_some();
        let (mut download, mut again, mut close) = (false, false, false);
        let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
        style::dialog("Get FFTW").show(ctx, |ui| {
            ui.label("FFTW is free software under the GPL. It is not part of this program and is never shipped with it: you get it yourself, and the program only loads it.");
            let archive = fftw::archive_for(os, arch);
            match archive {
                Some(a) => {
                    ui.label("fftw.org publishes ready-made 64-bit DLLs for Windows. They were built long ago, without AVX2 code, so FFTW may look slower here than a current build.");
                    details(ui, "fftw_details", &[
                        ("Version", a.version.to_string()),
                        ("Size", format!("{:.1} MB", a.size as f64 / 1e6)),
                        ("From", a.url.to_string()),
                        ("Into", fetch::data_dir().map_or_else(|| "?".to_string(), |d| d.join("fftw").join(a.version).display().to_string())),
                    ]);
                    hint(ui, &format!("The archive is checked against a SHA-256 kept in this program and refused if it differs. Only {} and the licence text are unpacked.", a.library));
                }
                None => {
                    ui.label("fftw.org has no program files for this system. Install FFTW with your package manager, then press Look again. This program runs no installer and asks for no administrator rights.");
                    for c in fftw::install_commands(os) {
                        ui.horizontal(|ui| {
                            ui.monospace(*c);
                            if ui.small_button("Copy").clicked() {
                                ui.ctx().copy_text(c.to_string());
                            }
                        });
                    }
                }
            }
            self.fftw_get.status.show(ui);
            style::footer(ui, |ui| {
                if archive.is_some() {
                    download = style::primary(ui, !busy, "Download");
                } else {
                    again = style::primary(ui, true, "Look again");
                }
                close = ui.button("Close").clicked();
            });
        });
        if download {
            self.download_fftw(ctx);
        }
        if again {
            self.find_fftw();
            self.fftw_get.status = self.fftw_message.clone();
        }
        if close {
            self.fftw_get.open = false;
        }
    }

    /// Loads the newest C++ library this app downloaded into `dir` that loads, as the window opens
    /// (D132); without one the C++ row stays as it was.
    pub fn find_cpp(&mut self, dir: &std::path::Path) {
        for path in fetch::downloaded(dir) {
            if let Ok(c) = Cpp::load(&path) {
                self.cpp_path = path.display().to_string();
                self.cpp_message = Note::new(Tone::Ok, format!("Found {} (downloaded).", c.version()));
                self.cpp = Some(Arc::new(c));
                self.use_cpp = true;
                return;
            }
        }
    }

    /// Loads the library at `cpp_path`, or says why not (UI-22).
    fn load_cpp(&mut self) {
        match Cpp::load(std::path::Path::new(self.cpp_path.trim())) {
            Ok(c) => {
                self.cpp_message = Note::new(Tone::Ok, format!("Loaded from {}.", self.cpp_path.trim()));
                self.cpp = Some(Arc::new(c));
                self.use_cpp = true;
            }
            Err(e) => {
                self.cpp = None;
                self.cpp_message = Note::new(Tone::Error, e.to_string());
            }
        }
    }

    /// Loads the library again with every plan asking for `backend` (D126). On an error the library and
    /// its backend stay as they were and the message says why.
    fn set_cpp_backend(&mut self, backend: Backend) {
        match Cpp::load(std::path::Path::new(self.cpp_path.trim())).and_then(|c| c.with_backend(backend)) {
            Ok(c) => {
                self.cpp = Some(Arc::new(c));
                self.cpp_message = Note::new(Tone::Ok, format!("Plans ask for backend {}.", backend.name()));
            }
            Err(e) => self.cpp_message = Note::new(Tone::Error, e.to_string()),
        }
    }

    /// Looks at the release page for a library for this system (UI-21): the list of releases and one manifest.
    fn look_up(&mut self, ctx: &egui::Context) {
        let (tx, rx) = channel();
        let prerelease = self.get.prerelease;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let (os, arch) = fetch::this_system();
            let _ = tx.send(FetchMsg::Plan(fetch::plan(&fetch::Web, os, arch, prerelease).map_err(|e| e.to_string())));
            ctx.request_repaint();
        });
        self.get.rx = Some(rx);
        self.get.plan = None;
        self.get.status = Note::new(Tone::Info, "Looking at the release page...");
    }

    /// Downloads the files of the plan the user has seen, after they pressed *Download*.
    fn download(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.get.plan.clone() else { return };
        let Some(dir) = fetch::data_dir() else {
            self.get.status = Note::new(Tone::Error, "No data folder found for this user.");
            return;
        };
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = fetch::download(&fetch::Web, &plan, &dir, &mut |_, _| {}).map_err(|e| e.to_string());
            let _ = tx.send(FetchMsg::Done(r));
            ctx.request_repaint();
        });
        self.get.rx = Some(rx);
        self.get.status = Note::new(Tone::Info, "Downloading and checking the files...");
    }

    fn poll_get(&mut self) {
        let Some(rx) = &self.get.rx else { return };
        let Ok(msg) = rx.try_recv() else { return };
        self.get.rx = None;
        match msg {
            FetchMsg::Plan(Ok(p)) => {
                self.get.status.clear();
                self.get.plan = Some(p);
            }
            FetchMsg::Plan(Err(e)) => self.get.status = Note::new(Tone::Error, e),
            FetchMsg::Done(Ok(path)) => {
                self.cpp_path = path.display().to_string();
                self.load_cpp();
                self.get.status = self.cpp_message.clone();
                self.get.plan = None;
                if self.cpp.is_some() {
                    self.get.open = false;
                }
            }
            FetchMsg::Done(Err(e)) => self.get.status = Note::new(Tone::Error, e),
        }
    }

    fn get_window(&mut self, ctx: &egui::Context) {
        self.poll_get();
        if !self.get.open {
            return;
        }
        let busy = self.get.rx.is_some();
        let (mut look, mut download, mut close) = (false, false, false);
        style::dialog("Get C++ OTFFT").show(ctx, |ui| {
            ui.label(format!(
                "This looks at https://github.com/{}/releases for the library file that the C++ project publishes for your system. Only file names are requested; nothing about you or this machine is sent.",
                fetch::REPOSITORY
            ));
            ui.add_enabled_ui(!busy, |ui| {
                ui.checkbox(&mut self.get.prerelease, "Include pre-releases")
                    .on_hover_text("The C++ project has published only pre-releases of the C library so far.");
            });
            if let Some(p) = &self.get.plan {
                ui.separator();
                let release = format!("{}{}", p.tag, if p.prerelease { " (pre-release)" } else { "" });
                details(ui, "cpp_details", &[
                    ("Version", p.library_version.clone()),
                    ("Release", release),
                    ("Size", format!("{:.1} MB in {} files", p.total_size() as f64 / 1e6, p.files.len())),
                    ("Into", fetch::data_dir().map_or_else(|| "?".to_string(), |d| d.join("cpp").join(&p.tag).display().to_string())),
                ]);
                egui::CollapsingHeader::new("Files").show(ui, |ui| {
                    for f in &p.files {
                        ui.monospace(format!("{}  {} bytes", f.install_name, f.size)).on_hover_text(&f.url);
                    }
                });
                hint(ui, "Each file is checked against the SHA-256 and the size in the release's manifest and is not stored if it differs. Nothing is run before that.");
            }
            self.get.status.show(ui);
            style::footer(ui, |ui| {
                if self.get.plan.is_some() {
                    download = style::primary(ui, !busy, "Download");
                } else {
                    look = style::primary(ui, !busy, "Look at the release page");
                }
                close = ui.button("Close").clicked();
            });
        });
        if look {
            self.look_up(ctx);
        }
        if download {
            self.download(ctx);
        }
        if close {
            self.get.open = false;
        }
    }

    /// The last message on the left; saving and sending the profile on the right (UI-11, UI-12).
    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            self.message.show(ui);
            let noisy = self.noisy_rows();
            if noisy > 0
                && ui
                    .button(format!("Repeat {noisy} noisy"))
                    .on_hover_text("Measures the lengths with a noisy row again, with the same settings, and puts the new rows in place of the noisy ones.")
                    .clicked()
            {
                let ctx = ui.ctx().clone();
                self.repeat_noisy(&ctx);
            }
        });
        ui.add_space(2.0);
    }

    /// The popup with the system score of a run, or the scores of a loop (UI-28).
    fn score_window(&mut self, ctx: &egui::Context) {
        let Some(popup) = &self.popup else { return };
        let mut close = false;
        style::dialog(if matches!(popup, Popup::Run(_)) { "System score" } else { "Loop scores" }).show(ctx, |ui| {
            match popup {
                Popup::Run(s) => {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(kpi::format_value(s.value)).size(36.0).strong());
                        ui.label("MFLOPS");
                    });
                    hint(ui, &s.summary());
                }
                Popup::Loop(scores) => {
                    if let Some((min, mean, max)) = loop_stats(scores) {
                        details(ui, "loop_details", &[
                            ("Runs", scores.len().to_string()),
                            ("Least", kpi::format_value(min)),
                            ("Mean", kpi::format_value(mean)),
                            ("Greatest", kpi::format_value(max)),
                        ]);
                        hint(ui, "System score in MFLOPS of each run; the spread is the noise of this system.");
                    }
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for (i, v) in scores.iter().enumerate() {
                            ui.label(format!("Run {}: {}", i + 1, kpi::format_value(*v)));
                        }
                    });
                }
            }
            style::footer(ui, |ui| close = style::primary(ui, true, "OK"));
        });
        if close {
            self.popup = None;
        }
    }

    /// Writes the results as CSV (UI-6) to `csv_path`.
    fn export_csv(&mut self) {
        let (Some(p), Some(path)) = (&self.profile, self.csv_path.take()) else { return };
        self.message = match std::fs::write(&path, otfft_bench_core::csv::to_csv(p)) {
            Ok(()) => Note::new(Tone::Ok, format!("Exported {} rows to {path}", p.measurements.len())),
            Err(e) => Note::new(Tone::Error, format!("Cannot write {path}: {e}")),
        };
    }

    /// Where the CSV goes; the columns are said before anything is written (UI-6).
    fn csv_window(&mut self, ctx: &egui::Context) {
        let Some(mut path) = self.csv_path.clone() else { return };
        let (mut export, mut cancel) = (false, false);
        style::dialog("Export CSV").show(ctx, |ui| {
            ui.label("Every measurement of this run, one line each. The first five columns are those of the four_way benchmark, so the files can be put side by side.");
            hint(ui, otfft_bench_core::csv::HEADER);
            ui.horizontal(|ui| {
                ui.label("File");
                ui.add(egui::TextEdit::singleline(&mut path).desired_width(f32::INFINITY));
            });
            style::footer(ui, |ui| {
                export = style::primary(ui, !path.trim().is_empty(), "Export");
                cancel = ui.button("Cancel").clicked();
            });
        });
        self.csv_path = Some(path);
        if export {
            self.export_csv();
        } else if cancel {
            self.csv_path = None;
        }
    }

    /// What will be written, shown before anything is (UI-11).
    fn review_window(&mut self, ctx: &egui::Context) {
        let Some(text) = self.review.clone() else { return };
        let (mut save, mut cancel) = (false, false);
        style::dialog("Save profile").show(ctx, |ui| {
            ui.label("This is exactly what will be written. It holds the CPU, the system and the timings; no user name, host name or path.");
            if let Some(p) = &self.profile {
                details(ui, "review_details", &[
                    ("Machine", format!("{}, {} {}", p.machine.cpu_brand, p.machine.os, p.machine.arch)),
                    ("Contents", format!("{} measurements, {} bytes", p.measurements.len(), text.len())),
                ]);
            }
            ui.horizontal(|ui| {
                ui.label("File");
                ui.add(egui::TextEdit::singleline(&mut self.save_path).desired_width(f32::INFINITY));
            });
            egui::CollapsingHeader::new("Show the whole file").show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&text).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                });
            });
            style::footer(ui, |ui| {
                save = style::primary(ui, true, "Save");
                cancel = ui.button("Cancel").clicked();
            });
        });
        if save {
            self.save();
        } else if cancel {
            self.review = None;
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LibAction {
    Get,
    Choose,
}

/// The first line of a library row: its colour, its name, and its version or state at the right.
fn library_header(ui: &mut egui::Ui, id: &str, name: &str, state: &str) {
    ui.horizontal(|ui| {
        style::swatch(ui, id);
        ui.label(RichText::new(name).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| hint(ui, state));
    });
}

/// The second line of a library row: whether to use it, and where to get it.
fn library_actions(ui: &mut egui::Ui, loaded: bool, use_it: &mut bool, can_pick: bool) -> Option<LibAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.add_enabled(loaded, egui::Checkbox::new(use_it, "Use"));
        if ui.button("Get...").clicked() {
            action = Some(LibAction::Get);
        }
        if ui.add_enabled(can_pick, egui::Button::new("Choose file...")).clicked() {
            action = Some(LibAction::Choose);
        }
    });
    action
}

/// The backend the C++ library's plans ask for (D126): the ones this library can run on this CPU, `auto`
/// first. Returns a new choice.
fn backend_choice(ui: &mut egui::Ui, cpp: &Cpp) -> Option<Backend> {
    let current = cpp.requested_backend();
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.label("Backend");
        egui::ComboBox::from_id_salt("cpp-backend").selected_text(current.name()).show_ui(ui, |ui| {
            for &b in Backend::ALL.iter().filter(|&&b| cpp.backend_available(b)) {
                if ui.selectable_label(b == current, b.name()).clicked() && b != current {
                    chosen = Some(b);
                }
            }
        });
        hint(ui, "auto: the library's choice, AVX-512 first from rc4");
    });
    chosen
}

/// Label and value pairs in two columns, for the facts of a dialog.
fn details(ui: &mut egui::Ui, id: &str, rows: &[(&str, String)]) {
    egui::Grid::new(id).num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
        for (label, value) in rows {
            hint(ui, label);
            ui.add(egui::Label::new(value.as_str()).wrap());
            ui.end_row();
        }
    });
}

/// The fields of a custom run (UI-2), with what is wrong with them underneath.
fn custom_form(ui: &mut egui::Ui, c: &mut Custom) {
    egui::Grid::new("custom").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
        ui.label("Transforms");
        ui.horizontal(|ui| {
            ui.checkbox(&mut c.complex, "complex");
            ui.checkbox(&mut c.real, "real");
        })
        .response
        .on_hover_text("The real transform gets the even lengths.");
        ui.end_row();
        ui.label("Lengths");
        ui.add(egui::TextEdit::singleline(&mut c.lengths).hint_text("16, 1000, 2^10..2^20").desired_width(f32::INFINITY));
        ui.end_row();
        ui.label("otfft-rs");
        ui.vertical(|ui| {
            ui.checkbox(&mut c.classes, "every class");
            ui.checkbox(&mut c.all_isas, "every instruction set");
        });
        ui.end_row();
        ui.label("RustFFT");
        ui.checkbox(&mut c.rustfft, "time it").on_hover_text("Results are checked against it either way. C++ OTFFT and FFTW are chosen under Compare with.");
        ui.end_row();
        ui.label("Threads");
        ui.add(egui::TextEdit::singleline(&mut c.threads).hint_text("none, or 2, 4 (from 2^19, real 2^20)").desired_width(f32::INFINITY));
        ui.end_row();
        ui.label("Samples");
        let mut half = c.samples / 2;
        ui.add(
            egui::Slider::new(&mut half, 1..=25)
                .custom_formatter(|h, _| format!("{}", 2 * h as usize + 1))
                .custom_parser(|s| s.parse::<usize>().ok().map(|n| (n / 2) as f64)),
        )
        .on_hover_text("Samples per measurement; the result is their median.");
        c.samples = 2 * half + 1;
        ui.end_row();
    });
    if let Err(e) = c.plan() {
        status(ui, Tone::Error, &e);
    }
}

/// What the results area shows: the kind, lines or bars, and whether each class gets a line.
pub struct View {
    kind: String,
    classes: bool,
    bars: bool,
    /// The *vs otfft-rs* columns of the table (D134).
    ratios: bool,
}

impl Default for View {
    fn default() -> Self {
        View { kind: "complex".to_string(), classes: false, bars: false, ratios: true }
    }
}

fn find<'a>(p: &'a Profile, kind: &str, lib: &str, class: Option<&str>, n: usize) -> Option<&'a Measurement> {
    p.measurements.iter().find(|m| {
        m.kind == kind && m.library == lib && m.length == n && m.class.as_deref() == class && main_row(p, m)
    })
}

/// The rows of the main table and chart: one thread, and for otfft-rs the instruction set that `Isa::detect()` gave.
/// A Profile run has more rows (other instruction sets, thread counts); `isa_table` and `thread_table` show those.
fn main_row(p: &Profile, m: &Measurement) -> bool {
    m.threads == 1 && (m.library != "otfft-rs" || m.isa.as_deref() == Some(p.machine.detected_isa.as_str()))
}

/// Median time of a library (and class) at a length, in ns; `None` if not measured or wrong.
fn median(p: &Profile, kind: &str, lib: &str, class: Option<&str>, n: usize) -> Option<f64> {
    find(p, kind, lib, class, n).filter(|m| m.correct).and_then(|m| m.median_ns)
}

/// The fastest explicit class of otfft-rs at a length.
fn fastest_class<'a>(p: &'a Profile, kind: &str, n: usize) -> Option<(&'a str, f64)> {
    p.measurements
        .iter()
        .filter(|m| m.kind == kind && m.library == "otfft-rs" && m.length == n && m.correct && main_row(p, m))
        .filter_map(|m| Some((m.class.as_deref()?, m.median_ns?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// A number in a table: monospace, so the columns line up.
fn number(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).monospace());
}

/// A missing value in a table.
fn none(ui: &mut egui::Ui) {
    ui.label(RichText::new("–").weak());
}

/// The place of a time among the libraries of one length (UI-6, D133).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rank {
    Fastest,
    Slowest,
    Between,
}

/// The fastest and the slowest of `times`, the times of the libraries at one length (`None` where a
/// library has no correct time). Equal times share a mark. With fewer than two times, or all of them
/// equal, nothing is marked.
fn ranks(times: &[Option<f64>]) -> Vec<Rank> {
    let known: Vec<f64> = times.iter().flatten().copied().collect();
    let (Some(min), Some(max)) =
        (known.iter().copied().min_by(f64::total_cmp), known.iter().copied().max_by(f64::total_cmp))
    else {
        return vec![Rank::Between; times.len()];
    };
    times
        .iter()
        .map(|t| match *t {
            _ if known.len() < 2 || min == max => Rank::Between,
            Some(t) if t == min => Rank::Fastest,
            Some(t) if t == max => Rank::Slowest,
            _ => Rank::Between,
        })
        .collect()
}

/// The time of a library at a length, with the marks of UI-3 and UI-5 as status icons, in bold where it
/// is the fastest of the row and dimmed where it is the slowest (`rank`).
fn time_cell(p: &Profile, kind: &str, lib: &str, n: usize, rank: Rank, ui: &mut egui::Ui) {
    let dark = ui.visuals().dark_mode;
    match find(p, kind, lib, None, n) {
        Some(m) if !m.correct => {
            ui.label(RichText::new(format!("{} wrong", Tone::Error.icon())).color(Tone::Error.color(dark)))
                .on_hover_text("The result differed from the reference and was not timed.");
        }
        Some(m) => {
            ui.horizontal(|ui| {
                let text = RichText::new(style::time(m.median_ns.unwrap_or(0.0))).monospace();
                match rank {
                    Rank::Fastest => {
                        ui.label(text.strong()).on_hover_text("The fastest at this length.");
                    }
                    Rank::Slowest => {
                        ui.label(text.weak()).on_hover_text("The slowest at this length.");
                    }
                    Rank::Between => {
                        ui.label(text);
                    }
                }
                if m.noisy {
                    ui.label(RichText::new(Tone::Warn.icon()).color(Tone::Warn.color(dark)))
                        .on_hover_text("Noisy: the samples differ by more than 10% of the median.");
                }
            });
        }
        None => none(ui),
    }
}

/// A table header: the library's colour and name.
fn lib_heading(ui: &mut egui::Ui, id: &str) {
    ui.horizontal(|ui| {
        style::swatch(ui, id);
        ui.strong(lib_name(id));
    });
}

/// The conditions of the run (UI-5): one line, and a warning for each that may hold the CPU back.
fn conditions(ui: &mut egui::Ui, p: &Profile) {
    let logical = p.machine.logical_cpus;
    let s = &p.settings;
    let pin = match (s.pin_and_raise, s.pinned_cpu) {
        (false, _) => "not pinned".to_string(),
        (true, Some(cpu)) => format!("pinned to CPU {cpu}"),
        (true, None) => "could not pin".to_string(),
    };
    hint(ui, &format!("Measured: {pin} · {}", s.power.summary(logical)));
    for w in s.power.warnings(logical) {
        status(ui, Tone::Warn, &w);
    }
}

/// The system score (UI-26): the number, and under it what it is made of.
fn score_line(ui: &mut egui::Ui, p: &Profile) {
    match kpi::score(p) {
        Some(s) => {
            ui.horizontal(|ui| {
                ui.label("System score");
                ui.label(RichText::new(kpi::format_value(s.value)).heading().strong()).on_hover_text(
                    "Geometric mean of the speed of otfft-rs in MFLOPS (5 N log2 N / time, half for the real transform), one thread, the detected instruction set, the powers of two 2^4 to 2^22, complex and real; rows with a wrong result are left out, noisy ones are counted. Higher is better.",
                );
                ui.label("MFLOPS");
            });
            hint(ui, &s.summary());
        }
        None => hint(
            ui,
            "No system score: it needs at least three powers of two from 2^4 to 2^22 for the complex or the real transform on one thread (the Standard preset gives one).",
        ),
    }
}

fn results(ui: &mut egui::Ui, p: &Profile, view: &mut View) {
    score_line(ui, p);
    conditions(ui, p);
    let mut kinds: Vec<&str> = p.measurements.iter().map(|m| m.kind.as_str()).collect();
    kinds.dedup();
    if !kinds.contains(&view.kind.as_str()) {
        view.kind = kinds.first().map_or("complex", |k| *k).to_string();
    }
    let has_classes = p.measurements.iter().any(|m| m.class.is_some());
    ui.horizontal(|ui| {
        for k in &kinds {
            ui.selectable_value(&mut view.kind, k.to_string(), style::kind_name(k));
        }
        ui.separator();
        ui.selectable_value(&mut view.bars, false, "Lines");
        ui.selectable_value(&mut view.bars, true, "Bars");
        if has_classes && !view.bars {
            ui.separator();
            ui.checkbox(&mut view.classes, "a line for each class");
        }
        ui.separator();
        ui.checkbox(&mut view.ratios, "vs otfft-rs columns")
            .on_hover_text("Show each library's time ÷ otfft-rs time in the table.");
    });
    let kind = view.kind.clone();
    let other = if kind == "real" { "realfft" } else { "rustfft" };
    let libs: Vec<&str> = ["otfft-rs", other, CPP, FFTW]
        .into_iter()
        .filter(|lib| p.measurements.iter().any(|m| m.kind == kind && m.library == *lib))
        .collect();
    let mut lengths: Vec<usize> = p.measurements.iter().filter(|m| m.kind == kind).map(|m| m.length).collect();
    lengths.sort_unstable();
    lengths.dedup();
    hint(
        ui,
        &if view.bars {
            format!("{} forward transform, one thread: time relative to otfft-rs at each length. Above 1 is slower than otfft-rs.", style::kind_name(&kind))
        } else {
            format!("{} forward transform, one thread: time per transform, lower is better. Dots: lengths that are not powers of two.", style::kind_name(&kind))
        },
    );
    if view.bars {
        bar_plot(ui, p, &kind, &libs, &lengths);
    } else {
        line_plot(ui, p, &kind, &libs, &lengths, view.classes);
    }
    ui.add_space(4.0);
    egui::ScrollArea::vertical().show(ui, |ui| {
        main_table(ui, p, &kind, &libs, &lengths, has_classes, view.ratios);
        isa_table(ui, p, &kind, &lengths);
        thread_table(ui, p, &kind);
    });
}

/// Times per length, one line per library, on logarithmic axes labelled in lengths and times.
fn line_plot(ui: &mut egui::Ui, p: &Profile, kind: &str, libs: &[&str], lengths: &[usize], classes: bool) {
    let dark = ui.visuals().dark_mode;
    let mut class_names: Vec<String> =
        p.measurements.iter().filter(|m| m.kind == kind).filter_map(|m| m.class.clone()).collect();
    class_names.sort();
    class_names.dedup();
    Plot::new("times")
        .legend(Legend::default())
        .height(style::CHART_HEIGHT)
        .x_axis_label("N")
        .y_axis_label("time per transform")
        .x_axis_formatter(|m, _| if m.value.fract() == 0.0 && m.value >= 0.0 { style::length(1usize << m.value as u32) } else { String::new() })
        .y_axis_formatter(|m, _| style::time(10f64.powf(m.value)))
        .label_formatter(|pos| match pos {
            HoverPosition::NearDataPoint { plot_name, position, .. } => Some(format!(
                "{plot_name}\nN = {}\n{}",
                style::length(2f64.powf(position.x).round() as usize),
                style::time(10f64.powf(position.y))
            )),
            HoverPosition::Elsewhere { .. } => None,
        })
        .show(ui, |plot| {
            let points = |lib: &str, class: Option<&str>, pow2: bool| -> Vec<[f64; 2]> {
                lengths
                    .iter()
                    .filter(|n| n.is_power_of_two() == pow2)
                    .filter_map(|&n| median(p, kind, lib, class, n).map(|t| [(n as f64).log2(), t.log10()]))
                    .collect()
            };
            for &lib in libs {
                let color = lib_color(lib, dark);
                // the dots have the name of the line, so the legend has one entry per library
                plot.line(Line::new(lib_name(lib), PlotPoints::from(points(lib, None, true))).color(color).width(2.0));
                let dots = points(lib, None, false);
                if !dots.is_empty() {
                    plot.points(Points::new(lib_name(lib), PlotPoints::from(dots)).color(color).radius(4.0));
                }
            }
            if classes {
                // the classes are kinds of otfft-rs: its colour, thinner and lighter, named in the legend
                let color = lib_color("otfft-rs", dark).gamma_multiply(0.5);
                for c in &class_names {
                    plot.line(Line::new(format!("otfft-rs {c}"), PlotPoints::from(points("otfft-rs", Some(c), true))).color(color).width(1.0));
                }
            }
        });
}

/// For each library, its time divided by that of otfft-rs, as (index into `lengths`, ratio). A length where
/// either has no correct measurement has no entry.
fn relative_times(p: &Profile, kind: &str, libs: &[&str], lengths: &[usize]) -> Vec<Vec<(usize, f64)>> {
    libs.iter()
        .map(|lib| {
            lengths
                .iter()
                .enumerate()
                .filter_map(|(i, &n)| Some((i, median(p, kind, lib, None, n)? / median(p, kind, "otfft-rs", None, n)?)))
                .collect()
        })
        .collect()
}

/// One group of bars per length, one bar per library, with a line at otfft-rs's 1.
fn bar_plot(ui: &mut egui::Ui, p: &Profile, kind: &str, libs: &[&str], lengths: &[usize]) {
    let dark = ui.visuals().dark_mode;
    let width = 0.8 / libs.len() as f64;
    let names: Vec<String> = lengths.iter().map(|&n| style::length(n)).collect();
    let tips = names.clone();
    let count = names.len();
    let reference = ui.visuals().weak_text_color();
    Plot::new("bars")
        .legend(Legend::default())
        .height(style::CHART_HEIGHT)
        .x_axis_label("N")
        .y_axis_label("time ÷ otfft-rs")
        .include_y(0.0)
        // one mark per length, labelled with the length and not with its position
        .x_grid_spacer(move |_| (0..count).map(|i| GridMark { value: i as f64, step_size: 1.0 }).collect())
        .x_axis_formatter(move |mark, _| names.get(mark.value.round() as usize).cloned().unwrap_or_default())
        .y_axis_formatter(|m, _| style::ratio(m.value))
        .show(ui, |plot| {
            for (j, (lib, times)) in libs.iter().zip(relative_times(p, kind, libs, lengths)).enumerate() {
                let offset = (j as f64 - (libs.len() - 1) as f64 / 2.0) * width;
                let bars = times
                    .into_iter()
                    .map(|(i, r)| {
                        Bar::new(i as f64 + offset, r)
                            .width(width * 0.9)
                            .name(format!("N = {}: {}", tips[i], style::ratio(r)))
                    })
                    .collect();
                plot.bar_chart(BarChart::new(lib_name(lib), bars).color(lib_color(lib, dark)));
            }
            plot.hline(HLine::new("", 1.0).color(reference));
        });
}

/// A column of the table of times: a library's time, or its time against otfft-rs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column<'a> {
    Time(&'a str),
    Ratio(&'a str),
}

/// The columns after *N*: each library's time, and after each library but otfft-rs its ratio to
/// otfft-rs when `ratios` (D134).
fn columns<'a>(libs: &[&'a str], ratios: bool) -> Vec<Column<'a>> {
    let mut v = Vec::new();
    for &lib in libs {
        v.push(Column::Time(lib));
        if ratios && lib != "otfft-rs" {
            v.push(Column::Ratio(lib));
        }
    }
    v
}

/// The times of one thread at each length, and, with `ratios`, each library against otfft-rs.
fn main_table(ui: &mut egui::Ui, p: &Profile, kind: &str, libs: &[&str], lengths: &[usize], has_classes: bool, ratios: bool) {
    let columns = columns(libs, ratios);
    egui::Grid::new("table").striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
        ui.strong("N");
        for c in &columns {
            match *c {
                Column::Time(lib) => lib_heading(ui, lib),
                Column::Ratio(lib) => {
                    ui.strong("vs otfft-rs").on_hover_text(format!("{} time ÷ otfft-rs time; above 1, otfft-rs is faster.", lib_name(lib)));
                }
            }
        }
        if has_classes {
            ui.strong("fastest class");
        }
        ui.end_row();
        for &n in lengths {
            number(ui, &style::length(n));
            let ours = median(p, kind, "otfft-rs", None, n);
            let ranks = ranks(&libs.iter().map(|&lib| median(p, kind, lib, None, n)).collect::<Vec<_>>());
            for c in &columns {
                match *c {
                    Column::Time(lib) => {
                        let rank = libs.iter().position(|&l| l == lib).map_or(Rank::Between, |i| ranks[i]);
                        time_cell(p, kind, lib, n, rank, ui);
                    }
                    Column::Ratio(lib) => match (median(p, kind, lib, None, n), ours) {
                        (Some(a), Some(b)) => number(ui, &style::ratio(a / b)),
                        _ => none(ui),
                    },
                }
            }
            if has_classes {
                match fastest_class(p, kind, n) {
                    Some((c, t)) => number(ui, &format!("{c}  {}", style::time(t))),
                    None => none(ui),
                }
            }
            ui.end_row();
        }
    });
    if libs.len() > 1 {
        style::hint(ui, "Bold: the fastest library at that length. Dimmed: the slowest.");
    }
}

/// The fastest class per instruction set at the powers of two, for a profile that has more than one set.
fn isa_table(ui: &mut egui::Ui, p: &Profile, kind: &str, lengths: &[usize]) {
    let mut isas: Vec<&str> = Vec::new();
    for m in p.measurements.iter().filter(|m| m.kind == kind && m.library == "otfft-rs" && m.class.is_some()) {
        if let Some(i) = m.isa.as_deref()
            && !isas.contains(&i)
        {
            isas.push(i);
        }
    }
    if isas.len() < 2 {
        return;
    }
    ui.add_space(4.0);
    egui::CollapsingHeader::new(RichText::new("Fastest class on each instruction set").strong()).show(ui, |ui| {
        egui::Grid::new("isa_table").striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
            ui.strong("N");
            for i in &isas {
                ui.strong(*i);
            }
            ui.end_row();
            for &n in lengths.iter().filter(|n| n.is_power_of_two()) {
                number(ui, &style::length(n));
                for i in &isas {
                    let best = p
                        .measurements
                        .iter()
                        .filter(|m| m.kind == kind && m.library == "otfft-rs" && m.length == n && m.correct && m.threads == 1)
                        .filter(|m| m.isa.as_deref() == Some(*i))
                        .filter_map(|m| Some((m.class.as_deref()?, m.median_ns?)))
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    match best {
                        Some((c, t)) => number(ui, &format!("{}  {c}", style::time(t))),
                        None => none(ui),
                    }
                }
                ui.end_row();
            }
        });
    });
}

/// One line of the threads table: a plan or a library at a length, with its best time for each thread count.
struct ThreadSeries {
    length: usize,
    /// The library, for its colour.
    library: String,
    label: String,
    ns: std::collections::BTreeMap<usize, f64>,
}

/// The series that have a measurement on more than one thread, by length. The classes of otfft-rs are one
/// series, with the fastest class at each count.
fn thread_series(p: &Profile, kind: &str) -> Vec<ThreadSeries> {
    let label = |m: &Measurement| match m.library.as_str() {
        "otfft-rs" if m.isa.as_deref() != Some(p.machine.detected_isa.as_str()) => {
            format!("otfft-rs, {}", m.isa.as_deref().unwrap_or("?"))
        }
        "otfft-rs" if m.class.is_some() => "otfft-rs, best class".to_string(),
        other => lib_name(other).to_string(),
    };
    let mut out: Vec<ThreadSeries> = Vec::new();
    for m in p.measurements.iter().filter(|m| m.kind == kind && m.correct) {
        // the classes of another instruction set are not timed on threads
        let other_set_class = m.library == "otfft-rs" && m.class.is_some() && m.isa.as_deref() != Some(p.machine.detected_isa.as_str());
        let Some(t) = m.median_ns.filter(|_| !other_set_class) else { continue };
        let name = label(m);
        let i = out.iter().position(|s| s.length == m.length && s.label == name).unwrap_or_else(|| {
            out.push(ThreadSeries { length: m.length, library: m.library.clone(), label: name, ns: Default::default() });
            out.len() - 1
        });
        out[i].ns.entry(m.threads).and_modify(|best| *best = best.min(t)).or_insert(t);
    }
    out.retain(|s| s.ns.keys().any(|&t| t > 1));
    out.sort_by_key(|s| s.length);
    out
}

/// Complex transforms on several threads, where the profile has them: time and the speed-up over one thread.
fn thread_table(ui: &mut egui::Ui, p: &Profile, kind: &str) {
    let series = thread_series(p, kind);
    if series.is_empty() {
        return;
    }
    let mut counts: Vec<usize> = series.iter().flat_map(|s| s.ns.keys().copied()).filter(|&t| t > 1).collect();
    counts.sort_unstable();
    counts.dedup();
    ui.add_space(4.0);
    egui::CollapsingHeader::new(RichText::new("Threads: time, and the speed-up over one thread").strong()).show(ui, |ui| {
        egui::Grid::new("thread_table").striped(true).spacing([16.0, 4.0]).show(ui, |ui| {
            ui.strong("N");
            ui.strong("");
            ui.strong("1 thread");
            for t in &counts {
                ui.strong(format!("{t} threads"));
            }
            ui.end_row();
            for s in &series {
                number(ui, &style::length(s.length));
                ui.horizontal(|ui| {
                    style::swatch(ui, &s.library);
                    ui.label(&s.label);
                });
                let one = s.ns.get(&1).copied();
                match one {
                    Some(t) => number(ui, &style::time(t)),
                    None => none(ui),
                }
                for t in &counts {
                    match (s.ns.get(t), one) {
                        (Some(x), Some(o)) => number(ui, &format!("{}  {}", style::time(*x), style::ratio(o / x))),
                        (Some(x), None) => number(ui, &style::time(*x)),
                        _ => none(ui),
                    }
                }
                ui.end_row();
            }
        });
    });
}

/// *Open profile...* and *Save profile...* from the keyboard: Ctrl, or Cmd on macOS (UI-25).
const OPEN: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::O);
const SAVE: egui::KeyboardShortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::S);

/// Says where results opened from a file come from, and warns when they are another machine's (UI-25).
fn opened_note(ui: &mut egui::Ui, path: &std::path::Path, p: &Profile, here: &MachineInfo) {
    let m = &p.machine;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    status(ui, Tone::Info, &format!("Opened from {name}: measured on {}, {} {}, otfft-rs {}.", m.cpu_brand, m.os, m.arch, p.software.otfft_rs_version));
    if m.cpu_brand != here.cpu_brand || m.os != here.os || m.arch != here.arch {
        status(ui, Tone::Warn, "Another machine: these are not this computer's numbers.");
    }
    ui.add_space(4.0);
}

/// Opens a link with the system's handler (the browser for the new issue).
fn open_url(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

/// Shows the saved file in the file manager.
fn show_file(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(path)).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use otfft_bench_core::run::complex_jobs;

    /// One frame of the window without a window system (UI-19: the window is also tested by hand).
    fn frame(app: &mut App, ctx: &egui::Context) {
        style::apply(ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.show(ui));
        out.textures_delta.clear();
    }

    /// D133: the fastest and the slowest time of a row are marked; equal times share a mark, and a row
    /// with fewer than two times or with all times equal has no mark.
    #[test]
    fn the_fastest_and_the_slowest_of_a_row_are_marked() {
        use Rank::{Between, Fastest, Slowest};
        assert_eq!(ranks(&[Some(13.3), Some(11.6), Some(20.8), Some(17.6)]), [Between, Fastest, Slowest, Between]);
        assert_eq!(ranks(&[Some(2.0), None, Some(1.0)]), [Slowest, Between, Fastest]);
        assert_eq!(ranks(&[Some(1.0), Some(1.0), Some(3.0)]), [Fastest, Fastest, Slowest]);
        assert_eq!(ranks(&[Some(1.0), None]), [Between, Between]);
        assert_eq!(ranks(&[Some(2.0), Some(2.0)]), [Between, Between]);
        assert_eq!(ranks(&[None, None]), [Between, Between]);
        assert!(ranks(&[]).is_empty());
    }

    /// D134: the *vs otfft-rs* columns follow each library but otfft-rs, and go with `ratios` off.
    #[test]
    fn the_vs_columns_can_be_hidden() {
        use Column::{Ratio, Time};
        let libs = ["otfft-rs", "rustfft", CPP, FFTW];
        assert_eq!(
            columns(&libs, true),
            [Time("otfft-rs"), Time("rustfft"), Ratio("rustfft"), Time(CPP), Ratio(CPP), Time(FFTW), Ratio(FFTW)]
        );
        assert_eq!(columns(&libs, false), [Time("otfft-rs"), Time("rustfft"), Time(CPP), Time(FFTW)]);
        assert!(View::default().ratios, "shown unless hidden");
    }

    #[test]
    fn the_window_draws_when_idle() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        frame(&mut app, &ctx);
        assert!(!app.is_running() && app.profile.is_none());
    }

    #[test]
    fn a_run_reaches_results_and_the_review_then_a_saved_file() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.start_with(&ctx, complex_jobs(&[16, 64]), 0.0005);
        assert!(app.is_running());
        frame(&mut app, &ctx);
        let t0 = std::time::Instant::now();
        while app.is_running() {
            assert!(t0.elapsed().as_secs() < 30, "the run did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
        let p = app.profile.clone().expect("a profile");
        assert_eq!(p.measurements.len(), 4);
        frame(&mut app, &ctx);

        let path = std::env::temp_dir().join(format!("otfft-bench-test-{}.json", std::process::id()));
        app.save_path = path.to_string_lossy().into_owned();
        app.open_review();
        assert!(app.review.is_some());
        frame(&mut app, &ctx);
        assert!(!path.exists(), "nothing is written before the user says Save");
        app.save();
        frame(&mut app, &ctx);
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(Profile::from_json(&text).unwrap(), p);
        assert!(app.saved.is_some());
    }

    #[test]
    fn the_results_draw_for_a_standard_run_with_classes_and_real_kind() {
        use otfft_bench_core::run::Kind;
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.preset = Preset::Standard;
        let jobs = vec![
            Job { kind: Kind::Complex, length: 64 },
            Job { kind: Kind::Complex, length: 60 },
            Job { kind: Kind::Real, length: 64 },
            Job { kind: Kind::Real, length: 24 },
        ];
        app.start_with(&ctx, jobs, 0.0005);
        while app.is_running() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
        frame(&mut app, &ctx);
        app.view.classes = true;
        frame(&mut app, &ctx);
        app.view.kind = "real".to_string();
        frame(&mut app, &ctx);
    }

    /// UI-6: the results are written as CSV from the window.
    #[test]
    fn the_results_are_exported_as_csv() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.start_with(&ctx, complex_jobs(&[16, 64]), 0.0005);
        while app.is_running() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
        let path = std::env::temp_dir().join(format!("otfft-bench-test-{}.csv", std::process::id()));
        app.csv_path = Some(path.to_string_lossy().into_owned());
        frame(&mut app, &ctx);
        app.export_csv();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(text, otfft_bench_core::csv::to_csv(app.profile.as_ref().unwrap()));
        assert_eq!(text.lines().count(), 1 + 4);
        assert!(app.csv_path.is_none() && app.message.contains("Exported 4 rows"), "{}", &*app.message);
    }

    /// UI-5: after a run with noisy rows the window offers to repeat them, and only they are replaced.
    /// UI-25: a saved profile opens in place of the results, with where it came from; no repeat is offered,
    /// another machine's profile is said to be one, and a file that is not a profile changes nothing.
    #[test]
    fn a_saved_profile_opens_and_says_where_it_came_from() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.start_with(&ctx, complex_jobs(&[16]), 0.0005);
        let t0 = std::time::Instant::now();
        while app.is_running() {
            assert!(t0.elapsed().as_secs() < 30, "the run did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
        let mut p = app.profile.clone().unwrap();
        p.measurements[0].noisy = true;
        p.machine.cpu_brand = "Another CPU".to_string();
        let dir = std::env::temp_dir();
        let path = dir.join(format!("otfft-bench-open-{}.json", std::process::id()));
        std::fs::write(&path, p.to_json()).unwrap();

        let mut fresh = App::new();
        fresh.open_profile(&path);
        assert_eq!(fresh.profile.as_ref(), Some(&p));
        assert_eq!(fresh.opened.as_deref(), Some(path.as_path()));
        assert_eq!(fresh.saved.as_deref(), Some(path.as_path()), "it can be reported as it is");
        assert_eq!(fresh.noisy_rows(), 0, "rows measured elsewhere are not repeated here");
        assert!(fresh.message.contains("Opened"), "{}", &*fresh.message);
        frame(&mut fresh, &ctx);

        let bad = dir.join(format!("otfft-bench-open-bad-{}.json", std::process::id()));
        std::fs::write(&bad, "{\"format\": \"something else\"}").unwrap();
        fresh.open_profile(&bad);
        assert_eq!(fresh.profile.as_ref(), Some(&p), "a bad file keeps what is shown");
        assert!(fresh.message.contains("Cannot open"), "{}", &*fresh.message);
        frame(&mut fresh, &ctx);

        // a new run starts from nothing: the opened file is no longer what is shown
        fresh.start_with(&ctx, complex_jobs(&[16]), 0.0005);
        assert!(fresh.opened.is_none() && fresh.saved.is_none());
        while fresh.is_running() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            fresh.poll();
        }
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&bad);
    }

    /// The input of one frame with a key pressed together with Ctrl (Cmd on macOS).
    fn command_key(key: egui::Key) -> egui::RawInput {
        let modifiers = egui::Modifiers::COMMAND;
        egui::RawInput {
            events: vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }],
            ..Default::default()
        }
    }

    /// UI-25: Ctrl+S opens the save review once there are results; Ctrl+O opens no dialog during a run.
    #[test]
    fn ctrl_s_saves_and_ctrl_o_waits_for_the_run() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        let press = |app: &mut App, key| {
            let mut out = ctx.run_ui(command_key(key), |ui| app.show(ui));
            out.textures_delta.clear();
        };
        press(&mut app, egui::Key::S);
        assert!(app.review.is_none(), "nothing to save yet");
        app.start_with(&ctx, complex_jobs(&[16]), 0.0005);
        press(&mut app, egui::Key::O);
        assert!(app.picking.is_none(), "no file dialog during a run");
        let t0 = std::time::Instant::now();
        while app.is_running() {
            assert!(t0.elapsed().as_secs() < 30, "the run did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
        press(&mut app, egui::Key::S);
        assert!(app.review.is_some(), "Ctrl+S opens the review of what will be saved");
    }

    /// UI-25: the window, its menu bar included, draws with each theme the Settings menu offers.
    #[test]
    fn the_window_draws_with_each_theme_preference() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        for theme in [egui::ThemePreference::Dark, egui::ThemePreference::Light, egui::ThemePreference::System] {
            ctx.set_theme(theme);
            frame(&mut app, &ctx);
            frame(&mut app, &ctx);
        }
    }

    #[test]
    fn noisy_rows_can_be_repeated_from_the_window() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        let wait = |app: &mut App| {
            let t0 = std::time::Instant::now();
            while app.is_running() {
                assert!(t0.elapsed().as_secs() < 30, "the run did not finish");
                std::thread::sleep(std::time::Duration::from_millis(5));
                app.poll();
            }
        };
        app.start_with(&ctx, complex_jobs(&[16, 64]), 0.0005);
        wait(&mut app);
        let mut p = app.profile.take().unwrap();
        for m in &mut p.measurements {
            m.noisy = m.length == 64 && m.library == "otfft-rs";
            if m.noisy {
                m.samples_ns = vec![1.0; 7];
            }
        }
        let before = p.clone();
        app.profile = Some(p);
        assert_eq!(app.noisy_rows(), 1);
        frame(&mut app, &ctx);
        app.repeat_noisy(&ctx);
        assert!(app.is_running());
        frame(&mut app, &ctx);
        wait(&mut app);
        let after = app.profile.clone().unwrap();
        assert_eq!(after.measurements.len(), before.measurements.len());
        for (old, now) in before.measurements.iter().zip(&after.measurements) {
            if old.noisy {
                assert_ne!(old.samples_ns, now.samples_ns, "the noisy row was measured again");
            } else {
                assert_eq!(old, now, "the other rows are kept");
            }
        }
        assert!(app.message.contains("1 measured again"), "{}", &*app.message);
        frame(&mut app, &ctx);
    }

    #[test]
    fn a_library_that_does_not_load_is_explained_and_not_used() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.cpp_path = "no-such-otfft-library.dll".to_string();
        app.load_cpp();
        assert!(app.cpp.is_none());
        assert!(app.cpp_message.contains("cannot load"), "{}", app.cpp_message);
        frame(&mut app, &ctx);
    }

    #[test]
    fn the_get_window_shows_a_plan_and_an_error_and_a_download_that_fails_loads_nothing() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.get.open = true;
        frame(&mut app, &ctx);
        let plan = fetch::Plan {
            tag: "v1".to_string(),
            prerelease: true,
            library_version: "1.0".to_string(),
            files: vec![fetch::File {
                name: "lib.dll".to_string(),
                install_name: "otfft_c.dll".to_string(),
                role: "library".to_string(),
                sha256: "00".to_string(),
                size: 10,
                url: "https://example.invalid/lib.dll".to_string(),
            }],
        };
        let (tx, rx) = channel();
        tx.send(FetchMsg::Plan(Ok(plan))).unwrap();
        app.get.rx = Some(rx);
        frame(&mut app, &ctx);
        assert!(app.get.plan.is_some() && app.get.rx.is_none());
        let (tx, rx) = channel();
        tx.send(FetchMsg::Done(Err("otfft_c.dll: the SHA-256 differs from the manifest, not stored".to_string()))).unwrap();
        app.get.rx = Some(rx);
        frame(&mut app, &ctx);
        assert!(app.cpp.is_none());
        assert!(app.get.status.contains("not stored"));
        assert!(app.get.open, "the window stays open to show why");
    }

    #[test]
    fn the_get_fftw_window_draws_and_a_refused_download_leaves_no_fftw() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.fftw_get.open = true;
        frame(&mut app, &ctx);
        let (tx, rx) = channel();
        tx.send(Err("https://fftw.org/pub/fftw/x.zip: the SHA-256 differs from the manifest, not stored".to_string())).unwrap();
        app.fftw_get.rx = Some(rx);
        frame(&mut app, &ctx);
        assert!(app.fftw.is_none());
        assert!(app.fftw_get.status.contains("not stored") && app.fftw_get.open);
        app.load_fftw_file(std::path::Path::new("no-such-fftw.dll"));
        assert!(app.fftw.is_none() && app.fftw_message.contains("cannot load FFTW"), "{}", app.fftw_message);
        frame(&mut app, &ctx);
    }

    #[test]
    fn the_results_of_a_profile_run_draw_with_the_instruction_set_and_thread_tables() {
        use otfft_bench_core::run::{Scope, run_scoped, thread_rows};
        let ctx = egui::Context::default();
        let mut app = App::new();
        let scope = Scope { classes: true, all_isas: true, ..Scope::default() };
        let options = Options { sample_seconds: 0.0005, pin_and_raise: false, cpp: None, fftw: None };
        let jobs = otfft_bench_core::run::complex_jobs(&[256, 1024]);
        let mut p = run_scoped(Preset::Profile, &scope, &jobs, &options, &AtomicBool::new(false), &mut |_| {});
        p.measurements.extend(thread_rows(1 << 19, &Scope { threads: vec![2], samples: 3, ..Scope::default() }, 0.0005, &Default::default()));
        let main_rows = p.measurements.iter().filter(|m| find(&p, "complex", "otfft-rs", None, 256).is_some_and(|f| std::ptr::eq(f, *m))).count();
        assert_eq!(main_rows, 1, "the main table finds the `new` row of the detected set, not a row of another set");
        let one = find(&p, "complex", "otfft-rs", None, 256).unwrap();
        assert_eq!(one.isa.as_deref(), Some(p.machine.detected_isa.as_str()));
        app.profile = Some(p);
        frame(&mut app, &ctx);
    }

    #[test]
    fn results_are_there_before_the_run_ends() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.start_with(&ctx, complex_jobs(&[16]), 0.0005);
        let (tx, rx) = channel();
        // take the place of the measuring thread, so the run cannot end under the test
        app.running.as_mut().unwrap().rx = rx;
        let row = Measurement {
            kind: "complex".to_string(),
            length: 16,
            library: "otfft-rs".to_string(),
            isa: Some(app.machine.detected_isa.clone()),
            class: None,
            threads: 1,
            median_ns: Some(100.0),
            noisy: false,
            correct: true,
            samples_ns: vec![100.0; 7],
        };
        tx.send(Msg::Measured(vec![row])).unwrap();
        frame(&mut app, &ctx);
        let r = app.running.as_ref().expect("still running");
        assert!(app.profile.is_none(), "nothing to save yet");
        assert_eq!(median(&r.partial, "complex", "otfft-rs", None, 16), Some(100.0));
        app.cancel();
    }


    #[test]
    fn a_custom_run_measures_what_the_form_says() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.preset = Preset::Custom;
        app.pin_and_raise = false;
        app.custom = Custom { lengths: "nonsense".to_string(), ..Custom::default() };
        frame(&mut app, &ctx);
        app.start(&ctx);
        assert!(!app.is_running(), "a form with an error starts nothing");
        app.custom = Custom { lengths: "16".to_string(), rustfft: false, samples: 3, ..Custom::default() };
        frame(&mut app, &ctx);
        app.start(&ctx);
        let t0 = std::time::Instant::now();
        while app.is_running() {
            assert!(t0.elapsed().as_secs() < 30, "the run did not finish");
            std::thread::sleep(Duration::from_millis(5));
            app.poll();
        }
        let p = app.profile.clone().expect("a profile");
        assert_eq!(p.settings.preset, "custom");
        assert_eq!(p.measurements.len(), 1);
        assert_eq!(p.measurements[0].samples_ns.len(), 3);
        frame(&mut app, &ctx);
    }

    /// UI-29: the *Spectrum* view draws in the window, and a run shows the benchmark (no analysis next to it).
    #[test]
    fn the_spectrum_view_draws_and_a_run_shows_the_benchmark() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.show_spectrum();
        frame(&mut app, &ctx);
        assert_eq!(app.mode, Mode::Spectrum);
        app.preset = Preset::Custom;
        app.pin_and_raise = false;
        app.custom = Custom { lengths: "16".to_string(), rustfft: false, samples: 3, ..Custom::default() };
        app.start(&ctx);
        frame(&mut app, &ctx);
        assert_eq!(app.mode, Mode::Benchmark);
        let t0 = std::time::Instant::now();
        while app.is_running() {
            assert!(t0.elapsed().as_secs() < 30, "the run did not finish");
            std::thread::sleep(Duration::from_millis(5));
            app.poll();
        }
        app.show_spectrum();
        frame(&mut app, &ctx);
        assert_eq!(app.mode, Mode::Spectrum, "after the run it can be chosen again");
    }

    #[test]
    fn the_threads_table_keeps_classes_sets_and_libraries_apart() {
        let machine = MachineInfo::detect();
        let detected = machine.detected_isa.clone();
        let row = |library: &str, isa: Option<&str>, class: Option<&str>, threads: usize, ns: f64| Measurement {
            kind: "complex".to_string(),
            length: 1 << 19,
            library: library.to_string(),
            isa: isa.map(str::to_string),
            class: class.map(str::to_string),
            threads,
            median_ns: Some(ns),
            noisy: false,
            correct: true,
            samples_ns: vec![ns; 3],
        };
        let d = Some(detected.as_str());
        let rows = vec![
            row("otfft-rs", d, None, 1, 100.0),
            row("otfft-rs", d, None, 2, 60.0),
            row("otfft-rs", d, Some("a"), 1, 130.0),
            row("otfft-rs", d, Some("b"), 1, 120.0),
            row("otfft-rs", d, Some("a"), 2, 50.0),
            row("otfft-rs", d, Some("b"), 2, 70.0),
            row("otfft-rs", Some("another"), None, 1, 300.0),
            row("otfft-rs", Some("another"), None, 2, 200.0),
            row("otfft-rs", Some("another"), Some("a"), 1, 10.0),
            row(CPP, d, None, 1, 90.0),
            row(CPP, d, None, 2, 55.0),
            row(FFTW, None, None, 1, 80.0),
            row(FFTW, None, None, 2, 45.0),
            row("rustfft", None, None, 1, 95.0),
        ];
        let settings = Settings { preset: "profile".to_string(), kinds: vec![], lengths: vec![], pin_and_raise: false, pinned_cpu: None, priority_raised: false, power: Default::default(), cpp_backend: None };
        let p = Profile::new(machine, settings, Vec::new(), rows);
        let got: Vec<(String, Vec<(usize, f64)>)> =
            thread_series(&p, "complex").into_iter().map(|s| (s.label, s.ns.into_iter().collect())).collect();
        let want = |label: &str, one: f64, two: f64| (label.to_string(), vec![(1, one), (2, two)]);
        assert_eq!(got, vec![
            want("otfft-rs", 100.0, 60.0),
            want("otfft-rs, best class", 120.0, 50.0),
            want("otfft-rs, another", 300.0, 200.0),
            want("C++ OTFFT", 90.0, 55.0),
            want("FFTW", 80.0, 45.0),
        ]);
    }

    #[test]
    fn the_bars_are_times_relative_to_otfft_rs_and_draw() {
        let row = |library: &str, length: usize, ns: Option<f64>| Measurement {
            kind: "complex".to_string(),
            length,
            library: library.to_string(),
            isa: (library == "otfft-rs").then(|| MachineInfo::detect().detected_isa),
            class: None,
            threads: 1,
            median_ns: ns,
            noisy: false,
            correct: ns.is_some(),
            samples_ns: ns.map(|t| vec![t; 7]).unwrap_or_default(),
        };
        let rows = vec![
            row("otfft-rs", 16, Some(100.0)),
            row("rustfft", 16, Some(150.0)),
            row("otfft-rs", 60, Some(400.0)),
            row("rustfft", 60, Some(200.0)),
            row("otfft-rs", 64, None),
            row("rustfft", 64, Some(900.0)),
        ];
        let settings = Settings { preset: "quick".to_string(), kinds: vec![], lengths: vec![], pin_and_raise: false, pinned_cpu: None, priority_raised: false, power: Default::default(), cpp_backend: None };
        let p = Profile::new(MachineInfo::detect(), settings, Vec::new(), rows);
        let got = relative_times(&p, "complex", &["otfft-rs", "rustfft"], &[16, 60, 64]);
        assert_eq!(got, vec![vec![(0, 1.0), (1, 1.0)], vec![(0, 1.5), (1, 0.5)]], "no bars where otfft-rs has no time");

        let ctx = egui::Context::default();
        let mut app = App::new();
        app.profile = Some(p);
        app.view.bars = true;
        frame(&mut app, &ctx);
        assert!(app.view.bars);
    }

    #[test]
    fn a_finished_run_says_how_it_went_in_the_status_bar() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.start_with(&ctx, complex_jobs(&[16]), 0.0005);
        while app.is_running() {
            std::thread::sleep(Duration::from_millis(5));
            app.poll();
        }
        assert!(matches!(app.message.tone, Tone::Ok | Tone::Warn), "{:?}", app.message);
        assert!(app.message.starts_with("Done"));
        frame(&mut app, &ctx);
    }

    #[test]
    fn a_library_that_is_loaded_can_be_left_out_of_the_run() {
        let mut app = App::new();
        app.find_fftw();
        let Some(_) = app.fftw.clone() else {
            assert_eq!(app.fftw_message.tone, Tone::Info, "not found is no error");
            return;
        };
        assert!(app.use_fftw && app.fftw_message.tone == Tone::Ok);
        app.use_fftw = false;
        let ctx = egui::Context::default();
        app.start_with(&ctx, complex_jobs(&[16]), 0.0005);
        while app.is_running() {
            std::thread::sleep(Duration::from_millis(5));
            app.poll();
        }
        assert!(app.profile.unwrap().measurements.iter().all(|m| m.library != FFTW));
    }

    /// D132: as the window opens, the newest downloaded library that loads is loaded; one that does not
    /// load is passed over, and with none the C++ row stays *Not loaded*.
    #[test]
    fn a_downloaded_cpp_library_is_loaded_at_start() {
        let dir = std::env::temp_dir().join(format!("otfft-bench-found-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new();
        app.find_cpp(&dir);
        assert!(app.cpp.is_none());
        assert_eq!(app.cpp_message.text, "Not loaded.");
        let name = format!("{}otfft_c{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        let broken = dir.join("cpp").join("v99.0.0");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join(&name), b"not a library").unwrap();
        app.find_cpp(&dir);
        assert!(app.cpp.is_none(), "a file that does not load is passed over");
        if let Some(lib) = std::env::var_os("OTFFT_C_LIBRARY") {
            let good = dir.join("cpp").join("v11.6.0-rc4");
            std::fs::create_dir_all(&good).unwrap();
            std::fs::copy(lib, good.join(&name)).unwrap();
            app.find_cpp(&dir);
            assert!(app.cpp.is_some(), "{:?}", app.cpp_message);
            assert_eq!(app.cpp_message.tone, Tone::Ok);
            assert_eq!(PathBuf::from(&app.cpp_path), good.join(&name));
        } else {
            eprintln!("OTFFT_C_LIBRARY not set: the loading part skipped");
        }
        app.cpp = None;
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// D126: the window's *Backend* choice is used by the run and recorded in the profile; a backend the
    /// library cannot run is refused and the old one stays.
    #[test]
    fn a_cpp_backend_chosen_in_the_window_is_used_and_recorded() {
        let Some(path) = std::env::var_os("OTFFT_C_LIBRARY") else {
            eprintln!("OTFFT_C_LIBRARY not set: skipped");
            return;
        };
        let mut app = App::new();
        app.cpp_path = PathBuf::from(path).display().to_string();
        app.load_cpp();
        let picked = Backend::from_name(app.cpp.as_ref().unwrap().complex_plan(256).unwrap().isa()).unwrap();
        app.set_cpp_backend(picked);
        assert_eq!(app.cpp_message.tone, Tone::Ok, "{:?}", app.cpp_message);
        let unavailable = Backend::ALL.iter().copied().find(|&b| !app.cpp.as_ref().unwrap().backend_available(b));
        if let Some(b) = unavailable {
            app.set_cpp_backend(b);
            assert_eq!(app.cpp_message.tone, Tone::Error);
            assert_eq!(app.cpp.as_ref().unwrap().requested_backend(), picked, "the old backend stays");
        }
        let ctx = egui::Context::default();
        frame(&mut app, &ctx);
        app.start_with(&ctx, complex_jobs(&[256]), 0.0005);
        while app.is_running() {
            std::thread::sleep(Duration::from_millis(5));
            app.poll();
        }
        let profile = app.profile.unwrap();
        assert_eq!(profile.settings.cpp_backend.as_deref(), Some(picked.name()));
        let row = profile.measurements.iter().find(|m| m.library == CPP).expect("a C++ row");
        assert_eq!(row.isa.as_deref().and_then(Backend::from_name), Some(picked));
    }

    #[test]
    fn the_window_draws_in_the_light_and_the_dark_theme() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            ctx.set_theme(theme);
            let mut app = App::new();
            app.preset = Preset::Custom;
            app.get.open = true;
            frame(&mut app, &ctx);
            assert_eq!(ctx.theme(), theme);
        }
    }

    fn finish(app: &mut App, ctx: &egui::Context) {
        let t0 = std::time::Instant::now();
        while app.is_running() {
            assert!(t0.elapsed().as_secs() < 60, "the run did not finish");
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
        frame(app, ctx);
    }

    /// UI-28: a run that ends with a score shows it in a popup that OK closes; a cancelled run shows none.
    #[test]
    fn a_run_ends_with_a_popup_of_the_score() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.start_with(&ctx, complex_jobs(&[16, 64, 256]), 0.0005);
        finish(&mut app, &ctx);
        assert!(matches!(app.popup, Some(Popup::Run(_))));
        frame(&mut app, &ctx);
        app.popup = None;
        app.start_with(&ctx, complex_jobs(&[16, 64, 256, 1024, 4096]), 0.0005);
        app.cancel();
        finish(&mut app, &ctx);
        assert!(app.popup.is_none());
    }

    /// UI-28: a loop starts the next run by itself, keeps each score, and shows all of them when stopped.
    #[test]
    fn a_loop_runs_again_until_stopped_and_then_shows_the_scores() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        let jobs = complex_jobs(&[16, 64, 256]);
        app.start_with(&ctx, jobs.clone(), 0.0005);
        app.looping = Some(LoopRuns { jobs, scores: Vec::new() });
        for n in 1..=2 {
            finish(&mut app, &ctx);
            // a tiny run may end inside the frame below, so the count can be ahead
            assert!(app.looping.as_ref().unwrap().scores.len() >= n);
            assert!(app.popup.is_none(), "no popup inside a loop");
            frame(&mut app, &ctx); // starts the next run
            assert!(app.is_running());
        }
        app.cancel();
        finish(&mut app, &ctx);
        assert!(app.looping.is_none());
        let Some(Popup::Loop(scores)) = &app.popup else { panic!("the scores of the loop") };
        assert!(scores.len() >= 2);
        frame(&mut app, &ctx);
    }

    #[test]
    fn the_stats_of_a_loop() {
        assert_eq!(loop_stats(&[]), None);
        assert_eq!(loop_stats(&[3.0, 1.0, 2.0]), Some((1.0, 2.0, 3.0)));
    }

    #[test]
    fn cancel_keeps_the_results_so_far() {
        let ctx = egui::Context::default();
        let mut app = App::new();
        app.start_with(&ctx, complex_jobs(&[16, 64, 256, 1024, 4096]), 0.0005);
        app.cancel();
        while app.is_running() {
            std::thread::sleep(std::time::Duration::from_millis(5));
            app.poll();
        }
        assert!(app.cancelled);
        assert!(app.profile.as_ref().unwrap().measurements.len() < 10);
        frame(&mut app, &ctx);
    }
}
