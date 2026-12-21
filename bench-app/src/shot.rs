//! A picture of the window for the documentation (UI-26, D105): with `OTFFT_BENCH_SCREENSHOT=<file.png>`
//! the window opens the profile named by `OTFFT_BENCH_OPEN` (if any), lets it draw a few frames, writes
//! what it shows as a PNG through eframe's own screenshot command, and closes. Nothing leaves the
//! machine; the picture is what the window draws, in the theme it uses.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Frames drawn before the picture is taken, so that the layout and the charts have settled.
const SETTLE_FRAMES: u32 = 10;

pub struct Screenshot {
    out: PathBuf,
    frames: u32,
    asked: bool,
    done: Arc<AtomicBool>,
}

impl Screenshot {
    /// The screenshot asked for by `OTFFT_BENCH_SCREENSHOT`, if any.
    pub fn from_env() -> Option<Screenshot> {
        let out = std::env::var_os("OTFFT_BENCH_SCREENSHOT")?;
        Some(Screenshot { out: PathBuf::from(out), frames: 0, asked: false, done: Arc::new(AtomicBool::new(false)) })
    }

    /// Whether to show the *Spectrum* view (UI-29) in place of the benchmark: `OTFFT_BENCH_VIEW=spectrum`.
    pub fn spectrum_view() -> bool {
        std::env::var("OTFFT_BENCH_VIEW").is_ok_and(|v| v == "spectrum")
    }

    /// The profile to show first, from `OTFFT_BENCH_OPEN`.
    pub fn profile_to_open() -> Option<PathBuf> {
        std::env::var_os("OTFFT_BENCH_OPEN").map(PathBuf::from)
    }

    /// Called once a frame: asks for the picture after `SETTLE_FRAMES`, and closes the window once it is written.
    pub fn frame(&mut self, ctx: &egui::Context) {
        if self.done.load(Ordering::Acquire) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.frames += 1;
        ctx.request_repaint();
        if self.frames < SETTLE_FRAMES || self.asked {
            return;
        }
        self.asked = true;
        let (out, done, repaint) = (self.out.clone(), self.done.clone(), ctx.clone());
        ctx.request_screenshot(move |image| {
            match write_png(&image, &out) {
                Ok(()) => eprintln!("wrote {}", out.display()),
                Err(e) => eprintln!("cannot write {}: {e}", out.display()),
            }
            done.store(true, Ordering::Release);
            repaint.request_repaint();
        });
    }
}

/// Writes an image of the window as an 8-bit RGBA PNG.
pub fn write_png(image: &egui::ColorImage, out: &std::path::Path) -> Result<(), String> {
    let [w, h] = image.resolution();
    let bytes: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    let buffer = image::RgbaImage::from_raw(w as u32, h as u32, bytes).ok_or("the size does not fit the pixels")?;
    buffer.save_with_format(out, image::ImageFormat::Png).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_image_is_written_as_a_png_of_its_size_and_pixels() {
        let mut image = egui::ColorImage::filled([3, 2], egui::Color32::from_rgb(10, 20, 30));
        image.pixels_mut()[4] = egui::Color32::from_rgb(200, 100, 0);
        let out = std::env::temp_dir().join(format!("otfft-bench-shot-{}.png", std::process::id()));
        write_png(&image, &out).unwrap();
        let back = image::open(&out).unwrap().to_rgba8();
        let _ = std::fs::remove_file(&out);
        assert_eq!(back.dimensions(), (3, 2));
        assert_eq!(back.get_pixel(0, 0).0, [10, 20, 30, 255]);
        assert_eq!(back.get_pixel(1, 1).0, [200, 100, 0, 255]);
    }
}
