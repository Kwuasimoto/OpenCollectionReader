//! Screen geometry primitives. Per-game values live in [`crate::games`].

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// What the text sits on. Decides how a crop is normalized before reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// Light text on the dark header gradient.
    Header,
    /// Dark text on the light body.
    Body,
    /// Light text on a dark badge, surrounded by light body.
    Badge,
    /// Light text on the character screen's coloured, animated scene.
    Scene,
}

/// Which rendering of the game font a region uses. Informational for the
/// line model (it reads all of them); used to group training data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Font {
    /// Bold ~36px: the piece name and the main stat value.
    Big,
    /// ~18px white: a weapon's secondary stat value.
    Mid,
    /// ~18px: the slot line.
    Slot,
    /// ~22px: the main stat label.
    MainLabel,
    /// ~19px white on the level badge.
    Level,
    /// ~20px: substats, set name.
    Body,
    /// ~25px: the "Equipped:" strip.
    Equipped,
    /// ~26px white on the dark character screen: `Pyro / Bennett`.
    CharName,
    /// ~24px bold: `Level 70 / 70` (cap dimmed).
    CharLevel,
    /// ~15px: `Lv. 6` under each talent.
    Talent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub rect: Rect,
    pub ground: Ground,
    pub font: Font,
}

impl Region {
    pub const fn new(x: u32, y: u32, w: u32, h: u32, ground: Ground, font: Font) -> Self {
        Self { rect: Rect::new(x, y, w, h), ground, font }
    }
}
