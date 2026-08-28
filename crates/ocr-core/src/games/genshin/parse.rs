//! [`PanelText`] + panel pixels → GOOD [`Artifact`] for Genshin Impact.
//!
//! Names are snapped to the closed vocab; numbers get the digit fixes OCR
//! needs on the game font; substat values are checked against the roll
//! tables so a misread digit is rejected instead of stored.

use super::vocab;
use crate::model::{Artifact, Substat};
use crate::ocr::PanelText;
use crate::profile::{ParseError, Regions};
use image::RgbaImage;

pub fn parse(regions: &Regions, text: &PanelText, panel: &RgbaImage) -> Result<Artifact, ParseError> {
    let slot_key = vocab::snap_slot(&text.slot).ok_or_else(|| unknown("slot", &text.slot))?;
    let (_, main_percent) = parse_value("main stat value", &text.main_value)?;
    let main_stat_key = stat_key("main stat", &text.main_label, main_percent)?;
    let level = parse_level(&text.level)?;
    let rarity = rarity_from_stars(regions, panel);
    if !(1..=5).contains(&rarity) {
        return Err(ParseError::BadRarity(rarity));
    }
    let lock = is_locked(regions, panel);
    let (substats, set_key) = parse_rows(&text.rows, rarity)?;

    Ok(Artifact {
        set_key: set_key.into(),
        slot_key: slot_key.into(),
        level,
        rarity,
        main_stat_key,
        location: parse_equipped(&text.equipped),
        lock,
        substats,
    })
}

fn unknown(what: &'static str, text: &str) -> ParseError {
    ParseError::UnknownName { what, text: text.to_string() }
}

/// Body rows top to bottom: substats (`• Label+value`, optionally followed
/// by `(unactivated)` on the same or the next row), then the set name, then
/// bonus text that is ignored.
fn parse_rows(rows: &[String], rarity: u8) -> Result<(Vec<Substat>, &'static str), ParseError> {
    let mut substats: Vec<Substat> = Vec::new();
    for row in rows {
        let line = clean_row(row);
        if line.is_empty() {
            continue;
        }
        if line.contains('+') && line.chars().any(|c| c.is_ascii_digit()) {
            substats.push(parse_substat(&line, rarity)?);
        } else if is_unactivated_marker(&line) {
            if let Some(last) = substats.last_mut() {
                last.unactivated = true;
            }
        } else if let Some(set_key) = vocab::snap_set(line.trim_end_matches(':')) {
            return Ok((substats, set_key));
        } else {
            return Err(unknown("body row", row));
        }
    }
    Err(ParseError::NoSetName(rows.to_vec()))
}

/// Strips the leading bullet / unknown-glyph markers and trailing markers
/// and whitespace, keeping a trailing `%` or `)`.
fn clean_row(row: &str) -> String {
    row.trim_start_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '('))
        .trim_end_matches(|c: char| c.is_whitespace() || c == '?' || c == '•')
        .to_string()
}

fn is_unactivated_marker(line: &str) -> bool {
    let n = vocab::normalize(line);
    n == "unactivated" || (n.len() >= 8 && strsim::jaro_winkler(&n, "unactivated") >= 0.85)
}

/// Fix the digit misreads OCR makes on the game font, then keep only what a
/// number needs: `"14.O%"` → `"14.0%"`, `"+2O"` → `"20"`, `"4,780"` → `"4780"`.
pub fn normalize_number(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'O' | 'o' => '0',
            'l' | 'I' | '|' => '1',
            c => c,
        })
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | '%'))
        .collect()
}

/// `(value, had_percent_sign)`
fn parse_value(what: &'static str, s: &str) -> Result<(f64, bool), ParseError> {
    let n = normalize_number(s);
    let percent = n.ends_with('%');
    n.trim_end_matches('%')
        .parse::<f64>()
        .map(|v| (v, percent))
        .map_err(|_| ParseError::BadNumber { what, text: s.to_string() })
}

/// HP/ATK/DEF come in flat and percent flavours; the label is the same, the
/// `%` on the value tells them apart.
fn stat_key(what: &'static str, label: &str, percent: bool) -> Result<String, ParseError> {
    let key = vocab::snap_stat(label).ok_or_else(|| unknown(what, label))?;
    Ok(if percent && matches!(key, "hp" | "atk" | "def") {
        format!("{key}_")
    } else {
        key.to_string()
    })
}

fn parse_level(s: &str) -> Result<u8, ParseError> {
    let n = normalize_number(s);
    match n.parse::<u8>() {
        Ok(level) if level <= 20 => Ok(level),
        _ => Err(ParseError::BadLevel(s.to_string())),
    }
}

fn parse_substat(line: &str, rarity: u8) -> Result<Substat, ParseError> {
    // "DEF+7.3% (unactivated)" → flag, then parse "DEF+7.3%".
    let (line, unactivated) = match line.find('(') {
        Some(i) if is_unactivated_marker(&line[i..]) => (line[..i].trim_end(), true),
        _ => (line, false),
    };
    let (label, value) = line
        .rsplit_once('+')
        .ok_or_else(|| ParseError::BadNumber { what: "substat", text: line.to_string() })?;
    let (value, percent) = parse_value("substat value", value)?;
    let key = stat_key("substat", label, percent)?;
    if !plausible_substat(&key, value, rarity) {
        return Err(ParseError::ImplausibleValue { key, value, rarity });
    }
    Ok(Substat { key, value, unactivated })
}

/// `"Equipped: Xiangling"` → `"Xiangling"`. Unknown names (the Traveler's
/// player-chosen name, or a misread) become `""` with a warning rather than
/// blocking the artifact.
fn parse_equipped(s: &str) -> String {
    let s = s.trim();
    let rest = match s.to_ascii_lowercase().find("equipped") {
        Some(i) => &s[i + "equipped".len()..],
        None => s,
    };
    let name = rest.trim_start_matches(|c: char| c == ':' || c == '?' || c.is_whitespace()).trim();
    if name.is_empty() {
        return String::new();
    }
    match vocab::snap_character(name) {
        Some(key) => key.to_string(),
        None => {
            log::warn!("unknown equipped character {name:?}; leaving location empty");
            String::new()
        }
    }
}

/// Number of yellow star blobs along the star row.
pub fn rarity_from_stars(regions: &Regions, panel: &RgbaImage) -> u8 {
    let y = regions.star_row_y;
    let (x0, x1) = regions.star_x_range;
    if y >= panel.height() {
        return 0;
    }
    let mut stars = 0u8;
    let mut run = 0u32;
    for x in x0..x1.min(panel.width()) {
        let [r, g, b, _] = panel.get_pixel(x, y).0;
        let yellow = r >= 200 && g >= 150 && b <= 120;
        if yellow {
            run += 1;
        } else {
            if run >= 6 {
                stars += 1;
            }
            run = 0;
        }
    }
    if run >= 6 {
        stars += 1;
    }
    stars
}

/// The padlock glyph is coral (`~(254,138,117)`) when locked and grey when
/// not. On the fixture the glyph covers ~23% of the box; grey scores 0.
pub fn is_locked(regions: &Regions, panel: &RgbaImage) -> bool {
    let r = regions.lock;
    let (mut coral, mut total) = (0u32, 0u32);
    for y in r.y..(r.y + r.h).min(panel.height()) {
        for x in r.x..(r.x + r.w).min(panel.width()) {
            let [rr, g, b, _] = panel.get_pixel(x, y).0;
            total += 1;
            if rr >= 200 && g <= 170 && b <= 150 && rr > g.saturating_add(60) {
                coral += 1;
            }
        }
    }
    total > 0 && coral as f32 / total as f32 >= 0.08
}

/// Per-roll values, lowest to highest. 4★ rolls are 0.8× the 5★ ones.
fn roll_values(key: &str, rarity: u8) -> Option<[f64; 4]> {
    let five: [f64; 4] = match key {
        "hp" => [209.13, 239.00, 268.88, 298.75],
        "atk" => [13.62, 15.56, 17.51, 19.45],
        "def" => [16.20, 18.52, 20.83, 23.15],
        "hp_" | "atk_" => [4.08, 4.66, 5.25, 5.83],
        "def_" => [5.10, 5.83, 6.56, 7.29],
        "eleMas" => [16.32, 18.65, 20.98, 23.31],
        "enerRech_" => [4.53, 5.18, 5.83, 6.48],
        "critRate_" => [2.72, 3.11, 3.50, 3.89],
        "critDMG_" => [5.44, 6.22, 6.99, 7.77],
        _ => return None,
    };
    match rarity {
        5 => Some(five),
        4 => Some(five.map(|v| v * 0.8)),
        _ => None,
    }
}

/// Can `value` be the displayed sum of 1–6 rolls of this substat at this
/// rarity? Percent stats display one decimal, flat stats an integer, so the
/// tolerance is half a display unit. Rarities without a table are accepted.
pub fn plausible_substat(key: &str, value: f64, rarity: u8) -> bool {
    let Some(rolls) = roll_values(key, rarity) else {
        return true;
    };
    if value <= 0.0 {
        return false;
    }
    let tolerance = if key.ends_with('_') { 0.051 } else { 0.51 };
    fn search(rolls: &[f64; 4], start: usize, left: u8, sum: f64, value: f64, tol: f64) -> bool {
        if (sum - value).abs() <= tol && left < MAX_ROLLS {
            return true;
        }
        if left == 0 || sum > value + tol {
            return false;
        }
        (start..4).any(|i| search(rolls, i, left - 1, sum + rolls[i], value, tol))
    }
    const MAX_ROLLS: u8 = 6;
    search(&rolls, 0, MAX_ROLLS, 0.0, value, tolerance)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::GENSHIN;

    fn fixture() -> RgbaImage {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
        image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
    }

    fn regions() -> &'static Regions {
        &GENSHIN.regions
    }

    fn rows(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|s| s.to_string()).collect()
    }

    /// Raw strings OCR produced for the fixture in the spike, warts included.
    fn storm_cage_text() -> PanelText {
        PanelText {
            name: "Storm Cage".into(),
            slot: "Sands of Eon".into(),
            main_label: "Energy Recharge".into(),
            main_value: "51.8%".into(),
            level: "+20".into(),
            rows: rows(&[
                "• CRIT Rate+6.6%",
                "• Hp+4.l%",
                "• ATK+49",
                "• CRIT DMG+14.O%",
                "Emblem of Severed Fate:",
                "?2-Piece Set: Energy Recharge",
                "+20%",
            ]),
            equipped: "Equipped: Xiangling".into(),
        }
    }

    fn sub(key: &str, value: f64) -> Substat {
        Substat { key: key.into(), value, unactivated: false }
    }

    #[test]
    fn storm_cage_fixture_text_parses() {
        let artifact = parse(regions(), &storm_cage_text(), &fixture()).unwrap();
        assert_eq!(
            artifact,
            Artifact {
                set_key: "EmblemOfSeveredFate".into(),
                slot_key: "sands".into(),
                level: 20,
                rarity: 5,
                main_stat_key: "enerRech_".into(),
                location: "Xiangling".into(),
                lock: true,
                substats: vec![
                    sub("critRate_", 6.6),
                    sub("hp_", 4.1),
                    sub("atk", 49.0),
                    sub("critDMG_", 14.0),
                ],
            }
        );
    }

    #[test]
    fn normalizes_ocr_digits() {
        assert_eq!(normalize_number("14.O%"), "14.0%");
        assert_eq!(normalize_number("+2O"), "20");
        assert_eq!(normalize_number("4.l%"), "4.1%");
        assert_eq!(normalize_number("4,780"), "4780");
        assert_eq!(parse_substat("Hp+4.l%", 5), Ok(sub("hp_", 4.1)));
    }

    #[test]
    fn level_parses_plus_prefix() {
        assert_eq!(parse_level("+20"), Ok(20));
        assert_eq!(parse_level("+0"), Ok(0));
        assert_eq!(parse_level("+21"), Err(ParseError::BadLevel("+21".into())));
        assert_eq!(parse_level("x"), Err(ParseError::BadLevel("x".into())));
    }

    #[test]
    fn three_and_two_substats_end_at_the_set_name() {
        let three = rows(&["• CRIT Rate+6.6%", "• Hp+4.1%", "• ATK+49", "Emblem of Severed Fate:", "?2-Piece Set: Energy Recharge"]);
        let (subs, set) = parse_rows(&three, 5).unwrap();
        assert_eq!((subs.len(), set), (3, "EmblemOfSeveredFate"));

        let two = rows(&["• HP+4.7%", "• DEF+4.1%", "Emblem of Severed Fate:", "?2-Piece Set: Energy Recharge", "+20%", "", ""]);
        let (subs, set) = parse_rows(&two, 4).unwrap();
        assert_eq!(subs, vec![sub("hp_", 4.7), sub("def_", 4.1)]);
        assert_eq!(set, "EmblemOfSeveredFate");
    }

    #[test]
    fn unactivated_inline_and_wrapped() {
        let inline = rows(&["• DEF+23", "• DEF+7.3% (unactivated)", "Deepwood Memories:"]);
        let (subs, _) = parse_rows(&inline, 5).unwrap();
        assert_eq!(subs[1], Substat { key: "def_".into(), value: 7.3, unactivated: true });
        assert!(!subs[0].unactivated);

        let wrapped = rows(&["• HP+5.3%", "• Energy Recharge+4.5%", "(unactivated)", "Emblem of Severed Fate:", "?2-Piece"]);
        let (subs, set) = parse_rows(&wrapped, 5).unwrap();
        assert_eq!(subs.len(), 2);
        assert!(subs[1].unactivated && !subs[0].unactivated);
        assert_eq!(set, "EmblemOfSeveredFate");
    }

    #[test]
    fn missing_set_name_is_an_error() {
        let bad = rows(&["• DEF+23", "• ATK+14", "", "", "", "", ""]);
        assert!(matches!(parse_rows(&bad, 5), Err(ParseError::NoSetName(_))));
    }

    #[test]
    fn unequipped_is_empty_location() {
        let mut text = storm_cage_text();
        text.equipped = String::new();
        assert_eq!(parse(regions(), &text, &fixture()).unwrap().location, "");
    }

    #[test]
    fn unknown_character_is_empty_location() {
        assert_eq!(parse_equipped("Equipped: Aether"), "");
        assert_eq!(parse_equipped("Equipped Xiangting"), "Xiangling");
        assert_eq!(parse_equipped("Equipped? Kaedehara Kazuha"), "KaedeharaKazuha");
    }

    #[test]
    fn implausible_substat_rejected() {
        let mut text = storm_cage_text();
        text.rows[0] = "• CRIT Rate+6.5%".into();
        assert_eq!(
            parse(regions(), &text, &fixture()),
            Err(ParseError::ImplausibleValue { key: "critRate_".into(), value: 6.5, rarity: 5 })
        );
    }

    #[test]
    fn plausibility_follows_roll_tables() {
        assert!(plausible_substat("critRate_", 3.9, 5)); // one high roll
        assert!(plausible_substat("critRate_", 23.3, 5)); // six high rolls
        assert!(!plausible_substat("critRate_", 27.2, 5)); // seven rolls
        assert!(plausible_substat("atk", 49.0, 5)); // 13.62+15.56+19.45
        assert!(plausible_substat("critRate_", 2.2, 4)); // 4★ single low roll
        assert!(!plausible_substat("critRate_", 2.7, 4)); // between 4★ values
        assert!(plausible_substat("anemo_dmg_", 99.0, 5)); // no table → accepted
        assert!(plausible_substat("critRate_", 99.0, 3)); // no 3★ table → accepted
    }

    #[test]
    fn flat_main_stat_has_no_underscore() {
        assert_eq!(stat_key("main stat", "ATK", false), Ok("atk".into()));
        assert_eq!(stat_key("main stat", "HP", true), Ok("hp_".into()));
        assert_eq!(stat_key("main stat", "Energy Recharge", true), Ok("enerRech_".into()));
        assert_eq!(stat_key("main stat", "Elemental Mastery", false), Ok("eleMas".into()));
    }

    #[test]
    fn rarity_from_fixture_is_5() {
        assert_eq!(rarity_from_stars(regions(), &fixture()), 5);
    }

    #[test]
    fn lock_from_fixture_is_true() {
        assert!(is_locked(regions(), &fixture()));
    }
}
