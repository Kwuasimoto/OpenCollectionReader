//! Weapon detail panel → GOOD weapon. Weapons share the Bag panel with
//! artifacts; the second header line (`Sword`, `Bow`, …) tells them apart.

use crate::detect::count_stars;
use crate::model::Weapon;
use crate::ocr::{MIN_CONFIDENCE, WeaponText};
use crate::profile::{ParseError, Regions, WeaponRegions};
use image::RgbaImage;

use super::parse::{lock_is_coral, normalize_number, parse_equipped};
use super::vocab;

/// Level cap of each ascension phase; the badge shows `Lv. <level>/<cap>`.
pub const LEVEL_CAPS: [u8; 7] = [20, 40, 50, 60, 70, 80, 90];

pub fn ascension_for_cap(cap: u8) -> Option<u8> {
    LEVEL_CAPS.iter().position(|&c| c == cap).map(|i| i as u8)
}

pub fn parse(regions: &Regions, w: &WeaponRegions, text: &WeaponText, panel: &RgbaImage) -> Result<Weapon, ParseError> {
    let kind = vocab::snap_weapon_type(&text.kind).ok_or_else(|| ParseError::NotAWeapon(text.kind.clone()))?;
    let c = &text.confidence;
    gate("kind", c.kind)?;
    gate("level", c.level)?;
    gate("base ATK", c.base_atk)?;
    // A strip that snaps to nobody is the Traveler by rule; only an
    // attribution to a real character needs to be confident.
    if vocab::snap_character(&parse_equipped_name(&text.equipped)).is_some() {
        gate("equipped", c.equipped)?;
    }

    let stars = count_stars(regions, panel);
    if !(1..=5).contains(&stars) {
        return Err(ParseError::BadRarity(stars));
    }
    let (key, weapon_type) =
        vocab::snap_weapon(&text.name).ok_or_else(|| ParseError::UnknownName { what: "weapon", text: text.name.clone() })?;
    // Letters are snapped to a closed list: a name that matches an entry
    // exactly cannot be wrong, however unsure the model was of one glyph.
    if vocab::normalize(&text.name) != vocab::normalize(key) {
        gate("name", c.name)?;
    }
    if weapon_type != kind {
        return Err(ParseError::UnknownName { what: "weapon", text: format!("{} (panel says {})", text.name, text.kind) });
    }
    // Not exported, but a panel whose Base ATK is not a number was misread.
    normalize_number(&text.base_atk)
        .parse::<f64>()
        .map_err(|_| ParseError::BadNumber { what: "base ATK", text: text.base_atk.clone() })?;
    let (level, ascension) = parse_level(&text.level)?;
    // 1★ and 2★ weapons cannot be refined and show no refinement line.
    let refinement = if stars >= 3 {
        gate("refinement", c.refinement)?;
        parse_refinement(&text.refinement)?
    } else {
        1
    };
    Ok(Weapon {
        key: key.to_string(),
        level,
        ascension,
        refinement,
        location: parse_equipped(&text.equipped),
        lock: lock_is_coral(w.lock, panel),
    })
}

/// The name part of an `Equipped: <name>` strip, empty when absent.
fn parse_equipped_name(s: &str) -> String {
    let rest = match s.to_ascii_lowercase().find("equipped") {
        Some(i) => &s[i + "equipped".len()..],
        None => s,
    };
    rest.trim_start_matches(|c: char| c == ':' || c == '?' || c.is_whitespace()).trim().to_string()
}

pub(crate) fn gate(region: &str, confidence: f32) -> Result<(), ParseError> {
    if confidence < MIN_CONFIDENCE {
        return Err(ParseError::LowConfidence { region: region.to_string(), confidence });
    }
    Ok(())
}

fn digit_like(c: char) -> Option<char> {
    match c {
        '0'..='9' => Some(c),
        'O' | 'o' => Some('0'),
        'l' | 'I' | '|' => Some('1'),
        _ => None,
    }
}

/// `Lv. 60/60` → (level, ascension). Digits are taken from the end of the
/// left part and the start of the right part, so a misread `Lv` prefix
/// cannot leak into the number.
pub fn parse_level(s: &str) -> Result<(u8, u8), ParseError> {
    let bad = || ParseError::BadLevel(s.to_string());
    let (left, right) = s.split_once('/').ok_or_else(bad)?;
    let level: String = left.trim_end().chars().rev().map_while(digit_like).collect::<Vec<_>>().into_iter().rev().collect();
    let cap: String = right.trim().chars().map_while(digit_like).collect();
    let level: u8 = level.parse().map_err(|_| bad())?;
    let cap: u8 = cap.parse().map_err(|_| bad())?;
    let ascension = ascension_for_cap(cap).ok_or_else(bad)?;
    if level == 0 || level > cap {
        return Err(bad());
    }
    Ok((level, ascension))
}

/// `Refinement Rank 5` → 5.
pub fn parse_refinement(s: &str) -> Result<u8, ParseError> {
    let bad = || ParseError::BadRefinement(s.to_string());
    let digits: String = s.trim_end().chars().rev().map_while(digit_like).collect::<Vec<_>>().into_iter().rev().collect();
    let rank: u8 = digits.parse().map_err(|_| bad())?;
    if !(1..=5).contains(&rank) || !s.to_ascii_lowercase().contains("refine") {
        return Err(bad());
    }
    Ok(rank)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::GENSHIN;
    use crate::ocr::WeaponConfidence;

    fn text(fields: [&str; 8]) -> WeaponText {
        let [name, kind, secondary_label, secondary_value, base_atk, level, refinement, equipped] = fields.map(str::to_string);
        WeaponText {
            name,
            kind,
            secondary_label,
            secondary_value,
            base_atk,
            level,
            refinement,
            equipped,
            confidence: WeaponConfidence::uniform(1.0),
        }
    }

    fn panel(file: &str) -> RgbaImage {
        image::open(format!("{}/../../fixtures/{file}", env!("CARGO_MANIFEST_DIR"))).expect("fixture").to_rgba8()
    }

    fn parse_fixture(file: &str, t: &WeaponText) -> Result<Weapon, ParseError> {
        parse(&GENSHIN.regions, &GENSHIN.weapon_regions, t, &panel(file))
    }

    #[test]
    fn five_star_locked_bow() {
        let t = text(["Skyward Harp", "Bow", "CRIT Rate", "22.1%", "674", "Lv. 90/90", "Refinement Rank 1", "Equipped: Ganyu"]);
        assert_eq!(
            parse_fixture("weapon-skyward-harp.png", &t).unwrap(),
            Weapon { key: "SkywardHarp".into(), level: 90, ascension: 6, refinement: 1, location: "Ganyu".into(), lock: true }
        );
    }

    #[test]
    fn three_star_unlocked_sword_at_r5() {
        let t = text(["Skyrider Sword", "Sword", "Energy Recharge", "38.3%", "234", "Lv. 60/60", "Refinement Rank 5", "Equipped: Xingqiu"]);
        assert_eq!(
            parse_fixture("weapon-skyrider-sword.png", &t).unwrap(),
            Weapon { key: "SkyriderSword".into(), level: 60, ascension: 3, refinement: 5, location: "Xingqiu".into(), lock: false }
        );
    }

    #[test]
    fn artifact_panel_is_not_a_weapon() {
        let t = text(["Storm Cage", "Sands of Eon", "", "", "", "", "", ""]);
        assert!(matches!(parse_fixture("weapon-skyward-harp.png", &t), Err(ParseError::NotAWeapon(_))));
    }

    #[test]
    fn name_must_match_the_type_line() {
        let t = text(["Skyward Harp", "Sword", "CRIT Rate", "22.1%", "674", "Lv. 90/90", "Refinement Rank 1", ""]);
        assert!(matches!(parse_fixture("weapon-skyward-harp.png", &t), Err(ParseError::UnknownName { .. })));
    }

    #[test]
    fn low_confidence_is_gated() {
        let mut t = text(["Skyward Harp", "Bow", "CRIT Rate", "22.1%", "674", "Lv. 90/90", "Refinement Rank 1", ""]);
        t.confidence.level = 0.2;
        assert!(matches!(parse_fixture("weapon-skyward-harp.png", &t), Err(ParseError::LowConfidence { ref region, .. }) if region == "level"));
    }

    #[test]
    fn levels_and_caps() {
        assert_eq!(parse_level("Lv. 20/40").unwrap(), (20, 1));
        assert_eq!(parse_level("Lv. 1/20").unwrap(), (1, 0));
        assert_eq!(parse_level("lv. 70/70").unwrap(), (70, 4));
        assert_eq!(parse_level("Lv. 9O/9O").unwrap(), (90, 6));
        assert!(parse_level("Lv. 90/80").is_err());
        assert!(parse_level("Lv. 45/45").is_err());
        assert!(parse_level("+20").is_err());
    }

    #[test]
    fn refinement_ranks() {
        assert_eq!(parse_refinement("Refinement Rank 5").unwrap(), 5);
        assert_eq!(parse_refinement("Refinement Rank l").unwrap(), 1);
        assert!(parse_refinement("Refinement Rank 6").is_err());
        assert!(parse_refinement("Determination").is_err());
    }
}
