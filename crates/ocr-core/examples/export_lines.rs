//! Turns the labeled corpus into training lines for the line model.
//!
//!   cargo run -p ocr-core --example export_lines
//!
//! For every `fixtures/samples/<id>.png` with a label, each text region is
//! cropped, run through the exact preprocessing the recognizer uses
//! (`crnn::prepare`), and written to `training/data/lines/` with its known
//! text in `training/data/manifest.tsv`. Body rows are classified by
//! pixels (bullet → substat, green → set name), never by OCR. Ends with a
//! character-coverage report against the closed vocabulary.

use image::RgbaImage;
use ocr_core::crnn::prepare;
use ocr_core::layout::{Font, Rect, Region};
use ocr_core::ocr::{crop, has_equipped_strip, luma};
use ocr_core::vocab;
use ocr_core::GENSHIN;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

/// Display names of the sets in the corpus (labels carry GOOD keys).
const SET_DISPLAY: &[(&str, &str)] = &[
    ("EmblemOfSeveredFate", "Emblem of Severed Fate"),
    ("ShimenawasReminiscence", "Shimenawa's Reminiscence"),
    ("ThunderingFury", "Thundering Fury"),
    ("NoblesseOblige", "Noblesse Oblige"),
    ("BloodstainedChivalry", "Bloodstained Chivalry"),
    ("TenacityOfTheMillelith", "Tenacity of the Millelith"),
    ("ViridescentVenerer", "Viridescent Venerer"),
    ("GladiatorsFinale", "Gladiator's Finale"),
    ("MaidenBeloved", "Maiden Beloved"),
    ("Berserker", "Berserker"),
    ("ResolutionOfSojourner", "Resolution of Sojourner"),
    ("DeepwoodMemories", "Deepwood Memories"),
    ("GildedDreams", "Gilded Dreams"),
    ("PaleFlame", "Pale Flame"),
    ("CrimsonWitchOfFlames", "Crimson Witch of Flames"),
    ("WanderersTroupe", "Wanderer's Troupe"),
    ("PrayersForWisdom", "Prayers for Wisdom"),
    ("PrayersForIllumination", "Prayers for Illumination"),
    ("TheExile", "The Exile"),
    ("Instructor", "Instructor"),
    ("OceanHuedClam", "Ocean-Hued Clam"),
    ("HuskOfOpulentDreams", "Husk of Opulent Dreams"),
    ("HeartOfDepth", "Heart of Depth"),
    ("BlizzardStrayer", "Blizzard Strayer"),
    ("ArchaicPetra", "Archaic Petra"),
    ("RetracingBolide", "Retracing Bolide"),
    ("Lavawalker", "Lavawalker"),
    ("Thundersoother", "Thundersoother"),
    ("VermillionHereafter", "Vermillion Hereafter"),
    ("EchoesOfAnOffering", "Echoes of an Offering"),
    ("DesertPavilionChronicle", "Desert Pavilion Chronicle"),
    ("FlowerOfParadiseLost", "Flower of Paradise Lost"),
    ("NymphsDream", "Nymph's Dream"),
    ("VourukashasGlow", "Vourukasha's Glow"),
    ("MarechausseeHunter", "Marechaussee Hunter"),
    ("GoldenTroupe", "Golden Troupe"),
    ("SongOfDaysPast", "Song of Days Past"),
    ("NighttimeWhispersInTheEchoingWoods", "Nighttime Whispers in the Echoing Woods"),
    ("FragmentOfHarmonicWhimsy", "Fragment of Harmonic Whimsy"),
    ("UnfinishedReverie", "Unfinished Reverie"),
    ("ScrollOfTheHeroOfCinderCity", "Scroll of the Hero of Cinder City"),
    ("ObsidianCodex", "Obsidian Codex"),
    ("LongNightsOath", "Long Night's Oath"),
    ("FinaleOfTheDeepGalleries", "Finale of the Deep Galleries"),
    ("SilkenMoonsSerenade", "Silken Moon's Serenade"),
    ("NightOfTheSkysUnveiling", "Night of the Sky's Unveiling"),
    ("Adventurer", "Adventurer"),
    ("LuckyDog", "Lucky Dog"),
    ("TravelingDoctor", "Traveling Doctor"),
    ("TinyMiracle", "Tiny Miracle"),
    ("BraveHeart", "Brave Heart"),
    ("MartialArtist", "Martial Artist"),
    ("DefendersWill", "Defender's Will"),
    ("Gambler", "Gambler"),
    ("Scholar", "Scholar"),
    ("PrayersForDestiny", "Prayers for Destiny"),
    ("PrayersToSpringtime", "Prayers to Springtime"),
];

struct Line {
    id: String,
    region: &'static str,
    font: Font,
    text: String,
    img: image::GrayImage,
}

fn main() {
    let out_dir = Path::new("training/data");
    let lines_dir = out_dir.join("lines");
    std::fs::create_dir_all(&lines_dir).expect("create training/data/lines");
    let labels = std::fs::read_to_string("fixtures/samples/labels.jsonl").expect("labels.jsonl");

    let mut lines: Vec<Line> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for raw in labels.lines().filter(|l| !l.trim().is_empty()) {
        let row: Value = serde_json::from_str(raw).unwrap();
        if row["negative"].as_bool().unwrap_or(false) {
            continue;
        }
        let kind = row["kind"].as_str().unwrap_or("artifact");
        if row["artifact"].is_null() && kind == "artifact" {
            continue;
        }
        let id = row["id"].as_str().unwrap().to_string();
        let panel = image::open(format!("fixtures/samples/{id}.png")).unwrap().to_rgba8();
        let exported = match kind {
            "weapon" => export_weapon_sample(&id, &row, &panel, &mut lines),
            "character" => export_character_sample(&id, &row, &panel, &mut lines),
            _ => export_sample(&id, &row, &panel, &mut lines),
        };
        match exported {
            Ok(()) => {}
            Err(e) => skipped.push(format!("{id}: {e}")),
        }
    }

    let mut manifest = String::new();
    for line in &lines {
        let file = format!("{}-{}.png", line.id, line.region);
        line.img.save(lines_dir.join(&file)).unwrap();
        writeln!(manifest, "lines/{file}\t{:?}\t{}", line.font, line.text).unwrap();
    }
    std::fs::write(out_dir.join("manifest.tsv"), manifest).unwrap();
    println!("wrote {} lines to {}", lines.len(), out_dir.display());
    if !skipped.is_empty() {
        println!("skipped {} samples:", skipped.len());
        for s in &skipped {
            println!("  {s}");
        }
    }
    coverage(&lines);
}

/// Character composites: the header on every tab, plus the tab's own
/// lines rebuilt from the shown strings in the label.
fn export_character_sample(id: &str, row: &Value, panel: &RgbaImage, out: &mut Vec<Line>) -> Result<(), String> {
    let s = &GENSHIN.character;
    let mut push = |region: &'static str, r: Region, text: String| {
        let (img, _) = prepare(r, &crop(panel, r));
        out.push(Line { id: id.to_string(), region, font: r.font, text, img });
    };
    let shown = |k: &str| row[k].as_str().unwrap_or("").trim().to_string();
    match row["tab"].as_str().ok_or("tab missing")? {
        "attributes" => {
            let name = shown("name");
            if name.is_empty() {
                return Err("name (as shown in the column) missing".into());
            }
            push("name", s.name, name);
            push("level", s.level, format!("Level {}", shown("levelShown")));
        }
        "talents" => {
            let talents = row["talentsShown"].as_array().ok_or("talentsShown missing")?;
            // The boxes the reviewer's draft read from (candidates confirmed
            // by the model); older labels fall back to the first candidates.
            let recorded: Vec<Rect> = row["talentBoxes"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|b| {
                            let v: Vec<u32> = b.as_array()?.iter().filter_map(|n| n.as_u64().map(|n| n as u32)).collect();
                            (v.len() == 4).then(|| Rect::new(v[0], v[1], v[2], v[3]))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let nominal = s.talent_boxes(panel);
            for (i, region) in ["talent_auto", "talent_skill", "talent_burst"].into_iter().enumerate() {
                let n = talents.get(i).and_then(Value::as_str).unwrap_or("").trim();
                if n.is_empty() {
                    return Err(format!("talentsShown[{i}] empty"));
                }
                let r = recorded.get(i).copied().map_or(nominal[i], |rect| Region { rect, ..nominal[i] });
                push(region, r, format!("Lv. {n}"));
            }
        }
        _ => {}
    }
    Ok(())
}

/// Weapon labels carry the shown strings (`name`, `baseAtk`, secondary
/// stat) plus the GOOD weapon; the badge and refinement lines are rebuilt
/// from level/ascension/refinement exactly as the game prints them.
fn export_weapon_sample(id: &str, row: &Value, panel: &RgbaImage, out: &mut Vec<Line>) -> Result<(), String> {
    let w = &GENSHIN.weapon_regions;
    let wp = &row["weapon"];
    let mut push = |region: &'static str, r: Region, text: String| {
        let (img, _) = prepare(r, &crop(panel, r));
        out.push(Line { id: id.to_string(), region, font: r.font, text, img });
    };
    let shown = |k: &str| row[k].as_str().unwrap_or("").trim().to_string();
    let key = wp["key"].as_str().ok_or("weapon.key missing")?;
    let kind = vocab::WEAPON_KEYS
        .iter()
        .find(|(_, k)| *k == key)
        .map(|(t, _)| *t)
        .ok_or_else(|| format!("unknown weapon key {key}"))?;
    let kind_display = vocab::WEAPON_TYPES.iter().find(|(_, k)| *k == kind).map(|(d, _)| *d).unwrap();
    push("name", w.name, shown("name"));
    push("kind", w.kind, kind_display.to_string());
    if !shown("secondaryLabel").is_empty() {
        push("secondary_label", w.secondary_label, shown("secondaryLabel"));
        push("secondary_value", w.secondary_value, shown("secondaryValue"));
    }
    push("base_atk_label", w.base_atk_label, "Base ATK".to_string());
    push("base_atk_value", w.base_atk_value, shown("baseAtk"));
    let level = wp["level"].as_u64().ok_or("weapon.level missing")?;
    let ascension = wp["ascension"].as_u64().ok_or("weapon.ascension missing")? as usize;
    let cap = ocr_core::weapon::LEVEL_CAPS.get(ascension).ok_or("bad ascension")?;
    push("level", w.level, format!("Lv. {level}/{cap}"));
    if row["rarity"].as_u64().unwrap_or(0) >= 3 {
        push("refinement", w.refinement, format!("Refinement Rank {}", wp["refinement"]));
    }
    let location = wp["location"].as_str().unwrap_or("");
    // The Traveler's strip shows the player's own name, which we don't know.
    if !location.is_empty() && location != "Traveler" && ocr_core::ocr::has_equipped_strip(&GENSHIN.regions, panel) {
        push("equipped", w.equipped, format!("Equipped: {}", spaced(location)));
    }
    Ok(())
}

fn export_sample(id: &str, row: &Value, panel: &RgbaImage, out: &mut Vec<Line>) -> Result<(), String> {
    let regions = &GENSHIN.regions;
    let a = &row["artifact"];
    let mut push = |region: &'static str, r: Region, text: String| {
        let (img, _) = prepare(r, &crop(panel, r));
        out.push(Line { id: id.to_string(), region, font: r.font, text, img });
    };

    push("name", regions.name, row["name"].as_str().unwrap().to_string());
    push("slot", regions.slot, slot_display(a["slotKey"].as_str().unwrap()));
    push("main_label", regions.main_label, stat_display(a["mainStatKey"].as_str().unwrap()));
    push("main_value", regions.main_value, row["mainValue"].as_str().unwrap().to_string());
    push("level", regions.level, format!("+{}", a["level"]));

    // Body rows, classified by pixels.
    let substats = a["substats"].as_array().unwrap();
    let mut next_sub = 0usize;
    let mut pending_continuation = false;
    let mut set_done = false;
    for i in 0..regions.body_rows {
        if set_done {
            break;
        }
        let region = regions.body_row(i);
        let img = crop(panel, region);
        let kind = classify_row(&img);
        let text = match kind {
            RowKind::Bullet => {
                let s = substats.get(next_sub).ok_or_else(|| format!("row {i}: more bullet rows than labeled substats"))?;
                next_sub += 1;
                let base = format!("• {}+{}", stat_display(s["key"].as_str().unwrap()), value_display(s["key"].as_str().unwrap(), s["value"].as_f64().unwrap()));
                if s["unactivated"].as_bool().unwrap_or(false) {
                    // Wrapped when the next row is plain text (no bullet, not green).
                    let next = regions.body_row(i + 1);
                    if i + 1 < regions.body_rows && classify_row(&crop(panel, next)) == RowKind::Plain {
                        pending_continuation = true;
                        base
                    } else {
                        format!("{base} (unactivated)")
                    }
                } else {
                    base
                }
            }
            RowKind::Green => {
                set_done = true;
                format!("{}:", set_display(a["setKey"].as_str().unwrap()))
            }
            RowKind::Plain if pending_continuation => {
                pending_continuation = false;
                "(unactivated)".to_string()
            }
            RowKind::Plain => return Err(format!("row {i}: unexpected plain text before the set name")),
            RowKind::Empty => return Err(format!("row {i}: empty row before the set name")),
        };
        push(row_name(i), region, text);
    }
    if !set_done {
        return Err("no green set-name row found".into());
    }
    if next_sub != substats.len() {
        return Err(format!("labeled {} substats but found {} bullet rows", substats.len(), next_sub));
    }

    let location = a["location"].as_str().unwrap();
    if has_equipped_strip(regions, panel) && !location.is_empty() {
        push("equipped", regions.equipped, format!("Equipped: {}", spaced(location)));
    }
    Ok(())
}

fn row_name(i: usize) -> &'static str {
    ["row0", "row1", "row2", "row3", "row4", "row5", "row6"][i]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowKind {
    /// Starts with the substat bullet.
    Bullet,
    /// Green ink: the set name.
    Green,
    /// Text without a bullet: a wrapped "(unactivated)" or bonus text.
    Plain,
    Empty,
}

/// Substat rows start with a small bullet at crop x≈9–12 and nothing left
/// of it; the set name and a wrapped "(unactivated)" line are left-aligned
/// at x=0, so ink in the first columns means text, not a bullet.
fn classify_row(img: &RgbaImage) -> RowKind {
    let (mut left, mut bullet, mut green, mut ink) = (0u32, 0u32, 0u32, 0u32);
    for (x, y, p) in img.enumerate_pixels() {
        let [r, g, b, _] = p.0;
        let l = luma(p);
        if l < 190 {
            ink += 1;
            if x < 6 && (8..=26).contains(&y) {
                left += 1;
            }
            // Dark for normal substats, grey for unactivated ones.
            if (8..=20).contains(&x) && (10..=24).contains(&y) {
                bullet += 1;
            }
        }
        if g > 120 && g > r.saturating_add(40) && g > b.saturating_add(40) {
            green += 1;
        }
    }
    if green >= 30 {
        RowKind::Green
    } else if bullet >= 8 && left == 0 {
        RowKind::Bullet
    } else if ink >= 30 {
        RowKind::Plain
    } else {
        RowKind::Empty
    }
}

fn slot_display(key: &str) -> String {
    vocab::SLOTS.iter().find(|(_, k)| *k == key).map(|(d, _)| d.to_string()).unwrap()
}

fn stat_display(key: &str) -> String {
    let base = match key {
        "hp_" => "hp",
        "atk_" => "atk",
        "def_" => "def",
        k => k,
    };
    vocab::STATS.iter().find(|(_, k)| *k == base).map(|(d, _)| d.to_string()).unwrap()
}

fn value_display(key: &str, value: f64) -> String {
    if key.ends_with('_') { format!("{value:.1}%") } else { format!("{}", value.round() as i64) }
}

fn set_display(key: &str) -> String {
    SET_DISPLAY
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, d)| d.to_string())
        .unwrap_or_else(|| spaced(key))
}

/// `"KaedeharaKazuha"` → `"Kaedehara Kazuha"`.
fn spaced(key: &str) -> String {
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        if i > 0 && c.is_ascii_uppercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Which characters each font still lacks, against everything the panel
/// can show, and what would fill the gaps.
fn coverage(lines: &[Line]) {
    let mut have: BTreeMap<Font, BTreeSet<char>> = BTreeMap::new();
    let mut count: BTreeMap<Font, usize> = BTreeMap::new();
    for l in lines {
        have.entry(l.font).or_default().extend(l.text.chars().filter(|c| !c.is_whitespace()));
        *count.entry(l.font).or_default() += 1;
    }
    let chars = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<Vec<_>>();
    let mut need: BTreeMap<Font, BTreeSet<char>> = BTreeMap::new();
    let body = need.entry(Font::Body).or_default();
    for key in vocab::SET_KEYS {
        body.extend(chars(&set_display(key)));
    }
    for (d, _) in vocab::STATS {
        body.extend(chars(d));
    }
    body.extend("•+.%0123456789:(unactivated)'-".chars());
    let equipped = need.entry(Font::Equipped).or_default();
    for key in vocab::CHARACTER_KEYS {
        equipped.extend(chars(&spaced(key)));
    }
    equipped.extend("Equipped:".chars());
    need.entry(Font::MainLabel).or_default().extend(vocab::STATS.iter().flat_map(|(d, _)| chars(d)));
    need.entry(Font::Slot).or_default().extend(vocab::SLOTS.iter().flat_map(|(d, _)| chars(d)));
    need.entry(Font::Big).or_default().extend("0123456789.%,".chars());
    need.entry(Font::Level).or_default().extend("+0123456789".chars());
    need.entry(Font::CharName).or_default().extend(vocab::CHARACTER_KEYS.iter().flat_map(|k| chars(k)));
    need.entry(Font::CharLevel).or_default().extend("Level/0123456789".chars());
    need.entry(Font::Talent).or_default().extend("Lv.0123456789".chars());

    println!("\n== coverage per font (lines, characters seen, missing):");
    for (font, required) in &need {
        let seen = have.get(font).cloned().unwrap_or_default();
        let missing: String = required.iter().filter(|c| !seen.contains(c)).collect();
        println!("  {font:<10?} lines={:<4} seen={:<3} missing({}): {missing}", count.get(font).unwrap_or(&0), seen.len(), missing.chars().count());
        if !missing.is_empty() {
            let suggest: Vec<String> = match font {
                Font::Equipped => vocab::CHARACTER_KEYS
                    .iter()
                    .filter(|k| spaced(k).chars().any(|c| missing.contains(c)))
                    .take(12)
                    .map(|k| spaced(k))
                    .collect(),
                Font::Body => vocab::SET_KEYS
                    .iter()
                    .filter(|k| set_display(k).chars().any(|c| missing.contains(c)))
                    .take(12)
                    .map(|k| set_display(k))
                    .collect(),
                Font::Level => vec!["a piece at +9 or +19".into()],
                _ => vec![],
            };
            if !suggest.is_empty() {
                println!("             covered by: {}", suggest.join(", "));
            }
        }
    }
}
