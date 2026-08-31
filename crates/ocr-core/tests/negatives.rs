//! Panels that pass the colour anchors but are not artifacts (weapons,
//! gadgets, the map) must come out as `NotAnArtifact`, never as an artifact
//! and never as a reject worth a file.

use ocr_core::GENSHIN;
use ocr_core::ocr::{build_recognizer, read_panel};
use ocr_core::parse;
use ocr_core::profile::ParseError;

#[test]
fn non_artifact_panels_are_skipped() {
    let models = ocr_core::ocr::dev_models_dir();
    if !GENSHIN.model.is_installed(&models) {
        eprintln!(
            "skipping: no model in {} — run: python scripts/fetch-data.py genshin",
            models.display()
        );
        return;
    }
    let recognizer = build_recognizer(&GENSHIN, &models).expect("recognizer");
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/negatives");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).expect("fixtures/negatives") {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|x| x != "png") {
            continue;
        }
        let panel = image::open(&path).unwrap().to_rgba8();
        let text = read_panel(recognizer.as_ref(), &GENSHIN, &panel).unwrap();
        let result = parse::parse(&GENSHIN.regions, &text, &panel);
        assert!(
            matches!(result, Err(ParseError::NotAnArtifact(_))),
            "{}: expected NotAnArtifact, got {result:?} (slot text {:?})",
            path.display(),
            text.slot
        );
        checked += 1;
    }
    assert_eq!(checked, 3);
}
