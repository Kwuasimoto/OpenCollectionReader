//! Saves every new artifact panel while you click through Bag → Artifacts.
//!
//!   cargo run -p ocr-core --example capture_samples -- fixtures/samples [seconds]
//!
//! Uses the same detector as the pipeline: a panel is saved once it has held
//! still for two samples and differs from the last one saved.

use image::RgbaImage;
use ocr_core::GENSHIN;
use ocr_core::capture::{self, CaptureError};
use ocr_core::detect::Detector;
use ocr_core::pipeline::SAMPLE_INTERVAL;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "fixtures/samples".into()));
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(900);
    std::fs::create_dir_all(&dir).expect("create sample dir");

    let mut next = std::fs::read_dir(&dir)
        .map(|rd| rd.filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "png")).count())
        .unwrap_or(0);

    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = Arc::clone(&stop);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(seconds));
            stop.store(true, Ordering::Relaxed);
        });
    }

    let mut detector = Detector::for_panels(&GENSHIN);
    let save_dir = dir.clone();
    let on_panel = Box::new(move |sample: RgbaImage| {
        if let Some(panel) = detector.observe(&sample) {
            next += 1;
            let path = save_dir.join(format!("{next:03}.png"));
            match panel.save(&path) {
                Ok(()) => println!("saved {}", path.display()),
                Err(e) => eprintln!("could not save {}: {e}", path.display()),
            }
        }
    });

    println!("watching for {seconds}s; click through your artifacts. Saving to {}", dir.display());
    match capture::run_capture(&GENSHIN, stop, SAMPLE_INTERVAL, on_panel) {
        Ok(()) => println!("done"),
        Err(CaptureError::WindowNotFound(title)) => {
            eprintln!("{title} window not found — is the game running?");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
