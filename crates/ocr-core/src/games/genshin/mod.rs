//! Genshin Impact: 1920×1080 borderless, English client.
//!
//! Geometry measured from live captures (see the spec's Layout section).

pub mod character;
pub mod parse;
pub mod vocab;
pub mod weapon;

use crate::layout::{Font, Ground, Rect, Region};
use crate::profile::{CharacterScreen, GameProfile, Kind, Regions, Tab, WeaponRegions};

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
    // Produced by training/train.py (see training/README.md).
    model: include_bytes!("../../../../../models/genshin.onnx"),
    charset: include_str!("../../../../../models/genshin.charset.txt"),
    // Character screen, measured on fixtures/screens/character-*.png. The
    // composite stacks the left strip (0,0)-(480,540) over the right column
    // (1400,100)-(1920,900): column points shift by (-1400, +440).
    character: CharacterScreen {
        left: Rect::new(0, 0, 480, 540),
        column: Rect::new(1400, 100, 520, 800),
        // Ends before the `Q` key badge at x≈478.
        header: region(125, 20, 345, 62, Ground::Header, Font::CharName),
        tab_x_range: (100, 480),
        tabs: [(Tab::Attributes, 155), (Tab::Constellation, 363), (Tab::Talents, 433)],
        name: region(62, 568, 340, 42, Ground::Header, Font::CharName),
        level: region(62, 645, 340, 40, Ground::Header, Font::CharLevel),
        nodes: [(120, 718), (172, 828), (210, 938), (208, 1050), (173, 1160), (100, 1272)],
        talents: [
            region(200, 608, 100, 28, Ground::Header, Font::Talent),
            region(200, 699, 100, 28, Ground::Header, Font::Talent),
            region(200, 791, 100, 28, Ground::Header, Font::Talent),
        ],
        // Icons start at x≈305; the level text is right-aligned at ~295.
        talent_search: Rect::new(200, 570, 98, 480),
    },
    parse: parse::parse,
    parse_weapon: weapon::parse,
    read_character: character::read,
    kind_of,
};
