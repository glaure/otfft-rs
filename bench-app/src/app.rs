//! The window (UI-1): machine summary, preset, start and cancel, progress, results as a chart and a
//! table (UI-6), and saving the profile after a review (UI-11, UI-12). The measuring runs on its own
//! thread (`otfft-bench-core`); the window only draws and reads messages.

use egui_plot::{Bar, BarChart, GridMark, HLine, Legend, Line, Plot, PlotPoints, Points};
use otfft_bench_core::cpp::Cpp;
use otfft_bench_core::fetch;
use otfft_bench_core::machine::MachineInfo;
use otfft_bench_core::profile::{Measurement, Profile, Settings};
use otfft_bench_core::fftw::{self, Fftw};
use otfft_bench_core::custom::Custom;
use otfft_bench_core::run::{CPP, Event, FFTW, Job, Options, Preset, Progress, Scope, run_live_scoped};
use otfft_bench_core::share;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::Arc;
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

/// The *Get C++ OTFFT* window: what it is doing and what it found.
/// The *Get FFTW* window (UI-23).
#[derive(Default)]
struct GetFftw {
    open: bool,
    rx: Option<Receiver<Result<PathBuf, String>>>,
    status: String,
}

#[derive(Default)]
struct Get {
    open: bool,
    prerelease: bool,
    rx: Option<Receiver<FetchMsg>>,
    plan: Option<fetch::Plan>,
    status: String,
}

struct Running {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    progress: Option<Progress>,
    started: Instant,
    /// How long the whole run will take, estimated when the last length began.
    estimate: Option<Duration>,
    /// The measurements of the lengths that are finished, to show while the run goes.
    partial: Profile,
}

/// The duration of the whole run, from the time that `fraction` of its work took. Nothing before some work is done.
fn estimate_total(elapsed: Duration, fraction: f64) -> Option<Duration> {
    (fraction > 0.0 && elapsed >= Duration::from_secs(1)).then(|| elapsed.div_f64(fraction))
}

fn time_left(estimate: Option<Duration>, elapsed: Duration) -> String {
    let Some(total) = estimate else { return "estimating the time left".to_string() };
    match total.saturating_sub(elapsed).as_secs() {
        0..10 => "a few seconds left".to_string(),
        s @ 10..60 => format!("about {} s left", s / 10 * 10),
        s => format!("about {} min left", (s + 30) / 60),
    }
}

pub struct App {
    machine: MachineInfo,
    preset: Preset,
    /// The form of the *Custom* preset (UI-2).
    custom: Custom,
    /// Pin the measuring thread and raise its priority (D76); on by default.
    pin_and_raise: bool,
    /// The C++ OTFFT library to compare with, once loaded (UI-7, UI-20).
    cpp: Option<Arc<Cpp>>,
    /// What the user typed as the path of that library.
    cpp_path: String,
    cpp_message: String,
    /// The file dialog, open on its own thread so the window keeps drawing.
    picking: Option<Receiver<Option<PathBuf>>>,
    get: Get,
    /// FFTW, if one was found or chosen (UI-7, UI-23), whether it is used, and what to tell the user.
    fftw: Option<Arc<Fftw>>,
    use_fftw: bool,
    fftw_message: String,
    fftw_get: GetFftw,
    running: Option<Running>,
    profile: Option<Profile>,
    view: View,
    cancelled: bool,
    /// The text of the profile shown for review before it is written (UI-11).
    review: Option<String>,
    save_path: String,
    saved: Option<PathBuf>,
    message: String,
}

impl App {
    pub fn new() -> Self {
        App {
            machine: MachineInfo::detect(),
            preset: Preset::Quick,
            custom: Custom::default(),
            pin_and_raise: true,
            cpp: None,
            cpp_path: String::new(),
            cpp_message: String::new(),
            picking: None,
            get: Get::default(),
            fftw: None,
            use_fftw: true,
            fftw_message: String::new(),
            fftw_get: GetFftw::default(),
            running: None,
            profile: None,
            view: View::default(),
            cancelled: false,
            review: None,
            save_path: String::new(),
            saved: None,
            message: String::new(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Starts a run on its own thread. `ctx` is woken when something arrives.
    pub fn start(&mut self, ctx: &egui::Context) {
        let (jobs, scope) = if self.preset == Preset::Custom {
            match self.custom.plan() {
                Ok(plan) => plan,
                Err(e) => {
                    self.message = e;
                    return;
                }
            }
        } else {
            (self.preset.jobs(), self.preset.scope(self.machine.logical_cpus))
        };
        self.start_scoped(ctx, jobs, scope, otfft_bench_core::measure::SAMPLE_SECONDS);
    }

    #[cfg(test)]
    fn start_with(&mut self, ctx: &egui::Context, jobs: Vec<Job>, sample_seconds: f64) {
        let scope = self.preset.scope(self.machine.logical_cpus);
        self.start_scoped(ctx, jobs, scope, sample_seconds);
    }

    fn start_scoped(&mut self, ctx: &egui::Context, jobs: Vec<Job>, scope: Scope, sample_seconds: f64) {
        if self.running.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (preset, ctx2, cancel2) = (self.preset, ctx.clone(), cancel.clone());
        let options = Options { sample_seconds, pin_and_raise: self.pin_and_raise, cpp: self.cpp.clone(), fftw: self.fftw.clone().filter(|_| self.use_fftw) };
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
        };
        let partial = Profile::new(self.machine.clone(), settings, Vec::new(), Vec::new());
        self.running = Some(Running { rx, cancel, progress: None, started: Instant::now(), estimate: None, partial });
        self.profile = None;
        self.saved = None;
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
                    r.estimate = estimate_total(r.started.elapsed(), p.fraction).or(r.estimate);
                    r.progress = Some(p);
                }
                Msg::Measured(rows) => r.partial.measurements.extend(rows),
                Msg::Done(p) => done = Some(*p),
            }
        }
        if let Some(p) = done {
            self.running = None;
            self.profile = Some(p);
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

    fn save(&mut self) {
        let Some(text) = self.review.take() else { return };
        match std::fs::write(&self.save_path, text) {
            Ok(()) => {
                self.saved = Some(PathBuf::from(&self.save_path));
                self.message = format!("Saved {}", self.save_path);
            }
            Err(e) => self.message = format!("Cannot write {}: {e}", self.save_path),
        }
    }

    /// The whole window, drawn into `ui`.
    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.poll();
        egui::Panel::top("summary").show(ui, |ui| {
            ui.heading("otfft-bench");
            ui.label(format!(
                "{}  |  {} {}  |  {} logical CPUs  |  otfft-rs uses {}",
                self.machine.cpu_brand,
                self.machine.os,
                self.machine.arch,
                self.machine.logical_cpus,
                self.machine.detected_isa
            ));
            ui.label(format!("Flags: {}", self.machine.features.join(" ")));
        });
        egui::Panel::bottom("save").show(ui, |ui| self.save_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| {
            self.controls(ui);
            ui.separator();
            let partial = self.running.as_ref().map(|r| &r.partial).filter(|p| !p.measurements.is_empty());
            if let Some(p) = self.profile.as_ref().or(partial).cloned() {
                results(ui, &p, &mut self.view);
            } else if self.is_running() {
                ui.label("The results appear here as each length is finished.");
            } else {
                ui.label("No results yet. Press Start.");
            }
        });
        self.review_window(ui.ctx());
        self.get_window(ui.ctx());
        self.fftw_window(ui.ctx());
    }

    /// Looks for an FFTW on this system (a copy this app downloaded, then the system's), as the window opens
    /// and when the user presses *Look again*.
    pub fn find_fftw(&mut self) {
        match Fftw::find() {
            Some(f) => {
                self.fftw_message = format!("FFTW {} found: it is timed next to the others.", f.version());
                self.fftw = Some(Arc::new(f));
            }
            None => {
                self.fftw = None;
                self.fftw_message = "FFTW not found.".to_string();
            }
        }
    }

    fn load_fftw_file(&mut self, path: &std::path::Path) {
        match Fftw::load(path) {
            Ok(f) => {
                self.fftw_message = format!("FFTW {} loaded.", f.version());
                self.fftw = Some(Arc::new(f));
            }
            Err(e) => self.fftw_message = e.to_string(),
        }
    }

    fn download_fftw(&mut self, ctx: &egui::Context) {
        let Some(archive) = fftw::archive_for(std::env::consts::OS, std::env::consts::ARCH) else { return };
        let Some(dir) = fetch::data_dir() else {
            self.fftw_get.status = "No data folder found for this user.".to_string();
            return;
        };
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(fftw::download(&fetch::Web, archive, &dir).map_err(|e| e.to_string()));
            ctx.request_repaint();
        });
        self.fftw_get.rx = Some(rx);
        self.fftw_get.status = "Downloading and checking the archive...".to_string();
    }

    fn fftw_window(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.fftw_get.rx
            && let Ok(r) = rx.try_recv() {
                self.fftw_get.rx = None;
                match r {
                    Ok(path) => {
                        self.load_fftw_file(&path);
                        self.fftw_get.status = self.fftw_message.clone();
                        if self.fftw.is_some() {
                            self.fftw_get.open = false;
                        }
                    }
                    Err(e) => self.fftw_get.status = e,
                }
            }
        if !self.fftw_get.open {
            return;
        }
        let busy = self.fftw_get.rx.is_some();
        let (mut download, mut again, mut close) = (false, false, false);
        let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
        egui::Window::new("Get FFTW").collapsible(false).default_width(560.0).show(ctx, |ui| {
            ui.label("FFTW is free software under the GPL. It is not part of this program and is never shipped with it; you get it yourself, and the program only loads it.");
            match fftw::archive_for(os, arch) {
                Some(a) => {
                    ui.label(format!(
                        "fftw.org publishes ready-made 64-bit DLLs for Windows: FFTW {}, {:.1} MB, built long ago (no AVX2 code), so FFTW may look slower here than a current build.",
                        a.version,
                        a.size as f64 / 1e6
                    ));
                    ui.label(a.url);
                    ui.label(format!(
                        "The archive is checked against a SHA-256 kept in this program and refused if it differs; {} and the licence text are unpacked into {}.",
                        a.library,
                        fetch::data_dir().map_or_else(|| "?".to_string(), |d| d.join("fftw").join(a.version).display().to_string())
                    ));
                    ui.add_enabled_ui(!busy, |ui| {
                        if ui.button("Download").clicked() {
                            download = true;
                        }
                    });
                }
                None => {
                    ui.label("fftw.org has no program files for this system. Install FFTW with your package manager, then press Look again (the program runs no installer and asks for no administrator rights):");
                    for c in fftw::install_commands(os) {
                        ui.horizontal(|ui| {
                            ui.monospace(*c);
                            if ui.button("Copy").clicked() {
                                ui.ctx().copy_text(c.to_string());
                            }
                        });
                    }
                    if ui.button("Look again").clicked() {
                        again = true;
                    }
                }
            }
            if !self.fftw_get.status.is_empty() {
                ui.label(&self.fftw_get.status);
            }
            if ui.button("Close").clicked() {
                close = true;
            }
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

    /// Loads the library at `cpp_path`, or says why not (UI-22).
    fn load_cpp(&mut self) {
        match Cpp::load(std::path::Path::new(self.cpp_path.trim())) {
            Ok(c) => {
                self.cpp_message = format!("C++ OTFFT {} loaded: it is timed next to the others.", c.version());
                self.cpp = Some(Arc::new(c));
            }
            Err(e) => {
                self.cpp = None;
                self.cpp_message = e.to_string();
            }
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
        self.get.status = "Looking at the release page...".to_string();
    }

    /// Downloads the files of the plan the user has seen, after they pressed *Download*.
    fn download(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.get.plan.clone() else { return };
        let Some(dir) = fetch::data_dir() else {
            self.get.status = "No data folder found for this user.".to_string();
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
        self.get.status = "Downloading and checking the files...".to_string();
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
            FetchMsg::Plan(Err(e)) => self.get.status = e,
            FetchMsg::Done(Ok(path)) => {
                self.cpp_path = path.display().to_string();
                self.load_cpp();
                self.get.status = self.cpp_message.clone();
                self.get.plan = None;
                if self.cpp.is_some() {
                    self.get.open = false;
                }
            }
            FetchMsg::Done(Err(e)) => self.get.status = e,
        }
    }

    fn get_window(&mut self, ctx: &egui::Context) {
        self.poll_get();
        if !self.get.open {
            return;
        }
        let busy = self.get.rx.is_some();
        let (mut look, mut download, mut close) = (false, false, false);
        egui::Window::new("Get C++ OTFFT").collapsible(false).default_width(560.0).show(ctx, |ui| {
            ui.label(format!(
                "This looks at https://github.com/{}/releases for the library file that the C++ project publishes for your system. Only file names are requested; nothing about you or this machine is sent.",
                fetch::REPOSITORY
            ));
            ui.add_enabled_ui(!busy, |ui| {
                ui.checkbox(&mut self.get.prerelease, "Include pre-releases")
                    .on_hover_text("The C++ project has published only pre-releases of the C library so far.");
                if ui.button("Look at the release page").clicked() {
                    look = true;
                }
            });
            if let Some(p) = &self.get.plan {
                ui.separator();
                ui.label(format!(
                    "C++ OTFFT {}, release {}{}. {:.1} MB in {} files, stored in {}:",
                    p.library_version,
                    p.tag,
                    if p.prerelease { " (pre-release)" } else { "" },
                    p.total_size() as f64 / 1e6,
                    p.files.len(),
                    fetch::data_dir().map_or_else(|| "?".to_string(), |d| d.join("cpp").join(&p.tag).display().to_string())
                ));
                for f in &p.files {
                    ui.label(format!("{}   {} bytes   {}", f.install_name, f.size, f.url));
                }
                ui.label("Each file is checked against the SHA-256 and the size in the release's manifest and is not stored if it differs. Nothing is run before that.");
                ui.add_enabled_ui(!busy, |ui| {
                    if ui.button("Download").clicked() {
                        download = true;
                    }
                });
            }
            if !self.get.status.is_empty() {
                ui.label(&self.get.status);
            }
            if ui.button("Close").clicked() {
                close = true;
            }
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

    /// Opens the file dialog for the library (UI-21: *Choose file...*).
    fn choose_cpp(&mut self) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let file = rfd::FileDialog::new()
                .set_title("C++ OTFFT library (otfft_c)")
                .add_filter("shared library", &["dll", "so", "dylib"])
                .add_filter("all files", &["*"])
                .pick_file();
            let _ = tx.send(file);
        });
        self.picking = Some(rx);
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        if let Some(rx) = &self.picking {
            match rx.try_recv() {
                Ok(file) => {
                    self.picking = None;
                    if let Some(f) = file {
                        self.cpp_path = f.display().to_string();
                        self.load_cpp();
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
                Err(_) => self.picking = None,
            }
        }
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!self.is_running(), |ui| {
                egui::ComboBox::from_label("Preset").selected_text(self.preset.description()).show_ui(ui, |ui| {
                    for p in [Preset::Quick, Preset::Standard, Preset::Profile, Preset::Custom] {
                        ui.selectable_value(&mut self.preset, p, p.description());
                    }
                });
                ui.checkbox(&mut self.pin_and_raise, "Pin to one CPU and raise priority")
                    .on_hover_text("Steadier numbers: the measuring thread stays on one core and runs at higher priority. Only that thread is changed, and only during the run.");
            });
            if self.is_running() {
                if ui.button("Cancel").clicked() {
                    self.cancel();
                }
            } else {
                let ready = self.preset != Preset::Custom || self.custom.plan().is_ok();
                if ui.add_enabled(ready, egui::Button::new("Start")).clicked() {
                    self.start(&ui.ctx().clone());
                }
            }
        });
        if self.preset == Preset::Custom {
            ui.add_enabled_ui(!self.is_running(), |ui| custom_form(ui, &mut self.custom));
        }
        ui.add_enabled_ui(!self.is_running(), |ui| {
            ui.horizontal(|ui| {
                ui.label("C++ OTFFT library (optional):");
                ui.add(egui::TextEdit::singleline(&mut self.cpp_path).hint_text("path to otfft_c .dll / .so / .dylib").desired_width(320.0));
                if ui.add_enabled(self.picking.is_none(), egui::Button::new("Choose file...")).clicked() {
                    self.choose_cpp();
                }
                if ui.button("Get C++ OTFFT...").clicked() {
                    self.get.open = true;
                }
                if ui.button("Load").clicked() {
                    self.load_cpp();
                }
                if self.cpp.is_some() && ui.button("Don't use").clicked() {
                    self.cpp = None;
                    self.cpp_message = "C++ OTFFT is not used.".to_string();
                }
            });
        });
        if !self.cpp_message.is_empty() {
            ui.label(&self.cpp_message);
        }
        ui.add_enabled_ui(!self.is_running(), |ui| {
            ui.horizontal(|ui| {
                ui.label("FFTW (optional):");
                if self.fftw.is_some() {
                    ui.checkbox(&mut self.use_fftw, "Use it");
                }
                if ui.button("Get FFTW...").clicked() {
                    self.fftw_get.open = true;
                }
                if ui.button("Choose file...").clicked()
                    && let Some(f) = rfd::FileDialog::new()
                        .set_title("FFTW 3 library (libfftw3)")
                        .add_filter("shared library", &["dll", "so", "dylib"])
                        .pick_file()
                    {
                        self.load_fftw_file(&f);
                    }
                ui.label(&self.fftw_message);
            });
        });
        if let Some(r) = &self.running {
            let (frac, text) = match &r.progress {
                Some(p) => (p.fraction as f32, format!("{} N = {}, {} of {}, {}", p.kind, p.length, p.done + 1, p.total, time_left(r.estimate, r.started.elapsed()))),
                None => (0.0, "starting".to_string()),
            };
            let text = if self.cancelled { format!("cancelling... {text}") } else { text };
            ui.add(egui::ProgressBar::new(frac).text(text));
            // the time left counts down between two lengths
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        } else if self.cancelled && self.profile.is_some() {
            ui.label("Cancelled: the results so far are kept.");
        }
    }

    fn save_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let can = self.profile.as_ref().is_some_and(|p| !p.measurements.is_empty()) && !self.is_running();
            if ui.add_enabled(can, egui::Button::new("Save profile...")).clicked() {
                self.open_review();
            }
            let mut can_send = false;
            if let Some(p) = &self.profile {
                can_send = self.saved.is_some();
                let subject = share::mail_subject(p);
                let name = self.saved.as_ref().and_then(|s| s.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if ui.add_enabled(can_send, egui::Button::new("Show file")).clicked()
                    && let Some(path) = &self.saved
                {
                    show_file(path);
                }
                match share::profile_address() {
                    Some(addr) => {
                        if ui.add_enabled(can_send, egui::Button::new("Send by e-mail")).clicked() {
                            open_url(&share::mailto(addr, &subject, &share::mail_body(&name)));
                            self.message = "Your mail program opens: attach the saved file and send.".to_string();
                        }
                    }
                    None => {
                        ui.label("(no profile address in this build)");
                    }
                }
                if ui.button("Copy subject").clicked() {
                    ui.ctx().copy_text(subject);
                }
                if let Some(addr) = share::profile_address()
                    && ui.button("Copy address").clicked()
                {
                    ui.ctx().copy_text(addr.to_string());
                }
            }
            let _ = can_send;
            ui.label(&self.message);
        });
    }

    /// What will be written, shown before anything is (UI-11).
    fn review_window(&mut self, ctx: &egui::Context) {
        let Some(text) = self.review.clone() else { return };
        let (mut save, mut cancel) = (false, false);
        egui::Window::new("Save profile").collapsible(false).default_width(560.0).show(ctx, |ui| {
            ui.label("This is exactly what will be written. It holds the CPU, the system and the timings; no user name, host name or path.");
            if let Some(p) = &self.profile {
                ui.label(format!(
                    "{} measurements, {} bytes. Machine: {}, {} {}.",
                    p.measurements.len(),
                    text.len(),
                    p.machine.cpu_brand,
                    p.machine.os,
                    p.machine.arch
                ));
            }
            ui.horizontal(|ui| {
                ui.label("File:");
                ui.add(egui::TextEdit::singleline(&mut self.save_path).desired_width(420.0));
            });
            egui::CollapsingHeader::new("Show the whole file").show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(&text).monospace()).wrap_mode(egui::TextWrapMode::Extend));
                });
            });
            ui.horizontal(|ui| {
                save = ui.button("Save").clicked();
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

/// The fields of a custom run (UI-2), with what is wrong with them underneath.
fn custom_form(ui: &mut egui::Ui, c: &mut Custom) {
    ui.group(|ui| {
        egui::Grid::new("custom").num_columns(2).show(ui, |ui| {
            ui.label("Transforms");
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.complex, "complex");
                ui.checkbox(&mut c.real, "real (even lengths)");
            });
            ui.end_row();
            ui.label("Lengths");
            ui.add(egui::TextEdit::singleline(&mut c.lengths).hint_text("16, 1000, 2^10..2^20").desired_width(320.0));
            ui.end_row();
            ui.label("otfft-rs");
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.classes, "every class");
                ui.checkbox(&mut c.all_isas, "every instruction set");
            });
            ui.end_row();
            ui.label("Compare with");
            ui.checkbox(&mut c.rustfft, "RustFFT / realfft").on_hover_text("Results are checked against them either way. C++ OTFFT and FFTW are chosen below.");
            ui.end_row();
            ui.label("Threads");
            ui.add(egui::TextEdit::singleline(&mut c.threads).hint_text("none; or 2, 4 (complex, from 2^19)").desired_width(320.0));
            ui.end_row();
            ui.label("Samples");
            let mut half = c.samples / 2;
            ui.add(egui::Slider::new(&mut half, 1..=25).custom_formatter(|h, _| format!("{}", 2 * h as usize + 1)).custom_parser(|s| s.parse::<usize>().ok().map(|n| (n / 2) as f64)))
                .on_hover_text("Samples per measurement; the result is their median.");
            c.samples = 2 * half + 1;
            ui.end_row();
        });
        if let Err(e) = c.plan() {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    });
}

/// What the results area shows: the kind, lines or bars, and whether each class gets a line.
pub struct View {
    kind: String,
    classes: bool,
    bars: bool,
}

impl Default for View {
    fn default() -> Self {
        View { kind: "complex".to_string(), classes: false, bars: false }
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

fn cell(p: &Profile, kind: &str, lib: &str, n: usize, ui: &mut egui::Ui) {
    match find(p, kind, lib, None, n) {
        Some(m) if !m.correct => ui.colored_label(egui::Color32::RED, "wrong result"),
        Some(m) => ui.label(format!("{:.0}{}", m.median_ns.unwrap_or(0.0), if m.noisy { " (noisy)" } else { "" })),
        None => ui.label("-"),
    };
}

fn results(ui: &mut egui::Ui, p: &Profile, view: &mut View) {
    let mut kinds: Vec<&str> = p.measurements.iter().map(|m| m.kind.as_str()).collect();
    kinds.dedup();
    if !kinds.contains(&view.kind.as_str()) {
        view.kind = kinds.first().map_or("complex", |k| *k).to_string();
    }
    let extras: Vec<(&str, &str)> = [(CPP, "C++ OTFFT"), (FFTW, "FFTW")]
        .into_iter()
        .filter(|(lib, _)| p.measurements.iter().any(|m| m.library == *lib))
        .collect();
    let has_classes = p.measurements.iter().any(|m| m.class.is_some());
    ui.horizontal(|ui| {
        for k in &kinds {
            ui.selectable_value(&mut view.kind, k.to_string(), *k);
        }
        ui.separator();
        ui.selectable_value(&mut view.bars, false, "Lines");
        ui.selectable_value(&mut view.bars, true, "Bars");
        if has_classes && !view.bars {
            ui.checkbox(&mut view.classes, "a line for each class");
        }
    });
    let kind = view.kind.clone();
    let other = if kind == "real" { "realfft" } else { "rustfft" };
    let mut lengths: Vec<usize> = p.measurements.iter().filter(|m| m.kind == kind).map(|m| m.length).collect();
    lengths.sort_unstable();
    lengths.dedup();
    let chart_note = if view.bars {
        "Bars: time relative to otfft-rs at the same length; a bar above 1 is slower than otfft-rs."
    } else {
        "Dots: lengths that are not powers of two."
    };
    ui.label(format!(
        "One {kind} forward transform, one thread (lower is better). Ratio: the other library's time divided by otfft-rs's; above 1, otfft-rs is faster. {chart_note}"
    ));
    let libs: Vec<&str> = ["otfft-rs", other].into_iter().chain(extras.iter().map(|(l, _)| *l)).collect();
    let mut classes: Vec<String> =
        p.measurements.iter().filter(|m| m.kind == kind).filter_map(|m| m.class.clone()).collect();
    classes.sort();
    classes.dedup();
    if view.bars {
        bar_plot(ui, p, &kind, &libs, &lengths);
    } else {
    Plot::new("times").legend(Legend::default()).height(260.0).x_axis_label("log2 N").y_axis_label("log10 ns").show(ui, |plot| {
        let points = |lib: &str, class: Option<&str>, pow2: bool| -> Vec<[f64; 2]> {
            lengths
                .iter()
                .filter(|n| n.is_power_of_two() == pow2)
                .filter_map(|&n| median(p, &kind, lib, class, n).map(|t| [(n as f64).log2(), t.log10()]))
                .collect()
        };
        for lib in libs.iter().copied() {
            plot.line(Line::new(lib, PlotPoints::from(points(lib, None, true))));
            let dots = points(lib, None, false);
            if !dots.is_empty() {
                plot.points(Points::new(format!("{lib} (other lengths)"), PlotPoints::from(dots)).radius(3.0));
            }
        }
        if view.classes {
            for c in &classes {
                plot.line(Line::new(format!("otfft-rs {c}"), PlotPoints::from(points("otfft-rs", Some(c), true))));
            }
        }
    });
    }
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("table").striped(true).show(ui, |ui| {
            ui.strong("N");
            ui.strong("otfft-rs (ns)");
            ui.strong(format!("{other} (ns)"));
            ui.strong(format!("{other} / otfft-rs"));
            for (_, label) in &extras {
                ui.strong(format!("{label} (ns)"));
                ui.strong(format!("{label} / otfft-rs"));
            }
            if has_classes {
                ui.strong("fastest class");
                ui.strong("(ns)");
            }
            ui.end_row();
            for &n in &lengths {
                ui.label(n.to_string());
                cell(p, &kind, "otfft-rs", n, ui);
                cell(p, &kind, other, n, ui);
                match (median(p, &kind, other, None, n), median(p, &kind, "otfft-rs", None, n)) {
                    (Some(a), Some(b)) => ui.label(format!("{:.2}", a / b)),
                    _ => ui.label("-"),
                };
                for (lib, _) in &extras {
                    cell(p, &kind, lib, n, ui);
                    match (median(p, &kind, lib, None, n), median(p, &kind, "otfft-rs", None, n)) {
                        (Some(a), Some(b)) => ui.label(format!("{:.2}", a / b)),
                        _ => ui.label("-"),
                    };
                }
                if has_classes {
                    match fastest_class(p, &kind, n) {
                        Some((c, t)) => {
                            ui.label(c);
                            ui.label(format!("{t:.0}"));
                        }
                        None => {
                            ui.label("-");
                            ui.label("-");
                        }
                    }
                }
                ui.end_row();
            }
        });
        isa_table(ui, p, &kind, &lengths);
        thread_table(ui, p, &kind);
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
    let width = 0.8 / libs.len() as f64;
    let names: Vec<String> = lengths
        .iter()
        .map(|n| if n.is_power_of_two() { format!("2^{}", n.ilog2()) } else { n.to_string() })
        .collect();
    let count = names.len();
    Plot::new("bars")
        .legend(Legend::default())
        .height(260.0)
        .x_axis_label("N")
        .y_axis_label("time / otfft-rs")
        .include_y(0.0)
        // one mark per length, labelled with the length and not with its position
        .x_grid_spacer(move |_| (0..count).map(|i| GridMark { value: i as f64, step_size: 1.0 }).collect())
        .x_axis_formatter(move |mark, _| names.get(mark.value.round() as usize).cloned().unwrap_or_default())
        .show(ui, |plot| {
            for (j, (lib, times)) in libs.iter().zip(relative_times(p, kind, libs, lengths)).enumerate() {
                let offset = (j as f64 - (libs.len() - 1) as f64 / 2.0) * width;
                let bars = times.into_iter().map(|(i, r)| Bar::new(i as f64 + offset, r).width(width * 0.95)).collect();
                plot.bar_chart(BarChart::new(*lib, bars));
            }
            plot.hline(HLine::new("", 1.0).color(egui::Color32::GRAY));
        });
}

/// The fastest class per instruction set at the powers of two, for a profile that has more than one set.
fn isa_table(ui: &mut egui::Ui, p: &Profile, kind: &str, lengths: &[usize]) {
    let mut isas: Vec<&str> = Vec::new();
    for m in p.measurements.iter().filter(|m| m.kind == kind && m.library == "otfft-rs" && m.class.is_some()) {
        if let Some(i) = m.isa.as_deref()
            && !isas.contains(&i) {
                isas.push(i);
            }
    }
    if isas.len() < 2 {
        return;
    }
    egui::CollapsingHeader::new("Fastest class on each instruction set (ns)").show(ui, |ui| {
        egui::Grid::new("isa_table").striped(true).show(ui, |ui| {
            ui.strong("N");
            for i in &isas {
                ui.strong(*i);
            }
            ui.end_row();
            for &n in lengths.iter().filter(|n| n.is_power_of_two()) {
                ui.label(n.to_string());
                for i in &isas {
                    let best = p
                        .measurements
                        .iter()
                        .filter(|m| m.kind == kind && m.library == "otfft-rs" && m.length == n && m.correct && m.threads == 1)
                        .filter(|m| m.isa.as_deref() == Some(*i))
                        .filter_map(|m| Some((m.class.as_deref()?, m.median_ns?)))
                        .min_by(|a, b| a.1.total_cmp(&b.1));
                    match best {
                        Some((c, t)) => ui.label(format!("{t:.0} ({c})")),
                        None => ui.label("-"),
                    };
                }
                ui.end_row();
            }
        });
    });
}

/// One line of the threads table: a plan or a library at a length, with its best time for each thread count.
struct ThreadSeries {
    length: usize,
    label: String,
    ns: std::collections::BTreeMap<usize, f64>,
}

/// The series that have a measurement on more than one thread, by length. The classes of otfft-rs are one
/// series, with the fastest class at each count.
fn thread_series(p: &Profile, kind: &str) -> Vec<ThreadSeries> {
    let label = |m: &Measurement| match m.library.as_str() {
        CPP => "C++ OTFFT".to_string(),
        FFTW => "FFTW".to_string(),
        "otfft-rs" if m.isa.as_deref() != Some(p.machine.detected_isa.as_str()) => {
            format!("otfft-rs, {}", m.isa.as_deref().unwrap_or("?"))
        }
        "otfft-rs" if m.class.is_some() => "otfft-rs, best class".to_string(),
        other => other.to_string(),
    };
    let mut out: Vec<ThreadSeries> = Vec::new();
    for m in p.measurements.iter().filter(|m| m.kind == kind && m.correct) {
        // the classes of another instruction set are not timed on threads
        let other_set_class = m.library == "otfft-rs" && m.class.is_some() && m.isa.as_deref() != Some(p.machine.detected_isa.as_str());
        let Some(t) = m.median_ns.filter(|_| !other_set_class) else { continue };
        let name = label(m);
        let i = out.iter().position(|s| s.length == m.length && s.label == name).unwrap_or_else(|| {
            out.push(ThreadSeries { length: m.length, label: name, ns: Default::default() });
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
    egui::CollapsingHeader::new("Threads (ns, and the speed-up over one thread)").show(ui, |ui| {
        egui::Grid::new("thread_table").striped(true).show(ui, |ui| {
            ui.strong("N");
            ui.strong("");
            ui.strong("1");
            for t in &counts {
                ui.strong(t.to_string());
            }
            ui.end_row();
            for s in &series {
                ui.label(s.length.to_string());
                ui.label(&s.label);
                let one = s.ns.get(&1).copied();
                match one {
                    Some(t) => ui.label(format!("{t:.0}")),
                    None => ui.label("-"),
                };
                for t in &counts {
                    match (s.ns.get(t), one) {
                        (Some(x), Some(o)) => ui.label(format!("{x:.0} (x{:.2})", o / x)),
                        (Some(x), None) => ui.label(format!("{x:.0}")),
                        _ => ui.label("-"),
                    };
                }
                ui.end_row();
            }
        });
    });
}

/// Opens a link with the system's handler (the mail program for `mailto:`).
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
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| app.show(ui));
        out.textures_delta.clear();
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
    fn the_time_left_follows_the_share_of_the_work() {
        let s = Duration::from_secs;
        assert_eq!(estimate_total(s(5), 0.0), None);
        assert_eq!(estimate_total(Duration::from_millis(200), 0.01), None);
        assert_eq!(estimate_total(s(30), 0.25), Some(s(120)));
        assert_eq!(time_left(None, s(3)), "estimating the time left");
        assert_eq!(time_left(Some(s(120)), s(30)), "about 2 min left");
        assert_eq!(time_left(Some(s(120)), s(75)), "about 40 s left");
        assert_eq!(time_left(Some(s(120)), s(130)), "a few seconds left");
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
        let settings = Settings { preset: "profile".to_string(), kinds: vec![], lengths: vec![], pin_and_raise: false, pinned_cpu: None, priority_raised: false };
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
        let settings = Settings { preset: "quick".to_string(), kinds: vec![], lengths: vec![], pin_and_raise: false, pinned_cpu: None, priority_raised: false };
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
