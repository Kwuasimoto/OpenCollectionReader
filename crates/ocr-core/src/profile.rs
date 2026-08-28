//! What makes a game a game: where its item panel is, how to read it, and
//! how to turn the text into an artifact. The pipeline is written against
//! this and nothing else — a second game is a second profile, not a rewrite.

use crate::layout::{Rect, Region};
use crate::model::{Artifact, Weapon};
use crate::ocr::{PanelText, WeaponText};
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
    #[error("no set name found in body rows: {0:?}")]
    NoSetName(Vec<String>),
    #[error("main stat {key} shows {shown} but a {rarity}-star piece at +{level} would show {expected:.1}")]
    MainStatMismatch { key: String, rarity: u8, level: u8, shown: f64, expected: f64 },
    #[error("not confident enough in {region} (confidence {confidence:.2})")]
    LowConfidence { region: String, confidence: f32 },
    /// The panel is some other item (weapon, gadget, a map card…): the slot
    /// line is not an artifact slot. Not an error worth a reject file.
    #[error("not an artifact panel (slot line reads {0:?})")]
    NotAnArtifact(String),
    #[error("not a weapon panel (type line reads {0:?})")]
    NotAWeapon(String),
    #[error("bad refinement: {0:?}")]
    BadRefinement(String),
}

/// What a detail panel shows, decided from its second header line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Artifact,
    Weapon,
}

/// Turns the recognized panel text (plus the pixels, for stars and the
/// lock icon) into an artifact.
pub type ParseFn = fn(&Regions, &PanelText, &RgbaImage) -> Result<Artifact, ParseError>;

pub type WeaponParseFn = fn(&Regions, &WeaponRegions, &WeaponText, &RgbaImage) -> Result<Weapon, ParseError>;

/// Weapon panel geometry. Stars, body anchor and equipped anchor are shared
/// with [`Regions`]; only the text lines and the lock differ.
#[derive(Debug, Clone, Copy)]
pub struct WeaponRegions {
    pub name: Region,
    /// `Sword`, `Claymore`, `Polearm`, `Bow`, `Catalyst`.
    pub kind: Region,
    /// Secondary stat label and value (absent on 1★/2★ weapons).
    pub secondary_label: Region,
    pub secondary_value: Region,
    pub base_atk_label: Region,
    pub base_atk_value: Region,
    /// `Lv. 60/60` badge.
    pub level: Region,
    /// `Refinement Rank N` (gold text right of its badge).
    pub refinement: Region,
    pub lock: Rect,
    pub equipped: Region,
}

/// Panel geometry at the supported resolution, in panel coordinates.
#[derive(Debug, Clone, Copy)]
pub struct Regions {
    pub name: Region,
    pub slot: Region,
    pub main_label: Region,
    pub main_value: Region,
    pub level: Region,
    pub equipped: Region,
    /// First body row; later rows share x/w/h and step down by `body_row_pitch`.
    pub body_row: Region,
    pub body_row_pitch: f32,
    pub body_rows: usize,
    /// Background samples that must look like the header for a panel to count.
    /// Background sample that must look like the body.
    pub body_anchor: (u32, u32),
    /// Inside the "Equipped:" strip, right of its text.
    pub equipped_anchor: (u32, u32),
    /// Row through the rarity stars and the x span they occupy.
    pub star_row_y: u32,
    pub star_x_range: (u32, u32),
    pub lock: Rect,
}

impl Regions {
    pub fn body_row(&self, i: usize) -> Region {
        let mut row = self.body_row;
        row.rect.y = self.body_row.rect.y + (i as f32 * self.body_row_pitch).round() as u32;
        row
    }
}

pub struct GameProfile {
    pub name: &'static str,
    /// Substring of the game window's title.
    pub window_title: &'static str,
    /// The only window size v1 supports.
    pub supported_size: (i32, i32),
    /// The item detail panel in screen coordinates.
    pub panel: Rect,
    pub regions: Regions,
    pub weapon_regions: WeaponRegions,
    /// ONNX line-reading model trained on this game's font. Empty until trained.
    pub model: &'static [u8],
    /// Model output classes after the CTC blank, one character per line.
    pub charset: &'static str,
    pub parse: ParseFn,
    pub parse_weapon: WeaponParseFn,
    /// Which parser a panel belongs to, from its second header line.
    pub kind_of: fn(&str) -> Option<Kind>,
}
