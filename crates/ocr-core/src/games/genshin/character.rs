//! Character screen → GOOD character, one tab at a time. The composite
//! sample (left strip over the right column, see [`CharacterScreen`]) is
//! read for its header on every tab, plus what the open tab shows:
//! Attributes → level and ascension; Constellation → lit nodes; Talents →
//! three levels, minus the C3/C5 boost the game paints in cyan.

use crate::layout::Rect;
use crate::ocr::CharacterText;
use crate::profile::{CharacterScreen, Identity, ParseError, Reading, Tab, TabData};
use image::RgbaImage;

use super::vocab;
use super::weapon::{gate, parse_level};

pub const ELEMENTS: &[&str] = &["Anemo", "Geo", "Electro", "Dendro", "Hydro", "Pyro", "Cryo"];

/// `Pyro / Bennett` → identity.
pub fn parse_header(header: &str) -> Result<Identity, ParseError> {
    let not_a_character = || ParseError::NotACharacter(header.to_string());
    let (element, name) = header.split_once('/').ok_or_else(not_a_character)?;
    let element = vocab::snap_element(element).ok_or_else(not_a_character)?;
    let name = name.trim();
    if name.is_empty() {
        return Err(not_a_character());
    }
    let key = vocab::snap_character(name).map(str::to_string).unwrap_or_else(|| format!("Traveler{element}"));
    Ok(Identity { key, display: name.to_string(), element: element.to_string() })
}

/// `Lv. 6` → 6 (the number as displayed, boost included).
pub fn parse_talent(s: &str) -> Result<u8, ParseError> {
    let bad = || ParseError::BadNumber { what: "talent level", text: s.to_string() };
    let digits: String = s
        .trim_end()
        .chars()
        .rev()
        .map_while(|c| match c {
            '0'..='9' => Some(c),
            'O' | 'o' => Some('0'),
            'l' | 'I' | '|' => Some('1'),
            _ => None,
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let level: u8 = digits.parse().map_err(|_| bad())?;
    if !(1..=15).contains(&level) {
        return Err(bad());
    }
    Ok(level)
}

pub fn read(screen: &CharacterScreen, tab: Tab, text: &CharacterText, composite: &RgbaImage) -> Result<Reading, ParseError> {
    let c = &text.confidence;
    gate("header", c.header)?;
    let mut who = parse_header(&text.header)?;
    // The Attributes column repeats the name in a larger face; when it
    // snaps to a known character it outranks the header's reading. The
    // Traveler's column shows the player's name, which snaps to nothing,
    // so the header's elemental key stands.
    if tab == Tab::Attributes && c.name >= crate::ocr::MIN_CONFIDENCE {
        if let Some(key) = vocab::snap_character(&text.name) {
            who.key = key.to_string();
            who.display = text.name.trim().to_string();
        }
    }
    let data = match tab {
        Tab::Attributes => {
            gate("level", c.level)?;
            let (level, ascension) = parse_level(&text.level)?;
            TabData::Attributes { level, ascension }
        }
        Tab::Constellation => TabData::Constellation { count: count_constellations(screen, composite) },
        Tab::Talents => {
            let boxes = screen.talent_boxes(composite);
            let mut shown = [0u8; 3];
            let mut boosted = [false; 3];
            for i in 0..3 {
                gate(["auto", "skill", "burst"][i], c.talents[i])?;
                shown[i] = parse_talent(&text.talents[i])?;
                boosted[i] = is_boosted(boxes[i].rect, composite);
            }
            let base = |i: usize| -> Result<u8, ParseError> {
                let v = if boosted[i] { shown[i].saturating_sub(3) } else { shown[i] };
                if !(1..=10).contains(&v) {
                    return Err(ParseError::BadNumber { what: "talent level", text: text.talents[i].clone() });
                }
                Ok(v)
            };
            TabData::Talents { auto: base(0)?, skill: base(1)?, burst: base(2)?, boosted }
        }
    };
    Ok(Reading { who, data })
}

/// Lit nodes have a bright ring around them; locked ones a dark one. Mean
/// brightness of the annulus r=30..40 was 0.72–0.75 vs 0.21–0.30 on the
/// fixture, for every element (brightness, not hue).
pub fn count_constellations(screen: &CharacterScreen, composite: &RgbaImage) -> u8 {
    screen.nodes.iter().filter(|&&(cx, cy)| ring_brightness(composite, cx, cy) > 0.5).count() as u8
}

fn ring_brightness(img: &RgbaImage, cx: u32, cy: u32) -> f32 {
    let (mut sum, mut n) = (0f32, 0u32);
    for y in cy.saturating_sub(40)..=(cy + 40).min(img.height().saturating_sub(1)) {
        for x in cx.saturating_sub(40)..=(cx + 40).min(img.width().saturating_sub(1)) {
            let d = ((x as f32 - cx as f32).powi(2) + (y as f32 - cy as f32).powi(2)).sqrt();
            if (30.0..=40.0).contains(&d) {
                let [r, g, b, _] = img.get_pixel(x, y).0;
                sum += f32::from(r.max(g).max(b)) / 255.0;
                n += 1;
            }
        }
    }
    if n == 0 { 0.0 } else { sum / n as f32 }
}

/// A talent level raised by a constellation is drawn cyan (63,227,227)
/// instead of white; ≥30 cyan pixels in the level box means boosted.
pub fn is_boosted(r: Rect, img: &RgbaImage) -> bool {
    let mut cyan = 0u32;
    for y in r.y..(r.y + r.h).min(img.height()) {
        for x in r.x..(r.x + r.w).min(img.width()) {
            let [rr, g, b, _] = img.get_pixel(x, y).0;
            if rr < 120 && g > 150 && b > 150 {
                cyan += 1;
            }
        }
    }
    cyan >= 30
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::GENSHIN;
    use crate::ocr::CharacterConfidence;

    fn composite(file: &str) -> RgbaImage {
        let img = image::open(format!("{}/../../fixtures/screens/{file}", env!("CARGO_MANIFEST_DIR"))).expect("fixture").to_rgba8();
        if GENSHIN.character.is_composite(&img) { img } else { GENSHIN.character.composite(&img) }
    }

    #[test]
    fn transitional_screens_are_not_settled() {
        let s = &GENSHIN.character;
        assert!(s.settled(Tab::Attributes, &composite("character-attributes.png")));
        assert!(s.settled(Tab::Talents, &composite("composite-talents-mona.png")));
        let blank = RgbaImage::from_pixel(520, 1340, image::Rgba([20, 20, 20, 255]));
        assert!(!s.settled(Tab::Attributes, &blank));
        assert!(!s.settled(Tab::Talents, &blank));
        assert!(s.settled(Tab::Constellation, &composite("character-constellation.png")));
        assert!(!s.settled(Tab::Constellation, &composite("composite-constellation-fading.png")), "a fading panel is not settled");
        assert!(!s.settled(Tab::Constellation, &composite("composite-constellation-animating.png")), "nodes still animating in");
    }

    #[test]
    fn talent_levels_are_located_per_screen() {
        let s = &GENSHIN.character;
        // Bennett: no alternate sprint, short names — the nominal rows.
        let b = s.talent_boxes(&composite("character-talents.png"));
        assert!(b.iter().zip(&s.talents).all(|(got, nominal)| got.rect.y.abs_diff(nominal.rect.y) <= 8), "{b:?}");
        // Mona: "Illusory Torrent" (no level) sits third, pushing the burst
        // level to the fourth row.
        let m = s.talent_boxes(&composite("composite-talents-mona.png"));
        assert!(m[0].rect.y.abs_diff(612) <= 8 && m[1].rect.y.abs_diff(704) <= 8 && m[2].rect.y.abs_diff(887) <= 8, "{m:?}");
        assert_eq!([0, 1, 2].map(|i| is_boosted(m[i].rect, &composite("composite-talents-mona.png"))), [false, false, false]);
    }

    #[test]
    fn header_identifies_characters_and_the_traveler() {
        let b = parse_header("Pyro / Bennett").unwrap();
        assert_eq!((b.key.as_str(), b.element.as_str(), b.display.as_str()), ("Bennett", "Pyro", "Bennett"));
        assert_eq!(parse_header("Anemo / Eros").unwrap().key, "TravelerAnemo");
        assert_eq!(parse_header("Electro/ Kujou Sara").unwrap().key, "KujouSara");
        assert!(matches!(parse_header("Bennett"), Err(ParseError::NotACharacter(_))));
        assert!(matches!(parse_header("Fire / Bennett"), Err(ParseError::NotACharacter(_))));
    }

    #[test]
    fn talent_numbers() {
        assert_eq!(parse_talent("Lv. 6").unwrap(), 6);
        assert_eq!(parse_talent("Lv. 13").unwrap(), 13);
        assert_eq!(parse_talent("Lv. l").unwrap(), 1);
        assert!(parse_talent("Lv. 0").is_err());
        assert!(parse_talent("Lv.").is_err());
    }

    #[test]
    fn tabs_are_detected_from_the_glow() {
        assert_eq!(GENSHIN.character.active_tab(&composite("character-attributes.png")), Some(Tab::Attributes));
        assert_eq!(GENSHIN.character.active_tab(&composite("character-constellation.png")), Some(Tab::Constellation));
        assert_eq!(GENSHIN.character.active_tab(&composite("character-talents.png")), Some(Tab::Talents));
        assert_eq!(GENSHIN.character.active_tab(&composite("character-talents-c6.png")), Some(Tab::Talents));
        let black = RgbaImage::from_pixel(1920, 1080, image::Rgba([0, 0, 0, 255]));
        assert_eq!(GENSHIN.character.active_tab(&GENSHIN.character.composite(&black)), None);
    }

    #[test]
    fn fingerprint_tells_tabs_apart_but_ignores_particles() {
        let s = &GENSHIN.character;
        let a = composite("character-attributes.png");
        let c = composite("character-constellation.png");
        let t = composite("character-talents.png");
        use crate::detect::within;
        let x = composite("character-talents-c6.png");
        assert!(!within(&s.fingerprint(&a), &s.fingerprint(&c), 40));
        assert!(!within(&s.fingerprint(&c), &s.fingerprint(&t), 40));
        assert!(!within(&s.fingerprint(&t), &s.fingerprint(&x), 40), "Bennett vs Xinyan talents");
        // A few drifting white particles must not count as a new screen.
        let mut twinkle = t.clone();
        for (i, (x, y)) in [(140u32, 40u32), (100, 580), (300, 660), (250, 620), (400, 1200)].into_iter().enumerate() {
            for dx in 0..3 {
                twinkle.put_pixel(x + i as u32 + dx, y, image::Rgba([255, 255, 255, 255]));
            }
        }
        assert!(within(&s.fingerprint(&t), &s.fingerprint(&twinkle), 40));
    }

    #[test]
    fn bennett_has_two_constellations() {
        assert_eq!(count_constellations(&GENSHIN.character, &composite("character-constellation.png")), 2);
    }

    #[test]
    fn boosted_talents_are_cyan() {
        let s = &GENSHIN.character;
        let xinyan = composite("character-talents-c6.png");
        let bx = s.talent_boxes(&xinyan);
        assert_eq!([0, 1, 2].map(|i| is_boosted(bx[i].rect, &xinyan)), [false, true, true]);
        let bennett = composite("character-talents.png");
        let bb = s.talent_boxes(&bennett);
        assert_eq!([0, 1, 2].map(|i| is_boosted(bb[i].rect, &bennett)), [false, false, false]);
    }

    #[test]
    fn talents_tab_removes_the_boost() {
        let text = CharacterText {
            header: "Pyro / Xinyan".into(),
            name: String::new(),
            level: String::new(),
            talents: ["Lv. 1".into(), "Lv. 4".into(), "Lv. 4".into()],
            confidence: CharacterConfidence::uniform(1.0),
        };
        let r = read(&GENSHIN.character, Tab::Talents, &text, &composite("character-talents-c6.png")).unwrap();
        assert_eq!(r.who.key, "Xinyan");
        assert_eq!(r.data, TabData::Talents { auto: 1, skill: 1, burst: 1, boosted: [false, true, true] });
    }

    #[test]
    fn column_name_outranks_a_garbled_header_on_attributes() {
        let text = CharacterText {
            header: "Geo/ongli 1".into(),
            name: "Zhongli".into(),
            level: "Level 80 / 80".into(),
            talents: Default::default(),
            confidence: CharacterConfidence::uniform(1.0),
        };
        let r = read(&GENSHIN.character, Tab::Attributes, &text, &composite("character-attributes.png")).unwrap();
        assert_eq!(r.who.key, "Zhongli");
        let traveler = CharacterText { header: "Geo / Eros".into(), name: "Eros".into(), ..text };
        assert_eq!(read(&GENSHIN.character, Tab::Attributes, &traveler, &composite("character-attributes.png")).unwrap().who.key, "TravelerGeo");
    }

    #[test]
    fn attributes_tab_reads_level_and_cap() {
        let text = CharacterText {
            header: "Pyro / Bennett".into(),
            name: "Bennett".into(),
            level: "Level 70 / 70".into(),
            talents: Default::default(),
            confidence: CharacterConfidence::uniform(1.0),
        };
        let r = read(&GENSHIN.character, Tab::Attributes, &text, &composite("character-attributes.png")).unwrap();
        assert_eq!(r.data, TabData::Attributes { level: 70, ascension: 4 });
    }
}
