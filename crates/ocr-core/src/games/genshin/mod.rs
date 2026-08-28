//! Genshin Impact: 1920×1080 borderless, English client.
//!
//! Geometry measured from live captures (see the spec's Layout section).

pub mod parse;
pub mod vocab;

use crate::layout::{Font, Ground, Rect, Region};
use crate::profile::{GameProfile, Regions};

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
        header_anchors: [(250, 20), (250, 240)],
        body_anchor: (250, 300),
        // Warm yellow when the "Equipped:" strip exists, cream or grey otherwise.
        equipped_anchor: (480, 812),
        star_row_y: 258,
        star_x_range: (20, 260),
        lock: Rect::new(370, 305, 45, 42),
    },
    // Produced by training/train.py (see training/README.md).
    model: include_bytes!("../../../../../models/genshin.onnx"),
    charset: include_str!("../../../../../models/genshin.charset.txt"),
    parse: parse::parse,
};
