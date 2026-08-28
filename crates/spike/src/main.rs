//! Throwaway spike. Answers two questions before real code is written:
//!   1. Can we grab a frame of the Genshin window via WGC?      `spike capture <out.png>`
//!   2. Does Windows.Media.Ocr read the artifact panel well?    `spike ocr <in.png>`

use std::path::PathBuf;

type BoxError = Box<dyn std::error::Error + Send + Sync>;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [cmd, path] if cmd == "capture" => capture::run(PathBuf::from(path)),
        [cmd, path, ..] if cmd == "ocr" => ocr::run(PathBuf::from(path)),
        [cmd, n] if cmd == "bench" => bench::run(n.parse().unwrap_or(120)),
        _ => {
            eprintln!("usage: spike capture <out.png> | spike ocr <in.png> [x y w h] | spike bench <frames>");
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

mod capture {
    use super::BoxError;
    use std::path::PathBuf;
    use windows_capture::{
        capture::{Context, GraphicsCaptureApiHandler},
        encoder::ImageFormat,
        frame::Frame,
        graphics_capture_api::InternalCaptureControl,
        settings::{
            ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
            MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
        },
        window::Window,
    };

    struct Grab {
        out: PathBuf,
        frames: u32,
    }

    impl GraphicsCaptureApiHandler for Grab {
        type Flags = PathBuf;
        type Error = BoxError;

        fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
            Ok(Self { out: ctx.flags, frames: 0 })
        }

        fn on_frame_arrived(
            &mut self,
            frame: &mut Frame<'_>,
            control: InternalCaptureControl,
        ) -> Result<(), Self::Error> {
            self.frames += 1;
            // The first frame or two from WGC can be black; wait for a real one.
            if self.frames < 3 {
                return Ok(());
            }
            println!(
                "frame #{} {}x{} {:?}",
                self.frames,
                frame.width(),
                frame.height(),
                frame.color_format()
            );
            frame.save_as_image(&self.out, ImageFormat::Png)?;
            println!("saved {}", self.out.display());
            control.stop();
            Ok(())
        }
    }

    pub fn run(out: PathBuf) -> Result<(), BoxError> {
        let window = Window::from_contains_name("Genshin Impact")?;
        println!(
            "window: {:?} {}x{} pid={}",
            window.title()?,
            window.width()?,
            window.height()?,
            window.process_id()?
        );
        let settings = Settings::new(
            window,
            CursorCaptureSettings::Default,
            DrawBorderSettings::WithoutBorder,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Rgba8,
            out,
        );
        let t = std::time::Instant::now();
        Grab::start(settings).map_err(|e| format!("capture failed: {e:?}"))?;
        println!("done in {:?}", t.elapsed());
        Ok(())
    }
}

mod bench {
    //! Steady-state per-frame cost: how long does the GPU→CPU copy of the
    //! panel region take, and how fast do frames arrive?
    use super::BoxError;
    use std::time::{Duration, Instant};
    use windows_capture::{
        capture::{Context, GraphicsCaptureApiHandler},
        frame::Frame,
        graphics_capture_api::InternalCaptureControl,
        settings::{
            ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
            MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
        },
        window::Window,
    };

    const PANEL: (u32, u32, u32, u32) = (1308, 118, 503, 849);

    struct Bench {
        target: u32,
        started: Instant,
        first: Option<Instant>,
        frames: u32,
        panel_copy: Vec<Duration>,
        full_copy: Vec<Duration>,
        scratch: Vec<u8>,
        checksum: u64,
    }

    impl GraphicsCaptureApiHandler for Bench {
        type Flags = u32;
        type Error = BoxError;

        fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
            Ok(Self {
                target: ctx.flags,
                started: Instant::now(),
                first: None,
                frames: 0,
                panel_copy: Vec::new(),
                full_copy: Vec::new(),
                scratch: Vec::new(),
                checksum: 0,
            })
        }

        fn on_frame_arrived(
            &mut self,
            frame: &mut Frame<'_>,
            control: InternalCaptureControl,
        ) -> Result<(), Self::Error> {
            let now = Instant::now();
            self.first.get_or_insert(now);
            self.frames += 1;

            // What the real app does every sample: copy just the panel, hash it.
            let t = Instant::now();
            {
                let (x, y, w, h) = PANEL;
                let fb = frame.buffer_crop(x, y, x + w, y + h)?;
                let bytes = fb.as_nopadding_buffer(&mut self.scratch);
                self.checksum = bytes.iter().step_by(16).fold(self.checksum, |a, &b| a.wrapping_mul(31).wrapping_add(b as u64));
            }
            self.panel_copy.push(t.elapsed());

            // For comparison: full-frame copy, every 10th frame.
            if self.frames % 10 == 0 {
                let t = Instant::now();
                let mut fb = frame.buffer()?;
                let raw = fb.as_raw_buffer();
                self.checksum ^= raw[raw.len() / 2] as u64;
                self.full_copy.push(t.elapsed());
            }

            if self.frames >= self.target {
                let first = self.first.unwrap();
                let span = now.duration_since(first);
                let avg = |v: &[Duration]| v.iter().sum::<Duration>() / v.len().max(1) as u32;
                let max = |v: &[Duration]| v.iter().max().copied().unwrap_or_default();
                println!("time to first frame:      {:?}", first.duration_since(self.started));
                println!("frames:                   {} in {:?}  → {:.1} fps delivered", self.frames, span, self.frames as f64 / span.as_secs_f64());
                println!("panel crop copy+hash:     avg {:?}  max {:?}", avg(&self.panel_copy), max(&self.panel_copy));
                println!("full 1080p frame copy:    avg {:?}  max {:?}  (n={})", avg(&self.full_copy), max(&self.full_copy), self.full_copy.len());
                println!("(checksum {:x})", self.checksum);
                control.stop();
            }
            Ok(())
        }
    }

    pub fn run(frames: u32) -> Result<(), BoxError> {
        let window = Window::from_contains_name("Genshin Impact")?;
        let settings = Settings::new(
            window,
            CursorCaptureSettings::WithoutCursor,
            DrawBorderSettings::WithoutBorder,
            SecondaryWindowSettings::Default,
            MinimumUpdateIntervalSettings::Default,
            DirtyRegionSettings::Default,
            ColorFormat::Rgba8,
            frames,
        );
        Bench::start(settings).map_err(|e| format!("capture failed: {e:?}"))?;
        Ok(())
    }
}

mod ocr {
    use super::BoxError;
    use image::{Rgba, RgbaImage, imageops::{self, FilterType}};
    use std::path::PathBuf;
    use std::time::Instant;
    use windows::{
        Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Security::Cryptography::CryptographicBuffer,
    };

    /// (text, x, y, w, h) in the image handed to the engine.
    type Line = (String, f32, f32, f32, f32);

    /// Panel regions in fixture coordinates (503x849). `light` = light text on dark bg.
    const REGIONS: &[(&str, u32, u32, u32, u32, bool)] = &[
        ("name", 20, 8, 440, 52, true),
        ("slot", 20, 68, 300, 36, true),
        ("main_label", 20, 150, 300, 40, true),
        ("main_value", 20, 182, 300, 50, true),
        ("level", 28, 306, 90, 42, true),
        ("sub1", 54, 356, 426, 34, false),
        ("sub2", 54, 395, 426, 34, false),
        ("sub3", 54, 433, 426, 34, false),
        ("sub4", 54, 472, 426, 34, false),
        ("set", 20, 512, 400, 40, false),
        ("equipped", 80, 795, 400, 44, false),
    ];

    pub fn run(path: PathBuf) -> Result<(), BoxError> {
        let mut img = image::open(&path)?.to_rgba8();
        // Optional crop: spike ocr <png> x y w h
        let extra: Vec<u32> = std::env::args().skip(3).filter_map(|a| a.parse().ok()).collect();
        if let [x, y, w, h] = extra[..] {
            img = imageops::crop_imm(&img, x, y, w, h).to_image();
            img.save("spike-live-panel.png")?;
        }
        println!("image {}x{}", img.width(), img.height());
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;

        let mut total = std::time::Duration::ZERO;
        for &(name, x, y, w, h, light) in REGIONS {
            let crop = imageops::crop_imm(&img, x, y, w, h).to_image();
            let bin = if light { binarize_inverted(&crop, 185) } else { binarize(&crop, 160) };
            let mut cells = Vec::new();
            for (label, base) in [("raw", &crop), ("bin", &bin)] {
                for scale in [1u32, 2] {
                    let input = pad(&upscale(base, scale), 24);
                    let t = Instant::now();
                    let lines = recognize(&engine, &input)?;
                    let dt = t.elapsed();
                    if label == "bin" && scale == 1 {
                        total += dt;
                    }
                    let text: Vec<String> = lines.into_iter().map(|l| l.0).collect();
                    cells.push(format!("{label}{scale}x={:?}", text.join(" | ")));
                }
            }
            println!("{name:<10} {}", cells.join("  "));
        }
        println!("--- total for bin1x pass: {total:?}");
        Ok(())
    }

    /// Light text on dark background → black on white.
    fn binarize_inverted(img: &RgbaImage, threshold: u8) -> RgbaImage {
        let mut out = RgbaImage::from_pixel(img.width(), img.height(), Rgba([255, 255, 255, 255]));
        for (x, y, p) in img.enumerate_pixels() {
            if luma(p) > threshold {
                out.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        out
    }

    fn luma(p: &Rgba<u8>) -> u8 {
        let [r, g, b, _] = p.0;
        (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) as u8
    }

    /// Dark text on light background → black on white.
    fn binarize(img: &RgbaImage, threshold: u8) -> RgbaImage {
        let mut out = RgbaImage::from_pixel(img.width(), img.height(), Rgba([255, 255, 255, 255]));
        for (x, y, p) in img.enumerate_pixels() {
            if luma(p) < threshold {
                out.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        out
    }

    fn upscale(img: &RgbaImage, scale: u32) -> RgbaImage {
        if scale == 1 {
            return img.clone();
        }
        imageops::resize(img, img.width() * scale, img.height() * scale, FilterType::CatmullRom)
    }

    /// OCR engines miss text touching the edge; give it a white margin.
    fn pad(img: &RgbaImage, px: u32) -> RgbaImage {
        let mut out = RgbaImage::from_pixel(img.width() + 2 * px, img.height() + 2 * px, Rgba([255, 255, 255, 255]));
        imageops::overlay(&mut out, img, px as i64, px as i64);
        out
    }

    fn recognize(engine: &OcrEngine, img: &RgbaImage) -> Result<Vec<Line>, BoxError> {
        let (w, h) = (img.width(), img.height());
        let mut bgra = img.as_raw().clone();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let buffer = CryptographicBuffer::CreateFromByteArray(&bgra)?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            w as i32,
            h as i32,
            BitmapAlphaMode::Ignore,
        )?;
        let result = engine.RecognizeAsync(&bitmap)?.join()?;

        let mut out = Vec::new();
        for line in result.Lines()? {
            let text = line.Text()?.to_string();
            // OcrLine has no rect; union the word rects.
            let mut rect: Option<(f32, f32, f32, f32)> = None;
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                let (x0, y0, x1, y1) = (r.X, r.Y, r.X + r.Width, r.Y + r.Height);
                rect = Some(match rect {
                    None => (x0, y0, x1, y1),
                    Some((a, b, c, d)) => (a.min(x0), b.min(y0), c.max(x1), d.max(y1)),
                });
            }
            let (x0, y0, x1, y1) = rect.unwrap_or_default();
            out.push((text, x0, y0, x1 - x0, y1 - y0));
        }
        Ok(out)
    }
}
