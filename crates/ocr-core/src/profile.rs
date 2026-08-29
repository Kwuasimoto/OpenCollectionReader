//! What makes a game a game: where its item panel is, how to read it, and
//! how to turn the text into an artifact. The pipeline is written against
//! this and nothing else — a second game is a second profile, not a rewrite.

use crate::layout::{Rect, Region};
use crate::model::{Artifact, Weapon};
use crate::ocr::{CharacterText, PanelText, WeaponText};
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
    #[error("not a character screen (header reads {0:?})")]
    NotACharacter(String),
}

/// What a detail panel shows, decided from its second header line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Artifact,
    Weapon,
    /// A character-screen composite (never returned by `kind_of`, which
    /// only sees Bag panels; decided by the sample's size instead).
    Character,
}

/// Turns the recognized panel text (plus the pixels, for stars and the
/// lock icon) into an artifact.
pub type ParseFn = fn(&Regions, &PanelText, &RgbaImage) -> Result<Artifact, ParseError>;

pub type WeaponParseFn = fn(&Regions, &WeaponRegions, &WeaponText, &RgbaImage) -> Result<Weapon, ParseError>;
pub type CharacterReadFn = fn(&CharacterScreen, Tab, &CharacterText, &RgbaImage) -> Result<Reading, ParseError>;

/// The character screen tabs that carry GOOD data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Tab {
    Attributes,
    Constellation,
    Talents,
}

/// Who a character screen is about. The Traveler's name is player-chosen,
/// so an unknown name becomes the elemental Traveler key GOOD expects.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub key: String,
    /// Name as shown in the header.
    pub display: String,
    pub element: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "tab", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum TabData {
    Attributes { level: u8, ascension: u8 },
    Constellation { count: u8 },
    /// Base levels (boost already removed) and which lines were boosted.
    Talents { auto: u8, skill: u8, burst: u8, boosted: [bool; 3] },
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Reading {
    pub who: Identity,
    pub data: TabData,
}

/// The character screen: two screen rectangles stacked into one composite
/// sample (left strip with header and tab labels above the right column),
/// so the recorder, Review tab and training treat it like a panel. Regions
/// and points below are in composite coordinates.
#[derive(Debug, Clone, Copy)]
pub struct CharacterScreen {
    pub left: Rect,
    pub column: Rect,
    /// `Pyro / Bennett`.
    pub header: Region,
    /// x span of the tab labels and the y centre of each tab's label.
    pub tab_x_range: (u32, u32),
    pub tabs: [(Tab, u32); 3],
    /// Attributes tab.
    pub name: Region,
    pub level: Region,
    /// Constellation tab: node centres, C1 first.
    pub nodes: [(u32, u32); 6],
    /// Talents tab: `Lv. N` boxes for auto, skill, burst where a character
    /// without an alternate sprint and without wrapped names shows them.
    /// The real boxes are located per screen by [`Self::talent_boxes`].
    pub talents: [Region; 3],
    /// Column window searched for the white `Lv. N` lines.
    pub talent_search: Rect,
}

impl CharacterScreen {
    pub fn composite_size(&self) -> (u32, u32) {
        (self.left.w.max(self.column.w), self.left.h + self.column.h)
    }

    /// Stacks the two crops top to bottom, left-aligned, black elsewhere.
    pub fn stack(&self, left: &RgbaImage, column: &RgbaImage) -> RgbaImage {
        let (w, h) = self.composite_size();
        let mut out = RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
        image::imageops::replace(&mut out, left, 0, 0);
        image::imageops::replace(&mut out, column, 0, i64::from(self.left.h));
        out
    }

    /// The composite for a whole frame (tests and fixtures).
    pub fn composite(&self, frame: &RgbaImage) -> RgbaImage {
        let crop = |r: Rect| image::imageops::crop_imm(frame, r.x, r.y, r.w, r.h).to_image();
        self.stack(&crop(self.left), &crop(self.column))
    }

    pub fn is_composite(&self, img: &RgbaImage) -> bool {
        (img.width(), img.height()) == self.composite_size()
    }

    /// Whether the tab's own content has finished appearing: the Attributes
    /// column shows a name, the Talents column shows three level lines.
    /// A frame caught mid-transition reads as empty text and would only
    /// pollute the samples.
    pub fn settled(&self, tab: Tab, img: &RgbaImage) -> bool {
        match tab {
            Tab::Attributes => {
                let r = self.name.rect;
                let mut white = 0u32;
                for y in r.y..(r.y + r.h).min(img.height()) {
                    for x in r.x..(r.x + r.w).min(img.width()) {
                        let [rr, g, b, _] = img.get_pixel(x, y).0;
                        if rr.min(g).min(b) > 200 {
                            white += 1;
                        }
                    }
                }
                white >= 150
            }
            Tab::Talents => self.talent_bands(img).len() >= 3,
            // Every node carries a white glyph (icon or padlock); while the
            // panel fades in they are dim.
            Tab::Constellation => {
                let glyph_white: u32 = self
                    .nodes
                    .iter()
                    .map(|&(cx, cy)| {
                        let mut n = 0u32;
                        for y in cy.saturating_sub(10)..(cy + 10).min(img.height()) {
                            for x in cx.saturating_sub(10)..(cx + 10).min(img.width()) {
                                let [r, g, b, _] = img.get_pixel(x, y).0;
                                if r.min(g).min(b) > 200 {
                                    n += 1;
                                }
                            }
                        }
                        n
                    })
                    .sum();
                glyph_white >= 120
            }
        }
    }

    /// Bands of white text rows in the talent search window, top to bottom.
    fn talent_bands(&self, img: &RgbaImage) -> Vec<(u32, u32)> {
        let s = self.talent_search;
        let row_white = |y: u32| -> u32 {
            (s.x..(s.x + s.w).min(img.width()))
                .filter(|&x| {
                    let [r, g, b, _] = img.get_pixel(x, y).0;
                    r.min(g).min(b) > 200
                })
                .count() as u32
        };
        let mut bands: Vec<(u32, u32)> = Vec::new();
        let mut start: Option<u32> = None;
        for y in s.y..=(s.y + s.h).min(img.height()) {
            let ink = y < s.y + s.h && y < img.height() && row_white(y) >= 3;
            match (start, ink) {
                (None, true) => start = Some(y),
                (Some(y0), false) => {
                    if y - y0 >= 6 {
                        bands.push((y0, y));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        bands
    }

    /// Where the three combat-talent `Lv. N` lines are on this screen: the
    /// first three bands of white text in the search window, top to bottom
    /// (talent names are cream, passives and an alternate sprint carry no
    /// level, so only levels are white). Falls back to the nominal boxes
    /// when fewer than three bands are found.
    pub fn talent_boxes(&self, img: &RgbaImage) -> [Region; 3] {
        let bands = self.talent_bands(img);
        if bands.len() < 3 {
            return self.talents;
        }
        let mut out = self.talents;
        for (i, (y0, y1)) in bands.iter().take(3).enumerate() {
            let nominal = self.talents[i];
            let h = (y1 - y0) + 12;
            out[i] = Region { rect: Rect::new(nominal.rect.x, y0.saturating_sub(6), nominal.rect.w, h), ..nominal };
        }
        out
    }

    /// Identity of a composite for change detection, compared with a
    /// tolerance (see [`crate::detect::within`]): the open tab, then the
    /// bright-pixel count of each text region split into 8 column segments
    /// (so names of equal width still differ), then — on the Constellation
    /// tab only, where they mean something — each node's ring brightness in
    /// hundredths. Drifting particles move these by a few pixels; a
    /// different name, level or tab moves them by far more.
    pub fn fingerprint(&self, img: &RgbaImage) -> Vec<i64> {
        let tab = self.active_tab(img);
        // Text is white or cream (low saturation); a bright golden scene
        // behind it is not, and must not count.
        let segments = |r: Rect, min_channel: u8| -> [i64; 8] {
            let mut seg = [0i64; 8];
            for y in r.y..(r.y + r.h).min(img.height()) {
                for x in r.x..(r.x + r.w).min(img.width()) {
                    let [rr, g, b, _] = img.get_pixel(x, y).0;
                    let (lo, hi) = (rr.min(g).min(b), rr.max(g).max(b));
                    if lo > min_channel && hi - lo < 90 {
                        seg[((x - r.x) * 8 / r.w.max(1)).min(7) as usize] += 1;
                    }
                }
            }
            seg
        };
        let ring = |(cx, cy): (u32, u32)| -> i64 {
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
            if n == 0 { 0 } else { (sum / n as f32 * 100.0) as i64 }
        };
        let mut parts: Vec<i64> = vec![tab.map_or(0, |t| (t as i64 + 1) * 10_000)];
        parts.extend(segments(self.header.rect, 120)); // cream header text
        parts.extend(segments(self.name.rect, 200));
        parts.extend(segments(self.level.rect, 200));
        for t in &self.talent_boxes(img) {
            parts.extend(segments(t.rect, 200));
        }
        if tab == Some(Tab::Constellation) {
            parts.extend(self.nodes.map(ring));
        } else {
            parts.extend([0i64; 6]);
        }
        parts
    }

    /// Which tab is open: the header must hold text and exactly one tab
    /// label must glow (≥500 near-white pixels in its band; inactive labels
    /// have none, the active one 1600–2800 on the fixtures).
    pub fn active_tab(&self, composite: &RgbaImage) -> Option<Tab> {
        let bright = |x0: u32, y0: u32, x1: u32, y1: u32| -> u32 {
            let mut n = 0;
            for y in y0..y1.min(composite.height()) {
                for x in x0..x1.min(composite.width()) {
                    let [r, g, b, _] = composite.get_pixel(x, y).0;
                    if r.min(g).min(b) > 200 {
                        n += 1;
                    }
                }
            }
            n
        };
        // The header text is warm cream, (211,188,142) on the fixtures, so
        // it gets its own test: ≥300 pixels with every channel above 120
        // (the fixtures have ~1000); the tab glow does the discriminating.
        let h = self.header.rect;
        let mut header_ink = 0u32;
        for y in h.y..(h.y + h.h).min(composite.height()) {
            for x in h.x..(h.x + h.w).min(composite.width()) {
                let [r, g, b, _] = composite.get_pixel(x, y).0;
                if r.min(g).min(b) > 120 {
                    header_ink += 1;
                }
            }
        }
        if header_ink < 300 {
            return None;
        }
        let (x0, x1) = self.tab_x_range;
        let mut lit = self.tabs.iter().filter(|(_, y)| bright(x0, y.saturating_sub(25), x1, y + 25) >= 500);
        match (lit.next(), lit.next()) {
            (Some((tab, _)), None) => Some(*tab),
            _ => None,
        }
    }
}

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
    pub character: CharacterScreen,
    /// ONNX line-reading model trained on this game's font. Empty until trained.
    pub model: &'static [u8],
    /// Model output classes after the CTC blank, one character per line.
    pub charset: &'static str,
    pub parse: ParseFn,
    pub parse_weapon: WeaponParseFn,
    pub read_character: CharacterReadFn,
    /// Which parser a panel belongs to, from its second header line.
    pub kind_of: fn(&str) -> Option<Kind>,
}
