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

/// Who the Attributes tab is about: the column name snapped to the
/// character list, else the elemental Traveler (their name is player-chosen).
pub fn identify(screen: &CharacterScreen, name: &str, composite: &RgbaImage) -> Result<Identity, ParseError> {
    let element = screen.element(composite).ok_or_else(|| ParseError::NotACharacter("no element badge".into()))?;
    let name = name.trim();
    if name.is_empty() {
        return Err(ParseError::NotACharacter("no name in the column".into()));
    }
    let key = vocab::snap_character(name).map(str::to_string).unwrap_or_else(|| format!("Traveler{element}"));
    Ok(Identity { key, display: name.to_string(), element: element.to_string() })
}

/// `Lv. 6` → 6 (the number as displayed, boost included).
pub fn parse_talent(s: &str) -> Result<u8, ParseError> {
    let bad = || ParseError::BadNumber { what: "talent level", text: s.to_string() };
    // A sparkle right after the number reads as a trailing bullet or dot.
    let digits: String = s
        .trim_end()
        .trim_end_matches(|c: char| !c.is_alphanumeric())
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
    let who = match tab {
        Tab::Attributes => {
            gate("name", c.name)?;
            Some(identify(screen, &text.name, composite)?)
        }
        _ => None,
    };
    let data = match tab {
        Tab::Attributes => {
            gate("level", c.level)?;
            let (level, ascension) = parse_level(&text.level)?;
            TabData::Attributes { level, ascension }
        }
        Tab::Constellation => TabData::Constellation { count: count_constellations(screen, composite) },
        Tab::Talents => {
            let mut shown = [0u8; 3];
            let mut boosted = [false; 3];
            for i in 0..3 {
                gate(["auto", "skill", "burst"][i], c.talents[i])?;
                shown[i] = parse_talent(&text.talents[i])?;
                boosted[i] = is_boosted(text.talent_boxes[i], composite);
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

/// Whether a line reads like `Lv. N`: a short non-digit prefix and one or
/// two digits at the end, nothing else. The profile's `is_level_line`.
pub fn looks_like_level(text: &str) -> bool {
    // A sparkle right after the number reads as a trailing bullet or dot.
    let t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let t = t.trim_end_matches(|c: char| !c.is_alphanumeric());
    let digits = t.chars().rev().take_while(char::is_ascii_digit).count();
    let prefix: String = t.chars().take(t.chars().count().saturating_sub(digits)).filter(|c| c.is_alphanumeric()).collect();
    // `Lv.`, `L.`, `•Lv.` — never another number (`1 s,5`, `7 1 1,1`) or
    // stray letters (`C T1`).
    (1..=2).contains(&digits) && matches!(prefix.as_str(), "" | "Lv" | "L" | "v" | "LV" | "lv" | "l")
}

/// A talent level raised by a constellation is drawn cyan (63,227,227)
/// instead of white; ≥30 such pixels in the level box means boosted. The
/// test is strict (G and B above 200) because a Cryo sky or an Anemo haze
/// passes a looser one — a boosted box measured 193–200, unboosted ones 0.
pub fn is_boosted(r: Rect, img: &RgbaImage) -> bool {
    let mut cyan = 0u32;
    for y in r.y..(r.y + r.h).min(img.height()) {
        for x in r.x..(r.x + r.w).min(img.width()) {
            let [rr, g, b, _] = img.get_pixel(x, y).0;
            if rr < 120 && g > 200 && b > 200 {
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

    fn text(name: &str, level: &str, talents: [&str; 3]) -> CharacterText {
        CharacterText {
            name: name.into(),
            level: level.into(),
            talents: talents.map(str::to_string),
            talent_boxes: GENSHIN.character.talents.map(|r| r.rect),
            confidence: CharacterConfidence::uniform(1.0),
        }
    }

    #[test]
    fn element_comes_from_the_badge() {
        let s = &GENSHIN.character;
        assert_eq!(s.element(&composite("character-attributes.png")), Some("Pyro"));
        assert_eq!(s.element(&composite("character-talents-c6.png")), Some("Pyro"));
        assert_eq!(s.element(&composite("composite-talents-mona.png")), Some("Hydro"));
        assert_eq!(s.element(&composite("composite-talents-zhongli.png")), Some("Geo"));
        assert_eq!(s.element(&composite("composite-constellation-animating.png")), Some("Electro"));
        let black = RgbaImage::from_pixel(1920, 1080, image::Rgba([0, 0, 0, 255]));
        assert_eq!(s.element(&s.composite(&black)), None);
    }

    /// One fixture per element: the badge must name it, the Attributes
    /// content must be settled, and the normalized name crop must come out
    /// as clean ink on white: no more than 13% mid-grey blotch (luma alone
    /// left 12% on Geo), with a plausible amount of ink.
    #[test]
    fn every_element_is_detected_and_normalizes_to_clean_text() {
        use crate::crnn::prepare;
        use crate::ocr::crop;
        let s = &GENSHIN.character;
        let mut table = String::new();
        let mut worst = 0f32;
        for el in ["Pyro", "Hydro", "Geo", "Electro", "Anemo", "Cryo", "Dendro"] {
            let img = composite(&format!("element-{}.png", el.to_lowercase()));
            assert_eq!(s.element(&img), Some(el), "badge of {el}");
            assert!(s.settled(Tab::Attributes, &img), "{el} fixture is settled");
            let (gray, width) = prepare(s.name, &crop(&img, s.name));
            let used: Vec<u8> = gray.enumerate_pixels().filter(|(x, _, _)| *x < width).map(|(_, _, p)| p.0[0]).collect();
            let mid = used.iter().filter(|v| (40..=215).contains(*v)).count() as f32 / used.len() as f32;
            let ink = used.iter().filter(|v| **v < 60).count() as f32 / used.len() as f32;
            table.push_str(&format!("  {el:8} blotch {:5.1}%  ink {:5.1}%
", mid * 100.0, ink * 100.0));
            assert!((0.02..=0.25).contains(&ink), "{el}: {:.1}% ink
{table}", ink * 100.0);
            worst = worst.max(mid);
        }
        // Anemo's star-dense scene sits at ~16%: static white stars survive
        // any colour axis and are the speckle-augmentation case. Anything
        // above 18% means a normalization regression on some element.
        eprintln!("normalized name crop per element:
{table}");
        assert!(worst <= 0.18, "mid-grey blotch too high:
{table}");
        // An unknown badge colour is reported as unknown, never guessed.
        let mut magenta = composite("element-pyro.png");
        for y in 20..55 {
            for x in 24..57 {
                magenta.put_pixel(x, y, image::Rgba([220, 40, 200, 255]));
            }
        }
        assert_eq!(s.element(&magenta), None);
    }

    #[test]
    fn column_name_identifies_characters_and_the_traveler() {
        let s = &GENSHIN.character;
        let a = composite("character-attributes.png");
        let b = identify(s, "Bennett", &a).unwrap();
        assert_eq!((b.key.as_str(), b.element.as_str(), b.display.as_str()), ("Bennett", "Pyro", "Bennett"));
        assert_eq!(identify(s, "Eros", &a).unwrap().key, "TravelerPyro");
        assert_eq!(identify(s, "Kujou Sara", &a).unwrap().key, "KujouSara");
        // fixtures/screens/composite-attributes-kaeya-sparkle.png: a 2px
        // white particle right after the name reads as a bullet; snapping
        // absorbs it (and the label text must not include it).
        assert_eq!(identify(s, "Kaeya•", &a).unwrap().key, "Kaeya");
        assert!(matches!(identify(s, "", &a), Err(ParseError::NotACharacter(_))));
    }

    #[test]
    fn header_signature_separates_names_but_not_sparkles() {
        use crate::profile::same_header;
        let s = &GENSHIN.character;
        let name = |frame: &RgbaImage| {
            let r = s.header_name;
            s.header_name_print(&image::imageops::crop_imm(frame, r.x, r.y, r.w, r.h).to_image())
        };
        let frame = |file: &str| image::open(format!("{}/../../fixtures/screens/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap().to_rgba8();
        let bennett = frame("character-attributes.png");
        let bennett_again = frame("character-talents.png"); // same name, another tab
        let xinyan = frame("character-talents-c6.png");
        assert!(same_header(&name(&bennett), &name(&bennett_again)), "Bennett on two tabs is one name");
        assert!(!same_header(&name(&bennett), &name(&xinyan)), "Bennett vs Xinyan");
        let mut twinkle = bennett.clone();
        for (x, y) in [(400u32, 30u32), (401, 30), (460, 60), (300, 70)] {
            twinkle.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
        }
        assert!(same_header(&name(&bennett), &name(&twinkle)), "sparkles are not a new name");
    }

    #[test]
    fn talent_numbers() {
        assert_eq!(parse_talent("Lv. 6").unwrap(), 6);
        assert_eq!(parse_talent("Lv. 13").unwrap(), 13);
        assert_eq!(parse_talent("Lv. l").unwrap(), 1);
        assert_eq!(parse_talent("Lv. 1•").unwrap(), 1, "sparkle after the digit");
        assert_eq!(parse_talent("Lv. 4.").unwrap(), 4);
        assert!(parse_talent("Lv. 0").is_err());
        assert!(parse_talent("Lv.").is_err());
    }

    #[test]
    fn tabs_are_detected_from_the_glow() {
        let s = &GENSHIN.character;
        assert_eq!(s.active_tab(&composite("character-attributes.png")), Some(Tab::Attributes));
        assert_eq!(s.active_tab(&composite("character-constellation.png")), Some(Tab::Constellation));
        assert_eq!(s.active_tab(&composite("character-talents.png")), Some(Tab::Talents));
        assert_eq!(s.active_tab(&composite("character-talents-c6.png")), Some(Tab::Talents));
        assert_eq!(s.active_tab(&composite("composite-talents-mona.png")), Some(Tab::Talents));
        let black = RgbaImage::from_pixel(1920, 1080, image::Rgba([0, 0, 0, 255]));
        assert_eq!(s.active_tab(&s.composite(&black)), None);
    }

    #[test]
    fn transitional_screens_are_not_settled() {
        let s = &GENSHIN.character;
        assert!(s.settled(Tab::Attributes, &composite("character-attributes.png")));
        assert!(s.settled(Tab::Talents, &composite("composite-talents-mona.png")));
        assert!(s.settled(Tab::Constellation, &composite("character-constellation.png")));
        let (w, h) = s.composite_size();
        let blank = RgbaImage::from_pixel(w, h, image::Rgba([20, 20, 20, 255]));
        assert!(!s.settled(Tab::Attributes, &blank));
        assert!(!s.settled(Tab::Talents, &blank));
        assert!(!s.settled(Tab::Constellation, &composite("composite-constellation-fading.png")), "a fading panel is not settled");
        assert!(!s.settled(Tab::Constellation, &composite("composite-constellation-animating.png")), "nodes still animating in");
    }

    /// The true `Lv.` rows of each fixture must be among the candidates
    /// (the reader picks the three that read as levels).
    #[test]
    fn talent_level_rows_are_among_the_candidates() {
        let s = &GENSHIN.character;
        let cases: [(&str, [u32; 3]); 6] = [
            ("character-talents.png", [464, 555, 646]),      // Bennett
            ("character-talents-c6.png", [464, 555, 646]),   // Xinyan, two cyan
            ("composite-talents-zhongli.png", [464, 555, 647]),
            ("composite-talents-mona.png", [464, 555, 738]), // alternate sprint in row 3
            ("composite-talents-qiqi.png", [464, 555, 664]), // wrapped name, bright scene
            ("composite-talents-sucrose.png", [463, 563, 660]), // wrapped names, two cyan
        ];
        for (file, rows) in cases {
            let img = composite(file);
            let candidates = s.talent_candidates(&img);
            for y in rows {
                assert!(
                    candidates.iter().any(|c| (c.rect.y + 6).abs_diff(y) <= 8),
                    "{file}: no candidate at y≈{y}; candidates {:?}",
                    candidates.iter().map(|c| c.rect.y + 6).collect::<Vec<_>>()
                );
            }
            assert!(candidates.len() <= 12, "{file}: {} candidates", candidates.len());
        }
    }

    #[test]
    fn level_lines_look_like_levels() {
        use super::looks_like_level;
        for ok in ["Lv. 1", "Lv. 13", "L. 4", "Lv.9", "•Lv. 2", "Lv. 1•", "Lv. 6."] {
            assert!(looks_like_level(ok), "{ok:?}");
        }
        for bad in ["Fortune", "75 / Type II", "1x", "•,AC", "F VI0S", "", "Creation - 6308", "1 s,5", "7 1 1,1", "C T1"] {
            assert!(!looks_like_level(bad), "{bad:?}");
        }
    }

    #[test]
    fn bennett_has_two_constellations() {
        assert_eq!(count_constellations(&GENSHIN.character, &composite("character-constellation.png")), 2);
    }

    #[test]
    fn boosted_talents_are_cyan() {
        let at = |y: u32| Rect::new(160, y - 6, 100, 28);
        let xinyan = composite("character-talents-c6.png");
        assert_eq!([464, 555, 646].map(|y| is_boosted(at(y), &xinyan)), [false, true, true]);
        let bennett = composite("character-talents.png");
        assert_eq!([464, 555, 646].map(|y| is_boosted(at(y), &bennett)), [false, false, false]);
        let sucrose = composite("composite-talents-sucrose.png");
        assert_eq!([463, 563, 660].map(|y| is_boosted(at(y), &sucrose)), [false, true, true]);
    }

    #[test]
    fn talents_tab_removes_the_boost() {
        let r = read(&GENSHIN.character, Tab::Talents, &text("", "", ["Lv. 1", "Lv. 4", "Lv. 4"]), &composite("character-talents-c6.png")).unwrap();
        assert_eq!(r.who, None);
        assert_eq!(r.data, TabData::Talents { auto: 1, skill: 1, burst: 1, boosted: [false, true, true] });
    }

    #[test]
    fn attributes_tab_reads_identity_level_and_cap() {
        let r = read(&GENSHIN.character, Tab::Attributes, &text("Bennett", "Level 70 / 70", ["", "", ""]), &composite("character-attributes.png")).unwrap();
        assert_eq!(r.who.as_ref().map(|w| w.key.as_str()), Some("Bennett"));
        assert_eq!(r.data, TabData::Attributes { level: 70, ascension: 4 });
    }
}
