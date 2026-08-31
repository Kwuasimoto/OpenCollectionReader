//! What makes a game a game: where its item panel is, how to read it, and
//! how to turn the text into an artifact. The pipeline is written against
//! this and nothing else — a second game is a second profile, not a rewrite.

use crate::layout::{Rect, Region};
use crate::model::{Artifact, Weapon};
use crate::ocr::{CharacterText, PanelText, WeaponText};
use image::RgbaImage;
use std::path::{Path, PathBuf};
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
    /// Known on the Attributes tab (column name + badge); the other tabs
    /// attach to whichever character's Attributes were read last.
    pub who: Option<Identity>,
    pub data: TabData,
}

/// Whether two header-name signatures are the same name: at most 15% of
/// the 4 px columns differ by more than a sparkle's worth (8 px). Names of
/// equal length still differ in most columns because the glyphs do.
pub fn same_header(a: &[i64], b: &[i64]) -> bool {
    a.len() == b.len() && {
        let differing = a.iter().zip(b).filter(|(x, y)| (*x - *y).abs() > 8).count();
        differing * 100 <= a.len() * 15
    }
}

/// The character screen. Three screen rectangles are stacked into one
/// composite sample — the element badge, the tab-label strip, and the
/// right column (name, level, constellation nodes, talent levels) — so the
/// recorder, Review tab and training treat it like a panel. The header's
/// character name is deliberately left out: on the Attributes tab the
/// column shows it larger, and the other tabs attach to the character
/// whose Attributes were read last. Regions and points below are in
/// composite coordinates.
#[derive(Debug, Clone, Copy)]
pub struct CharacterScreen {
    /// Screen rectangles, stacked top to bottom in this order.
    pub icon: Rect,
    pub tabs_strip: Rect,
    pub column: Rect,
    /// Screen rectangle of the header's character name: captured only to
    /// notice a character switch, never read or recorded.
    pub header_name: Rect,
    /// Centre and radius of the element badge's coloured interior.
    pub badge: (u32, u32, u32),
    /// Element name by badge hue (degrees), nearest wins.
    pub element_hues: &'static [(&'static str, u16)],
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
    /// Whether OCR'd text reads like this game's talent-level line
    /// (`Lv. N` for Genshin) — label knowledge stays out of the engine.
    pub is_level_line: fn(&str) -> bool,
}

impl CharacterScreen {
    pub fn composite_size(&self) -> (u32, u32) {
        (self.icon.w.max(self.tabs_strip.w).max(self.column.w), self.icon.h + self.tabs_strip.h + self.column.h)
    }

    /// Stacks the three crops top to bottom, left-aligned, black elsewhere.
    pub fn stack(&self, icon: &RgbaImage, tabs: &RgbaImage, column: &RgbaImage) -> RgbaImage {
        let (w, h) = self.composite_size();
        let mut out = RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]));
        image::imageops::replace(&mut out, icon, 0, 0);
        image::imageops::replace(&mut out, tabs, 0, i64::from(self.icon.h));
        image::imageops::replace(&mut out, column, 0, i64::from(self.icon.h + self.tabs_strip.h));
        out
    }

    /// The composite for a whole frame (tests and fixtures).
    pub fn composite(&self, frame: &RgbaImage) -> RgbaImage {
        let crop = |r: Rect| image::imageops::crop_imm(frame, r.x, r.y, r.w, r.h).to_image();
        self.stack(&crop(self.icon), &crop(self.tabs_strip), &crop(self.column))
    }

    pub fn is_composite(&self, img: &RgbaImage) -> bool {
        (img.width(), img.height()) == self.composite_size()
    }

    /// Mean hue of the badge interior's saturated pixels, and how many
    /// there were.
    fn badge_hue(&self, img: &RgbaImage) -> (f32, u32) {
        let (cx, cy, r) = self.badge;
        let (mut sx, mut sy, mut n) = (0f32, 0f32, 0u32);
        for y in cy.saturating_sub(r)..=(cy + r).min(img.height().saturating_sub(1)) {
            for x in cx.saturating_sub(r)..=(cx + r).min(img.width().saturating_sub(1)) {
                let d = ((x as f32 - cx as f32).powi(2) + (y as f32 - cy as f32).powi(2)).sqrt();
                if d > r as f32 {
                    continue;
                }
                let [rr, g, b, _] = img.get_pixel(x, y).0;
                let (lo, hi) = (rr.min(g).min(b), rr.max(g).max(b));
                if hi < 90 || hi - lo < 60 {
                    continue; // white frame, glyph, or dark
                }
                let (rf, gf, bf) = (f32::from(rr), f32::from(g), f32::from(b));
                let (hi, lo) = (f32::from(hi), f32::from(lo));
                let h = if hi == rf { (gf - bf) / (hi - lo) } else if hi == gf { 2.0 + (bf - rf) / (hi - lo) } else { 4.0 + (rf - gf) / (hi - lo) };
                let h = (h * 60.0).rem_euclid(360.0).to_radians();
                sx += h.cos();
                sy += h.sin();
                n += 1;
            }
        }
        (sy.atan2(sx).to_degrees().rem_euclid(360.0), n)
    }

    /// The element from the badge colour: nearest hue in the table, when
    /// the badge is on screen at all.
    pub fn element(&self, img: &RgbaImage) -> Option<&'static str> {
        let (hue, n) = self.badge_hue(img);
        if n < 150 {
            return None;
        }
        // Nearest within 15 degrees: the measured spread per element is
        // within 4 degrees and the closest pair (Anemo 181, Cryo 189) is 8
        // apart. Farther than that is not a badge we know, and must not be
        // guessed.
        self.element_hues
            .iter()
            .map(|&(name, h)| {
                let d = (hue - f32::from(h)).abs();
                (d.min(360.0 - d), name)
            })
            .filter(|(d, _)| *d <= 15.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, name)| name)
    }

    /// Which tab is open: the element badge must be present and exactly one
    /// tab label must glow (≥500 near-white pixels in its band; inactive
    /// labels have none, the active one 1600–2800 on the fixtures).
    pub fn active_tab(&self, composite: &RgbaImage) -> Option<Tab> {
        if self.badge_hue(composite).1 < 150 {
            return None;
        }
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
        let (x0, x1) = self.tab_x_range;
        let mut lit = self.tabs.iter().filter(|(_, y)| bright(x0, y.saturating_sub(25), x1, y + 25) >= 500);
        match (lit.next(), lit.next()) {
            (Some((tab, _)), None) => Some(*tab),
            _ => None,
        }
    }

    /// Signature of the header's character-name crop (the live frame, not
    /// the composite) for noticing a character switch: text-coloured pixel
    /// counts per 4 px column. A sparkle touches one or two columns; a
    /// different name changes dozens. Compare with [`same_header`].
    pub fn header_name_print(&self, crop: &RgbaImage) -> Vec<i64> {
        let cols = (crop.width() / 4).max(1) as usize;
        let mut out = vec![0i64; cols];
        for (x, _, p) in crop.enumerate_pixels() {
            let [r, g, b, _] = p.0;
            let (lo, hi) = (r.min(g).min(b), r.max(g).max(b));
            if lo > 120 && hi - lo < 90 {
                out[((x / 4) as usize).min(cols - 1)] += 1;
            }
        }
        out
    }

    /// Whether the tab's own content has finished appearing: the Attributes
    /// column shows a name, the Talents column shows three level lines, the
    /// Constellation nodes show their white glyphs. A frame caught
    /// mid-transition reads as empty text and would only pollute the samples.
    pub fn settled(&self, tab: Tab, img: &RgbaImage) -> bool {
        let white_in = |r: Rect| -> u32 {
            let mut n = 0u32;
            for y in r.y..(r.y + r.h).min(img.height()) {
                for x in r.x..(r.x + r.w).min(img.width()) {
                    let [rr, g, b, _] = img.get_pixel(x, y).0;
                    if rr.min(g).min(b) > 200 {
                        n += 1;
                    }
                }
            }
            n
        };
        match tab {
            Tab::Attributes => white_in(self.name.rect) >= 150,
            // Ember flecks on a Pyro scene make edges too; a level line
            // also has a run of white (or boost-cyan) text pixels.
            Tab::Talents => {
                let texty = |r: Rect| -> u32 {
                    let mut n = 0u32;
                    for y in r.y..(r.y + r.h).min(img.height()) {
                        for x in r.x..(r.x + r.w).min(img.width()) {
                            let [rr, g, b, _] = img.get_pixel(x, y).0;
                            let (lo, hi) = (rr.min(g).min(b), rr.max(g).max(b));
                            if (lo > 150 && hi - lo < 60) || (rr < 120 && g > 200 && b > 200) {
                                n += 1;
                            }
                        }
                    }
                    n
                };
                self.talent_candidates(img).iter().filter(|c| texty(c.rect) >= 20).count() >= 3
            }
            Tab::Constellation => {
                self.nodes.iter().map(|&(cx, cy)| white_in(Rect::new(cx.saturating_sub(10), cy.saturating_sub(10), 20, 20))).sum::<u32>() >= 120
            }
        }
    }

    /// Rows in the talent search window that could be a `Lv. N` line. Text
    /// is found by its edges — a text row alternates ink and gaps many
    /// times per line, while the scene behind it (a bright Cryo sky, a
    /// warm Pyro haze) is smooth — so no colour rule is needed. A level is
    /// short and right-aligned; a row with edges near the window's left
    /// side is a name and is not a candidate. Candidates for the reader to
    /// confirm, top to bottom.
    fn talent_bands(&self, img: &RgbaImage) -> Vec<(u32, u32)> {
        // Thresholds from the labeled corpus (29 Talents screens): level
        // rows show 3-13 edges at |Δluma|>30 and none in the window's left
        // 40 px; name rows ~26 edges with 10-17 on the left; scene rows
        // mostly 0, up to ~10, with at most ~4 on the left.
        let s = self.talent_search;
        let short_from = s.x + 40;
        let luma = |x: u32, y: u32| -> i32 {
            let [r, g, b, _] = img.get_pixel(x, y).0;
            (i32::from(r) * 299 + i32::from(g) * 587 + i32::from(b) * 114) / 1000
        };
        let row = |y: u32| -> (u32, u32) {
            // (edges in the window, of which left of `short_from`)
            let (mut n, mut left) = (0u32, 0u32);
            for x in (s.x + 1)..(s.x + s.w).min(img.width()) {
                if (luma(x, y) - luma(x - 1, y)).abs() > 30 {
                    n += 1;
                    if x < short_from {
                        left += 1;
                    }
                }
            }
            (n, left)
        };
        let mut bands: Vec<(u32, u32)> = Vec::new();
        let mut start: Option<u32> = None;
        let mut long_rows = 0u32;
        let mut gap = 0u32;
        for y in s.y..=(s.y + s.h).min(img.height()) {
            let (n, left) = if y < s.y + s.h && y < img.height() { row(y) } else { (0, 0) };
            let ink = n >= 4;
            match (start, ink) {
                (None, true) => {
                    start = Some(y);
                    long_rows = u32::from(left > 5);
                    gap = 0;
                }
                (Some(_), true) => {
                    long_rows += u32::from(left > 5);
                    gap = 0;
                }
                (Some(y0), false) => {
                    // A thin glyph row can drop below the edge count; bridge
                    // gaps of up to two rows before closing the band.
                    gap += 1;
                    if gap <= 2 && y + 1 < s.y + s.h {
                        continue;
                    }
                    let h = y - y0 - gap;
                    if (6..=26).contains(&h) && long_rows <= 2 {
                        bands.push((y0, y0 + h));
                    }
                    start = None;
                }
                _ => {}
            }
        }
        bands
    }

    /// Candidate `Lv. N` boxes, top to bottom, each the nominal box width
    /// around a candidate band.
    pub fn talent_candidates(&self, img: &RgbaImage) -> Vec<Region> {
        let nominal = self.talents[0];
        self.talent_bands(img)
            .into_iter()
            .map(|(y0, y1)| Region { rect: Rect::new(nominal.rect.x, y0.saturating_sub(6), nominal.rect.w, (y1 - y0) + 12), ..nominal })
            .collect()
    }

    /// The first three candidates, or the nominal boxes when there are
    /// fewer — the reader confirms which candidates are levels.
    pub fn talent_boxes(&self, img: &RgbaImage) -> [Region; 3] {
        let c = self.talent_candidates(img);
        if c.len() < 3 {
            return self.talents;
        }
        [c[0], c[1], c[2]]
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

/// A trained line model. Models are downloaded on demand instead of being
/// compiled into the binary, so a user only stores the games they scan —
/// with a hundred profiles, bundling would ship ninety-nine unused models.
/// Every field is `&'static`, so a profile stays usable as a `static`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelSpec {
    /// Stable id: the catalogue key and the install/remove handle.
    pub id: &'static str,
    /// Revision of the trained weights. A retrain ships a new revision
    /// without an app release.
    pub revision: u32,
    /// File names inside the models directory.
    pub onnx: &'static str,
    pub charset: &'static str,
    /// SHA-256 of the ONNX file, verified after every download.
    pub sha256: &'static str,
    /// Size of the ONNX file, so the UI can show it before downloading.
    pub bytes: u64,
}

impl ModelSpec {
    pub fn onnx_path(&self, dir: &Path) -> PathBuf {
        dir.join(self.onnx)
    }

    pub fn charset_path(&self, dir: &Path) -> PathBuf {
        dir.join(self.charset)
    }

    /// Both files present. Content is verified when the model is installed,
    /// and again by the recognizer when it fails to load.
    pub fn is_installed(&self, dir: &Path) -> bool {
        self.onnx_path(dir).is_file() && self.charset_path(dir).is_file()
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
    /// Whether a Bag sample shows an item detail panel at all (this game's
    /// star row and body colours) — colour knowledge stays out of the engine.
    pub is_item: fn(&Regions, &RgbaImage) -> bool,
    pub weapon_regions: WeaponRegions,
    pub character: CharacterScreen,
    /// The trained line model, installed on demand rather than compiled in.
    pub model: ModelSpec,
    pub parse: ParseFn,
    pub parse_weapon: WeaponParseFn,
    pub read_character: CharacterReadFn,
    /// Which parser a panel belongs to, from its second header line.
    pub kind_of: fn(&str) -> Option<Kind>,
    /// Rarity by GOOD key — weapon/character entries carry no rarity field.
    pub weapon_rarity: fn(&str) -> Option<u8>,
    pub character_rarity: fn(&str) -> Option<u8>,
}
