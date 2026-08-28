//! [`PanelText`] + panel pixels → GOOD [`Artifact`].
//!
//! Names are snapped to the closed vocab; numbers get the two digit fixes
//! Windows OCR needs on the game font; substat values are checked against the
//! roll tables so a misread digit is rejected instead of stored.

use crate::layout;
use crate::model::{Artifact, Substat};
use crate::ocr::PanelText;
use crate::vocab;
use image::RgbaImage;
use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum ParseError {
    #[error("unknown {what}: {text:?}")]
    UnknownName { what: &'static str, text: String },
    #[error("bad number in {what}: {text:?}")]
    BadNumber { what: &'static str, text: String },
    #[error("bad level: {0:?}")]
    BadLevel(String),
    #[error("bad rarity: counted {0} stars")]
    BadRarity(u8),
    #[error("implausible {key} = {value} for a {rarity}-star piece")]
    ImplausibleValue { key: String, value: f64, rarity: u8 },
}

pub fn parse(text: &PanelText, panel: &RgbaImage) -> Result<Artifact, ParseError> {
    let slot_key = vocab::snap_slot(&text.slot).ok_or_else(|| unknown("slot", &text.slot))?;
    let (_, main_percent) = parse_value("main stat value", &text.main_value)?;
    let main_stat_key = stat_key("main stat", &text.main_label, main_percent)?;
    let level = parse_level(&text.level)?;
    let rarity = rarity_from_stars(panel);
    if !(1..=5).contains(&rarity) {
        return Err(ParseError::BadRarity(rarity));
    }
    let lock = is_locked(panel);

    // A piece with three substats shows the set name where the fourth
    // substat would be, and the 2-piece bonus where the set name would be.
    let mut subs: Vec<&str> = text.subs.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let mut set_text = text.set.as_str();
    if let Some(last) = subs.last()
        && !last.contains('+')
        && vocab::snap_set(last.trim_end_matches(':')).is_some()
    {
        set_text = last;
        subs.pop();
    }
    let set_key = vocab::snap_set(set_text.trim_end_matches(':'))
        .ok_or_else(|| unknown("set", set_text))?;

    let substats = subs
        .into_iter()
        .map(|line| parse_substat(line, rarity))
        .collect::<Result<Vec<_>, _>>()?;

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

/// Fix the digit misreads Windows OCR makes on the game font, then keep only
/// what a number needs: `"14.O%"` → `"14.0%"`, `"+2O"` → `"20"`.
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
    let cleaned = line.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let (label, value) = cleaned
        .rsplit_once('+')
        .ok_or_else(|| ParseError::BadNumber { what: "substat", text: line.to_string() })?;
    let (value, percent) = parse_value("substat value", value)?;
    let key = stat_key("substat", label, percent)?;
    if !plausible_substat(&key, value, rarity) {
        return Err(ParseError::ImplausibleValue { key, value, rarity });
    }
    Ok(Substat { key, value })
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
    let name = rest.trim_start_matches(|c: char| c == ':' || c.is_whitespace()).trim();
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
pub fn rarity_from_stars(panel: &RgbaImage) -> u8 {
    let y = layout::STAR_ROW_Y;
    let (x0, x1) = layout::STAR_X_RANGE;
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
pub fn is_locked(panel: &RgbaImage) -> bool {
    let r = layout::LOCK;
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

    fn fixture() -> RgbaImage {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
        image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
    }

    /// Raw strings Windows OCR produced for the fixture in the spike, warts included.
    fn storm_cage_text() -> PanelText {
        PanelText {
            name: "Storm Cage".into(),
            slot: "Sands of Eon".into(),
            main_label: "Energy Recharge".into(),
            main_value: "51.8%".into(),
            level: "+20".into(),
            subs: [
                "CRIT Rate+6.6%".into(),
                "Hp+4.l%".into(),
                "ATK+49".into(),
                "CRIT DMG+14.O%".into(),
            ],
            set: "Emblem of Severed Fate:".into(),
            equipped: "Equipped: Xiangling".into(),
        }
    }

    fn sub(key: &str, value: f64) -> Substat {
        Substat { key: key.into(), value }
    }

    #[test]
    fn storm_cage_fixture_text_parses() {
        let artifact = parse(&storm_cage_text(), &fixture()).unwrap();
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
        assert_eq!(parse_substat("• Hp+4.l%", 5), Ok(sub("hp_", 4.1)));
    }

    #[test]
    fn level_parses_plus_prefix() {
        assert_eq!(parse_level("+20"), Ok(20));
        assert_eq!(parse_level("+0"), Ok(0));
        assert_eq!(parse_level("+21"), Err(ParseError::BadLevel("+21".into())));
        assert_eq!(parse_level("x"), Err(ParseError::BadLevel("x".into())));
    }

    #[test]
    fn three_substats_shift_the_set_name_up() {
        let mut text = storm_cage_text();
        text.subs[3] = "Emblem of Severed Fate:".into();
        text.set = "2-Piece Set: Energy Recharge".into();
        let artifact = parse(&text, &fixture()).unwrap();
        assert_eq!(artifact.substats.len(), 3);
        assert_eq!(artifact.set_key, "EmblemOfSeveredFate");
    }

    #[test]
    fn unequipped_is_empty_location() {
        let mut text = storm_cage_text();
        text.equipped = String::new();
        assert_eq!(parse(&text, &fixture()).unwrap().location, "");
    }

    #[test]
    fn unknown_character_is_empty_location() {
        assert_eq!(parse_equipped("Equipped: Aether"), "");
        assert_eq!(parse_equipped("Equipped Xiangting"), "Xiangling");
    }

    #[test]
    fn implausible_substat_rejected() {
        let mut text = storm_cage_text();
        text.subs[0] = "CRIT Rate+6.5%".into();
        assert_eq!(
            parse(&text, &fixture()),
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
        assert_eq!(rarity_from_stars(&fixture()), 5);
    }

    #[test]
    fn lock_from_fixture_is_true() {
        assert!(is_locked(&fixture()));
    }
}
