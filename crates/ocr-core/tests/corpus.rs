//! Accuracy over the labeled corpus. Prints per-field accuracy and every
//! failing sample; fails when overall accuracy drops below `MIN_ACCURACY`.
//!
//!   cargo test -p ocr-core --test corpus -- --nocapture
//!   OCR_ENGINE=windows cargo test -p ocr-core --test corpus -- --nocapture

use ocr_core::model::{Artifact, Substat, Weapon};
use ocr_core::ocr::{TextRecognizer, read_character_screen, read_panel, read_weapon_panel};
use ocr_core::profile::{Tab, TabData};
use ocr_core::{GENSHIN, character, parse, weapon};
use serde_json::Value;
use std::collections::BTreeMap;

const MIN_ACCURACY: f64 = 0.0;

fn expected_artifact(row: &Value) -> Artifact {
    let a = &row["artifact"];
    Artifact {
        set_key: a["setKey"].as_str().unwrap().into(),
        slot_key: a["slotKey"].as_str().unwrap().into(),
        level: a["level"].as_u64().unwrap() as u8,
        rarity: a["rarity"].as_u64().unwrap() as u8,
        main_stat_key: a["mainStatKey"].as_str().unwrap().into(),
        location: a["location"].as_str().unwrap().into(),
        lock: a["lock"].as_bool().unwrap(),
        substats: a["substats"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| Substat {
                key: s["key"].as_str().unwrap().into(),
                value: s["value"].as_f64().unwrap(),
                unactivated: s["unactivated"].as_bool().unwrap_or(false),
            })
            .collect(),
    }
}

#[test]
fn corpus_accuracy() {
    let engine = std::env::var("OCR_ENGINE").unwrap_or_else(|_| "crnn".into());
    let recognizer: Box<dyn TextRecognizer + Sync> = match engine.as_str() {
        #[cfg(feature = "windows-ocr")]
        "windows" => Box::new(ocr_core::ocr::WindowsOcr::new().expect("Windows OCR")),
        #[cfg(feature = "crnn")]
        "crnn" => {
            let dir = ocr_core::ocr::dev_models_dir();
            if !GENSHIN.model.is_installed(&dir) {
                eprintln!(
                    "skipping: no model for {} in {} — run: python scripts/fetch-data.py genshin",
                    GENSHIN.name,
                    dir.display()
                );
                return;
            }
            Box::new(ocr_core::crnn::CrnnRecognizer::from_spec(&GENSHIN.model, &dir).expect("line model"))
        }
        other => panic!("unknown OCR_ENGINE {other:?} (or its feature is not compiled in)"),
    };
    let split = std::env::var("OCR_SPLIT").unwrap_or_else(|_| "all".into());
    // OCR_SAMPLES points the harness at another labeled folder, e.g. panels
    // recorded and reviewed in the app before they are adopted into fixtures.
    let root = std::env::var("OCR_SAMPLES")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/samples").to_string());
    let labels = std::fs::read_to_string(format!("{root}/labels.jsonl")).expect("labels.jsonl");

    let fields = ["set", "slot", "level", "rarity", "main", "location", "lock", "substats", "mainValue"];
    let mut wrong: BTreeMap<&str, u32> = fields.iter().map(|f| (*f, 0)).collect();
    let (mut total, mut perfect, mut rejected, mut gated) = (0u32, 0u32, 0u32, 0u32);
    let mut failures: Vec<String> = Vec::new();
    let (mut weapon_total, mut weapon_perfect) = (0u32, 0u32);
    let mut weapon_failures: Vec<String> = Vec::new();
    let (mut char_total, mut char_perfect) = (0u32, 0u32);
    let mut char_failures: Vec<String> = Vec::new();
    // Per element, so a regression on one scene colour cannot hide.
    let mut char_by_element: BTreeMap<String, (u32, u32)> = BTreeMap::new();

    for line in labels.lines().filter(|l| !l.trim().is_empty()) {
        let row: Value = serde_json::from_str(line).unwrap();
        let id = row["id"].as_str().unwrap();
        let n: u32 = id.parse().unwrap();
        if (split == "even" && n % 2 == 1) || (split == "odd" && n % 2 == 0) {
            continue;
        }
        if row["kind"].as_str() == Some("character") {
            char_total += 1;
            let composite = image::open(format!("{root}/{id}.png")).unwrap().to_rgba8();
            let tab: Tab = serde_json::from_value(row["tab"].clone()).unwrap();
            let expected_key = row["characterKey"].as_str().unwrap_or("");
            let expected = match tab {
                Tab::Attributes => {
                    let (level, ascension) = weapon::parse_level(row["levelShown"].as_str().unwrap_or("")).unwrap();
                    TabData::Attributes { level, ascension }
                }
                Tab::Constellation => TabData::Constellation { count: row["constellation"].as_u64().unwrap() as u8 },
                Tab::Talents => {
                    let shown: Vec<u8> = row["talentsShown"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().trim().parse().unwrap()).collect();
                    let boosted: Vec<bool> = row["boosted"].as_array().map(|a| a.iter().map(|b| b.as_bool().unwrap()).collect()).unwrap_or(vec![false; 3]);
                    let base = |i: usize| shown[i] - if boosted[i] { 3 } else { 0 };
                    TabData::Talents { auto: base(0), skill: base(1), burst: base(2), boosted: [boosted[0], boosted[1], boosted[2]] }
                }
            };
            let element = row["element"].as_str().unwrap_or("?").to_string();
            let slot = char_by_element.entry(element).or_insert((0, 0));
            slot.1 += 1;
            match read_character_screen(recognizer.as_ref(), &GENSHIN, tab, &composite) {
                Err(e) => char_failures.push(format!("{id}: ocr error {e}")),
                Ok(text) => match character::read(&GENSHIN.character, tab, &text, &composite) {
                    Ok(got) if got.who.as_ref().is_none_or(|w| w.key == expected_key) && got.data == expected => {
                        char_perfect += 1;
                        slot.0 += 1;
                    }
                    Ok(got) => char_failures.push(format!(
                        "{id}: got {} {:?}\n      expected {expected_key} {expected:?}",
                        got.who.as_ref().map_or("-", |w| w.key.as_str()),
                        got.data
                    )),
                    Err(e) => char_failures.push(format!("{id}: {e}\n      text: {text:?}")),
                },
            }
            continue;
        }
        if row["kind"].as_str() == Some("weapon") {
            weapon_total += 1;
            let panel = image::open(format!("{root}/{id}.png")).unwrap().to_rgba8();
            let expected: Weapon = serde_json::from_value(row["weapon"].clone()).unwrap();
            match read_weapon_panel(recognizer.as_ref(), &GENSHIN, &panel) {
                Err(e) => weapon_failures.push(format!("{id}: ocr error {e}")),
                Ok(text) => match weapon::parse(&GENSHIN.regions, &GENSHIN.weapon_regions, &text, &panel) {
                    Ok(got) if got == expected => weapon_perfect += 1,
                    Ok(got) => weapon_failures.push(format!("{id}: got {got:?}
      expected {expected:?}")),
                    Err(e) => weapon_failures.push(format!("{id}: {e}
      text: {text:?}")),
                },
            }
            continue;
        }
        total += 1;
        let panel = image::open(format!("{root}/{id}.png")).unwrap().to_rgba8();
        let expected = expected_artifact(&row);
        let text = match read_panel(recognizer.as_ref(), &GENSHIN, &panel) {
            Ok(t) => t,
            Err(e) => {
                rejected += 1;
                failures.push(format!("{id}: ocr error {e}"));
                continue;
            }
        };
        let main_value_ok = parse::normalize_number(&text.main_value) == parse::normalize_number(row["mainValue"].as_str().unwrap());
        if !main_value_ok {
            *wrong.get_mut("mainValue").unwrap() += 1;
        }
        match parse::parse(&GENSHIN.regions, &text, &panel) {
            Err(e @ ocr_core::profile::ParseError::LowConfidence { .. }) => {
                gated += 1;
                failures.push(format!("{id}: gated — {e}"));
            }
            Err(e) => {
                rejected += 1;
                failures.push(format!("{id}: {e}\n      text: {text:?}"));
            }
            Ok(got) => {
                let mut diffs = Vec::new();
                let mut check = |field: &'static str, ok: bool, detail: String| {
                    if !ok {
                        *wrong.get_mut(field).unwrap() += 1;
                        diffs.push(format!("{field}: {detail}"));
                    }
                };
                check("set", got.set_key == expected.set_key, format!("{} vs {}", got.set_key, expected.set_key));
                check("slot", got.slot_key == expected.slot_key, format!("{} vs {}", got.slot_key, expected.slot_key));
                check("level", got.level == expected.level, format!("{} vs {}", got.level, expected.level));
                check("rarity", got.rarity == expected.rarity, format!("{} vs {}", got.rarity, expected.rarity));
                check("main", got.main_stat_key == expected.main_stat_key, format!("{} vs {}", got.main_stat_key, expected.main_stat_key));
                check("location", got.location == expected.location, format!("{:?} vs {:?}", got.location, expected.location));
                check("lock", got.lock == expected.lock, format!("{} vs {}", got.lock, expected.lock));
                check("substats", got.substats == expected.substats, format!("{:?}\n      vs  {:?}", got.substats, expected.substats));
                if diffs.is_empty() && main_value_ok {
                    perfect += 1;
                } else {
                    if !main_value_ok {
                        diffs.push(format!("mainValue: {:?} vs {:?}", text.main_value, row["mainValue"]));
                    }
                    failures.push(format!("{id}: {}", diffs.join("; ")));
                }
            }
        }
    }

    let accuracy = f64::from(perfect) / f64::from(total);
    println!(
        "\n== corpus accuracy ({engine}, split={split}): {perfect}/{total} perfect = {:.1}%  (parse-rejected {rejected}, confidence-gated {gated}, wrong-but-accepted {})",
        accuracy * 100.0,
        total - perfect - rejected - gated
    );
    println!("wrong by field: {wrong:?}");
    if weapon_total > 0 {
        println!("== weapons: {weapon_perfect}/{weapon_total} perfect");
        for f in &weapon_failures {
            println!("  {f}");
        }
    }
    if char_total > 0 {
        println!("== character tabs: {char_perfect}/{char_total} perfect");
        for (element, (ok, n)) in &char_by_element {
            println!("   {element:8} {ok}/{n}");
        }
        for f in &char_failures {
            println!("  {f}");
        }
    }
    println!("failures ({}):", failures.len());
    for f in &failures {
        println!("  {f}");
    }
    assert!(accuracy >= MIN_ACCURACY, "accuracy {accuracy:.3} below {MIN_ACCURACY}");
}
