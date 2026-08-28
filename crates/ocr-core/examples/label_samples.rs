//! First-pass labels for the sample corpus: runs the current recognizer and
//! parser over every `fixtures/samples/*.png` and writes one JSON line per
//! sample to `fixtures/samples/drafts.jsonl`. A human (or Claude) then
//! reviews each image against its draft and writes the ground truth.
//!
//!   cargo run -p ocr-core --example label_samples

use ocr_core::ocr::{WindowsOcr, read_panel};
use ocr_core::parse;
use serde_json::json;
use std::io::Write;

fn main() {
    let dir = std::path::Path::new("fixtures/samples");
    let ocr = WindowsOcr::new().expect("Windows OCR engine");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .expect("fixtures/samples")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    paths.sort();

    let mut out = std::fs::File::create(dir.join("drafts.jsonl")).expect("drafts.jsonl");
    let (mut ok, mut failed) = (0, 0);
    for path in &paths {
        let id = path.file_stem().unwrap().to_string_lossy().to_string();
        let panel = image::open(path).expect("png").to_rgba8();
        let line = match read_panel(&ocr, &panel) {
            Err(e) => json!({ "id": id, "error": format!("ocr: {e}") }),
            Ok(text) => match parse::parse(&text, &panel) {
                Ok(artifact) => {
                    ok += 1;
                    json!({ "id": id, "name": text.name, "mainValue": text.main_value, "artifact": artifact, "text": panel_text_json(&text) })
                }
                Err(e) => {
                    failed += 1;
                    json!({ "id": id, "name": text.name, "mainValue": text.main_value, "error": e.to_string(), "text": panel_text_json(&text) })
                }
            },
        };
        writeln!(out, "{line}").unwrap();
    }
    println!("{} samples: {ok} parsed, {failed} rejected → {}", paths.len(), dir.join("drafts.jsonl").display());
}

fn panel_text_json(t: &ocr_core::ocr::PanelText) -> serde_json::Value {
    json!({
        "slot": t.slot, "mainLabel": t.main_label, "mainValue": t.main_value, "level": t.level,
        "subs": t.subs, "set": t.set, "equipped": t.equipped,
    })
}
