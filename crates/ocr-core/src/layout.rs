//! Screen geometry for 1920×1080 borderless. Measured from a live capture in
//! the spike; see the spec's Layout section. All region coordinates are in
//! panel space (origin at the panel's top-left).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }
}

/// What the text sits on. Decides preprocessing in `ocr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// Light text on the orange/purple header gradient: OCR the raw pixels.
    Header,
    /// Dark text on the cream body: binarize.
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub rect: Rect,
    pub ground: Ground,
}

const fn region(x: u32, y: u32, w: u32, h: u32, ground: Ground) -> Region {
    Region { rect: Rect::new(x, y, w, h), ground }
}

/// Artifact detail panel in screen coordinates.
pub const PANEL: Rect = Rect::new(1308, 118, 503, 849);

pub const NAME: Region = region(20, 8, 440, 52, Ground::Header);
pub const SLOT: Region = region(20, 68, 300, 36, Ground::Header);
pub const MAIN_LABEL: Region = region(20, 150, 300, 40, Ground::Header);
pub const MAIN_VALUE: Region = region(20, 182, 300, 50, Ground::Header);
pub const LEVEL: Region = region(28, 306, 90, 42, Ground::Header);
pub const SUBS: [Region; 4] = [
    region(54, 356, 426, 34, Ground::Body),
    region(54, 395, 426, 34, Ground::Body),
    region(54, 433, 426, 34, Ground::Body),
    region(54, 472, 426, 34, Ground::Body),
];
pub const SET: Region = region(20, 512, 400, 40, Ground::Body);
pub const EQUIPPED: Region = region(80, 795, 400, 44, Ground::Body);

/// Row through the middle of the rarity stars, and the x span they occupy.
pub const STAR_ROW_Y: u32 = 258;
pub const STAR_X_RANGE: (u32, u32) = (20, 260);

/// The lock button (red when locked, grey when not).
pub const LOCK: Rect = Rect::new(370, 305, 45, 42);

/// Background samples away from text and the item art. The header is warm
/// orange-brown for 5★ and purple for 4★; the body is cream for every
/// rarity. Anything else means no artifact panel is showing.
pub const HEADER_ANCHORS: [(u32, u32); 2] = [(250, 20), (250, 240)];
pub const BODY_ANCHOR: (u32, u32) = (250, 300);
