//! Genshin Impact: 1920×1080 borderless, English client.
//!
//! Geometry measured from live captures (see the spec's Layout section).

pub mod character;
pub mod parse;
pub mod rarity;
pub mod vocab;
pub mod weapon;

use crate::layout::{Font, Ground, Rect, Region};
use image::RgbaImage;
use crate::profile::{CharacterScreen, GameProfile, Kind, ModelSpec, Regions, Tab, WeaponRegions};

/// Artifact slots and weapon types never collide, so the second header
/// line alone says which parser owns the panel.
pub fn kind_of(slot_line: &str) -> Option<Kind> {
    if vocab::snap_slot(slot_line).is_some() {
        Some(Kind::Artifact)
    } else if vocab::snap_weapon_type(slot_line).is_some() {
        Some(Kind::Weapon)
    } else {
        None
    }
}

/// An item panel of any rarity shows at least one yellow star on the star
/// row and a cream body. The blurred inventory behind an empty panel slot
/// has neither; the header tint is deliberately not consulted so 1★–5★
/// artifacts and weapons all pass.
pub fn looks_like_item(regions: &Regions, panel: &RgbaImage) -> bool {
    let (x, y) = regions.body_anchor;
    let body_ok = x < panel.width() && y < panel.height() && {
        let [r, g, b, _] = panel.get_pixel(x, y).0;
        is_cream(r, g, b)
    };
    body_ok && count_stars(regions, panel) >= 1
}

/// Number of yellow star blobs along the star row (runs of ≥6 yellow
/// pixels); rarity for artifacts and weapons alike.
pub fn count_stars(regions: &Regions, panel: &RgbaImage) -> u8 {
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

/// The body background, `(236,229,216)` on the fixture.
fn is_cream(r: u8, g: u8, b: u8) -> bool {
    r >= 215 && g >= 205 && b >= 190 && r >= g && g >= b
}

const fn region(x: u32, y: u32, w: u32, h: u32, ground: Ground, font: Font) -> Region {
    Region::new(x, y, w, h, ground, font)
}

pub static GENSHIN: GameProfile = GameProfile {
    name: "Genshin Impact",
    window_title: "Genshin Impact",
    supported_size: (1920, 1080),
    panel: Rect::new(1308, 118, 503, 849),
    regions: Regions {
        name: region(20, 8, 460, 52, Ground::Header, Font::Big),
        slot: region(20, 68, 300, 36, Ground::Header, Font::Slot),
        // Header text regions stop at x=270 so the item art never intrudes,
        // and the label stops above the value's digits.
        main_label: region(20, 150, 250, 36, Ground::Header, Font::MainLabel),
        main_value: region(20, 186, 250, 46, Ground::Header, Font::Big),
        level: region(28, 306, 90, 42, Ground::Badge, Font::Level),
        equipped: region(80, 795, 400, 44, Ground::Body, Font::Equipped),
        body_row: region(30, 356, 450, 34, Ground::Body, Font::Body),
        body_row_pitch: 38.7,
        body_rows: 7,
        // Warm orange-brown for 5★, purple for 4★; the body is cream.
        body_anchor: (250, 300),
        // Warm yellow when the "Equipped:" strip exists, cream or grey otherwise.
        equipped_anchor: (480, 812),
        star_row_y: 258,
        star_x_range: (20, 260),
        lock: Rect::new(370, 305, 45, 42),
    },
    // Measured on recorded 5★/4★/3★ weapon panels (fixtures/weapon-*.png).
    weapon_regions: WeaponRegions {
        name: region(20, 8, 460, 52, Ground::Header, Font::Big),
        kind: region(20, 68, 300, 36, Ground::Header, Font::Slot),
        secondary_label: region(20, 98, 300, 30, Ground::Header, Font::MainLabel),
        secondary_value: region(20, 124, 300, 32, Ground::Header, Font::Mid),
        base_atk_label: region(20, 158, 300, 30, Ground::Header, Font::MainLabel),
        base_atk_value: region(20, 186, 250, 46, Ground::Header, Font::Big),
        level: region(28, 306, 140, 42, Ground::Badge, Font::Level),
        refinement: region(68, 348, 300, 40, Ground::Body, Font::Body),
        lock: Rect::new(430, 303, 40, 42),
        equipped: region(80, 795, 400, 44, Ground::Body, Font::Equipped),
    },
    // Produced by training/train.py (see training/README.md). Installed
    // from the release assets at runtime, not compiled in.
    model: ModelSpec {
        id: "genshin",
        revision: 4,
        onnx: "genshin.onnx",
        charset: "genshin.charset.txt",
        sha256: "1e2a79414741ee65fa5eda974dd26389eb575f0a2e821dccad432680d18a2e7e",
        bytes: 2_749_543,
    },
    // Character screen, measured on fixtures/screens/character-*.png. The
    // composite stacks the element badge (35,10)-(125,90), the tab strip
    // (100,130)-(480,460) and the right column (1440,120)-(1810,900):
    // column points shift by (-1440, +290).
    character: CharacterScreen {
        icon: Rect::new(35, 10, 90, 80),
        tabs_strip: Rect::new(100, 130, 380, 330),
        column: Rect::new(1440, 120, 370, 780),
        header_name: Rect::new(240, 20, 240, 62),
        badge: (40, 37, 16),
        // Badge interior hue per element, measured over 120 recordings.
        element_hues: &[("Pyro", 20), ("Geo", 44), ("Dendro", 90), ("Anemo", 181), ("Cryo", 189), ("Hydro", 211), ("Electro", 266)],
        tab_x_range: (0, 380),
        tabs: [(Tab::Attributes, 105), (Tab::Constellation, 313), (Tab::Talents, 383)],
        name: region(22, 418, 340, 42, Ground::Scene, Font::CharName),
        level: region(22, 495, 340, 40, Ground::Scene, Font::CharLevel),
        nodes: [(80, 568), (132, 678), (170, 788), (168, 900), (133, 1010), (60, 1122)],
        talents: [
            region(160, 458, 100, 28, Ground::Scene, Font::Talent),
            region(160, 549, 100, 28, Ground::Scene, Font::Talent),
            region(160, 641, 100, 28, Ground::Scene, Font::Talent),
        ],
        // Icons start at x≈265; the level text is right-aligned at ~255.
        talent_search: Rect::new(160, 420, 98, 480),
        is_level_line: character::looks_like_level,
    },
    is_item: looks_like_item,
    parse: parse::parse,
    parse_weapon: weapon::parse,
    read_character: character::read,
    kind_of,
    weapon_rarity: rarity::weapon_rarity,
    character_rarity: rarity::character_rarity,
};

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn fixture() -> RgbaImage {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
        image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
    }

    #[test]
    fn fixture_looks_like_item() {
        assert!(looks_like_item(&GENSHIN.regions, &fixture()));
        assert_eq!(count_stars(&GENSHIN.regions, &fixture()), 5);
        assert!(!looks_like_item(&GENSHIN.regions, &RgbaImage::from_pixel(503, 849, Rgba([255, 255, 255, 255]))));
        assert!(is_cream(236, 229, 216));
    }
}
