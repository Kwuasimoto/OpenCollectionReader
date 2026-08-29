//! Grabs a few frames from the game window and saves them — the full
//! frame, the character composite and what the detector thinks of it — for
//! studying a screen without the pipeline in the way.
//!
//!   cargo run -p ocr-core --example grab_frame -- <out_dir> [frames=3]

use ocr_core::GENSHIN;
use ocr_core::capture::{FrameSink, run_capture};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).expect("out dir"));
    let want: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(3);
    std::fs::create_dir_all(&out).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let count = Arc::new(Mutex::new(0usize));
    let sink: FrameSink = {
        let (stop, count, out) = (Arc::clone(&stop), Arc::clone(&count), out.clone());
        Box::new(move |crops: Vec<image::RgbaImage>| {
            let mut n = count.lock().unwrap();
            if *n >= want {
                stop.store(true, Ordering::Relaxed);
                return;
            }
            let [panel, icon, tabs, column, _header]: [image::RgbaImage; 5] = crops.try_into().expect("five crops");
            let composite = GENSHIN.character.stack(&icon, &tabs, &column);
            panel.save(out.join(format!("frame{n}-panel.png"))).unwrap();
            composite.save(out.join(format!("frame{n}-composite.png"))).unwrap();
            let tab = GENSHIN.character.active_tab(&composite);
            let settled = tab.map(|t| GENSHIN.character.settled(t, &composite));
            println!("frame {n}: tab {tab:?}  element {:?}  settled {settled:?}", GENSHIN.character.element(&composite));
            *n += 1;
        })
    };
    let c = &GENSHIN.character;
    let rects = vec![GENSHIN.panel, c.icon, c.tabs_strip, c.column, c.header_name];
    if let Err(e) = run_capture(&GENSHIN, stop, Duration::from_millis(100), rects, sink) {
        eprintln!("capture: {e}");
    }
    println!("saved {} frame(s) to {}", count.lock().unwrap(), out.display());
}
