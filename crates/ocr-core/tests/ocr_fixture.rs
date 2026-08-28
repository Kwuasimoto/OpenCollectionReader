//! Reads every region of the Storm Cage fixture through Windows OCR.
//! Skips with a message when the engine is unavailable on this machine.

use image::RgbaImage;
use ocr_core::ocr::{WindowsOcr, read_panel};
use ocr_core::vocab::normalize;

pub fn fixture() -> RgbaImage {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
    image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
}

/// Loose comparison for raw OCR output: case and punctuation dropped, and the
/// two digit misreads the parser corrects anyway (`O`→`0`, `l`→`1`) applied.
fn loosely(s: &str) -> String {
    normalize(s).replace('o', "0").replace('l', "1")
}

#[test]
fn reads_every_region_of_storm_cage_fixture() {
    let Ok(ocr) = WindowsOcr::new() else {
        eprintln!("skipping: Windows OCR engine unavailable");
        return;
    };
    let text = read_panel(&ocr, &fixture()).unwrap();

    assert_eq!(loosely(&text.name), loosely("Storm Cage"));
    assert_eq!(loosely(&text.slot), loosely("Sands of Eon"));
    assert_eq!(loosely(&text.main_label), loosely("Energy Recharge"));
    assert_eq!(loosely(&text.main_value), loosely("51.8%"));
    assert_eq!(loosely(&text.level), loosely("+20"));
    assert_eq!(loosely(&text.subs[0]), loosely("CRIT Rate+6.6%"));
    assert_eq!(loosely(&text.subs[1]), loosely("HP+4.1%"));
    assert_eq!(loosely(&text.subs[2]), loosely("ATK+49"));
    assert_eq!(loosely(&text.subs[3]), loosely("CRIT DMG+14.0%"));
    assert_eq!(loosely(&text.set), loosely("Emblem of Severed Fate:"));
    assert_eq!(loosely(&text.equipped), loosely("Equipped: Xiangling"));
}
