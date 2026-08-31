//! Manual end-to-end check against the live game.
//!
//!   cargo run -p ocr-core --example run -- <output.good.json> <seconds>
//!
//! Open Bag → Artifacts in game, click a few pieces, watch the events.

use ocr_core::GENSHIN;
use ocr_core::pipeline::{Config, Event, start};
use std::path::PathBuf;
use std::time::Duration;

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Debug
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("[{}][{}] {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(args.next().unwrap_or_else(|| "out.good.json".into()));
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(20);

    log::set_logger(&StderrLogger).expect("logger");
    log::set_max_level(log::LevelFilter::Debug);

    let cfg = Config {
        output,
        input: None,
        rejects_dir: PathBuf::from("rejects"),
        samples_dir: None,
        models_dir: ocr_core::ocr::dev_models_dir(),
    };
    let handle = match start(&GENSHIN, cfg, |event: Event| println!("EVENT {}", serde_json::to_string(&event).unwrap())) {
        Ok(handle) => {
            println!("store already holds {} artifacts", handle.initial_count());
            handle
        }
        Err(e) => {
            eprintln!("start failed: {e}");
            std::process::exit(1);
        }
    };
    std::thread::sleep(Duration::from_secs(seconds));
    handle.stop();
    println!("stopped");
}
