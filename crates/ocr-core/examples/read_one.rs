//! Reads one or more panel images with the embedded model and prints every
//! region's text and confidence — the quickest way to see why a panel was
//! gated or misread.
//!
//!   cargo run -p ocr-core --example read_one -- fixtures/samples/076.png

use ocr_core::GENSHIN;
use ocr_core::crnn::CrnnRecognizer;
use ocr_core::layout::Region;
use ocr_core::ocr::{TextRecognizer, crop, read_character_screen, read_panel, read_weapon_panel};
use ocr_core::profile::Kind;

fn main() {
    let crnn = CrnnRecognizer::from_spec(&GENSHIN.model, &ocr_core::ocr::dev_models_dir()).expect("line model");
    let recognizer: &(dyn TextRecognizer + Sync) = &crnn;
    // Characters the model was unsure about in a single-line region.
    let hesitations = |region: Region, panel: &image::RgbaImage| -> String {
        crnn.recognize_chars(region, &crop(panel, region))
            .map(|chars| chars.iter().filter(|(_, p)| *p < 0.9).map(|(c, p)| format!("{c:?}@{p:.2}")).collect::<Vec<_>>().join(" "))
            .unwrap_or_default()
    };
    for path in std::env::args().skip(1) {
        let panel = image::open(&path).expect("open panel").to_rgba8();
        if GENSHIN.character.is_composite(&panel) {
            let screen = &GENSHIN.character;
            println!("== {path} (character screen)");
            let Some(tab) = screen.active_tab(&panel) else {
                println!("  no data tab open");
                continue;
            };
            let t = read_character_screen(recognizer, &GENSHIN, tab, &panel).expect("read character screen");
            let c = &t.confidence;
            println!("  tab {tab:?}  element {:?}  settled {}", screen.element(&panel), screen.settled(tab, &panel));
            println!("  name        {:5.2}  {:?}", c.name, t.name);
            println!("  level       {:5.2}  {:?}", c.level, t.level);
            for i in 0..3 {
                println!("  talent{i}     {:5.2}  {:?}  box y={}", c.talents[i], t.talents[i], t.talent_boxes[i].y);
            }
            println!("  candidates  {:?}", screen.talent_candidates(&panel).iter().map(|r| r.rect.y).collect::<Vec<_>>());
            continue;
        }
        let text = read_panel(recognizer, &GENSHIN, &panel).expect("read panel");
        let c = &text.confidence;
        println!("== {path}");
        println!("  name        {:5.2}  {:?}", c.name, text.name);
        println!("  slot        {:5.2}  {:?}", c.slot, text.slot);
        println!("  main_label  {:5.2}  {:?}", c.main_label, text.main_label);
        println!("  main_value  {:5.2}  {:?}", c.main_value, text.main_value);
        println!("  level       {:5.2}  {:?}", c.level, text.level);
        for (i, (row, conf)) in text.rows.iter().zip(&c.rows).enumerate() {
            let unsure = if *conf < 0.9 { format!("   unsure: {}", hesitations(GENSHIN.regions.body_row(i), &panel)) } else { String::new() };
            println!("  row{i}        {conf:5.2}  {row:?}{unsure}");
        }
        println!("  equipped    {:5.2}  {:?}", c.equipped, text.equipped);
        if (GENSHIN.kind_of)(&text.slot) == Some(Kind::Weapon) {
            let w = read_weapon_panel(recognizer, &GENSHIN, &panel).expect("read weapon panel");
            let c = &w.confidence;
            println!("  -- weapon regions --");
            println!("  kind        {:5.2}  {:?}", c.kind, w.kind);
            println!("  secondary   {:5.2}  {:?}  {:5.2}  {:?}", c.secondary_label, w.secondary_label, c.secondary_value, w.secondary_value);
            println!("  base_atk    {:5.2}  {:?}", c.base_atk, w.base_atk);
            println!("  level       {:5.2}  {:?}", c.level, w.level);
            println!("  refinement  {:5.2}  {:?}", c.refinement, w.refinement);
        }
    }
}
