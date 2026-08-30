//! Reading the panel: which regions to read, in what order, and with which
//! engine. The engine is a [`TextRecognizer`] chosen from the game profile.

use crate::layout::{Ground, Region};
use crate::profile::{GameProfile, Regions};
use image::{Rgba, RgbaImage, imageops};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("no recognizer available for {0}: the model has not been trained and no fallback engine is compiled in")]
    ModelUnavailable(&'static str),
    #[error("line model failed to load: {0}")]
    BadModel(String),
    #[error("Windows OCR engine unavailable (is an English language pack installed?): {0}")]
    EngineUnavailable(String),
    #[error("OCR failed: {0}")]
    Recognize(String),
    #[error("panel image is {got_w}x{got_h}, expected {want_w}x{want_h}")]
    WrongPanelSize {
        got_w: u32,
        got_h: u32,
        want_w: u32,
        want_h: u32,
    },
}

/// One region's text plus how sure the engine is about its least certain
/// character (1.0 for engines that do not report confidence).
#[derive(Debug, Clone, PartialEq)]
pub struct Recognized {
    pub text: String,
    pub confidence: f32,
}

/// Below this, a region's text is not trusted. Whether that rejects the
/// panel is the parser's call — it knows which regions it actually uses.
pub const MIN_CONFIDENCE: f32 = 0.5;

/// Per-region confidence, parallel to the fields of [`PanelText`]: the
/// lowest per-character probability the engine reported for that region.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Confidence {
    pub name: f32,
    pub slot: f32,
    pub main_label: f32,
    pub main_value: f32,
    pub level: f32,
    pub rows: Vec<f32>,
    pub equipped: f32,
}

impl Default for Confidence {
    fn default() -> Self {
        Self { name: 1.0, slot: 1.0, main_label: 1.0, main_value: 1.0, level: 1.0, rows: Vec::new(), equipped: 1.0 }
    }
}

pub trait TextRecognizer {
    /// Text in one region, given its raw crop. Lines joined by a space.
    fn recognize(&self, region: Region, crop: &RgbaImage) -> Result<String, OcrError> {
        self.recognize_with_confidence(region, crop).map(|r| r.text)
    }

    /// Like [`recognize`](Self::recognize), with the engine's confidence.
    fn recognize_with_confidence(&self, region: Region, crop: &RgbaImage) -> Result<Recognized, OcrError>;
}

/// The recognizer the profile asks for: the game's line model when it has
/// been trained, otherwise Windows OCR when that engine is compiled in.
/// `Sync` because the panel readers fan regions out across threads.
pub fn build_recognizer(profile: &GameProfile) -> Result<Box<dyn TextRecognizer + Send + Sync>, OcrError> {
    #[cfg(feature = "crnn")]
    if !profile.model.is_empty() {
        return Ok(Box::new(crate::crnn::CrnnRecognizer::from_profile(profile)?));
    }
    #[cfg(feature = "windows-ocr")]
    {
        log::warn!("{}: no trained line model; falling back to Windows OCR", profile.name);
        return Ok(Box::new(WindowsOcr::new()?));
    }
    #[allow(unreachable_code)]
    Err(OcrError::ModelUnavailable(profile.name))
}

/// Raw strings from each panel region, trimmed, before any parsing.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PanelText {
    pub name: String,
    pub slot: String,
    pub main_label: String,
    pub main_value: String,
    pub level: String,
    /// Body rows top to bottom: substats, then the set name, then bonus text.
    pub rows: Vec<String>,
    /// `""` when the "Equipped:" strip is absent.
    pub equipped: String,
    pub confidence: Confidence,
}

impl Default for PanelText {
    fn default() -> Self {
        Self {
            name: String::new(),
            slot: String::new(),
            main_label: String::new(),
            main_value: String::new(),
            level: String::new(),
            rows: Vec::new(),
            equipped: String::new(),
            confidence: Confidence::default(),
        }
    }
}

/// Per-region confidence for a weapon panel, parallel to [`WeaponText`].
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponConfidence {
    pub name: f32,
    pub kind: f32,
    pub secondary_label: f32,
    pub secondary_value: f32,
    pub base_atk: f32,
    pub level: f32,
    pub refinement: f32,
    pub equipped: f32,
}

impl WeaponConfidence {
    pub fn uniform(c: f32) -> Self {
        Self { name: c, kind: c, secondary_label: c, secondary_value: c, base_atk: c, level: c, refinement: c, equipped: c }
    }
}

/// Raw strings from each weapon panel region, trimmed, before any parsing.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeaponText {
    pub name: String,
    pub kind: String,
    pub secondary_label: String,
    pub secondary_value: String,
    pub base_atk: String,
    pub level: String,
    pub refinement: String,
    pub equipped: String,
    pub confidence: WeaponConfidence,
}

/// Collects one fanned-out line read; a panicked reader thread is an
/// error on that panel, not a crash.
fn join_read<T>(handle: std::thread::ScopedJoinHandle<'_, Result<T, OcrError>>) -> Result<T, OcrError> {
    handle.join().unwrap_or_else(|_| Err(OcrError::Recognize("line reader panicked".into())))
}

pub fn read_weapon_panel(
    ocr: &(dyn TextRecognizer + Sync),
    profile: &GameProfile,
    panel: &RgbaImage,
) -> Result<WeaponText, OcrError> {
    let (got_w, got_h) = (panel.width(), panel.height());
    let (want_w, want_h) = (profile.panel.w, profile.panel.h);
    if (got_w, got_h) != (want_w, want_h) {
        return Err(OcrError::WrongPanelSize { got_w, got_h, want_w, want_h });
    }
    let w = &profile.weapon_regions;
    let read = |region: Region| -> Result<(String, f32), OcrError> {
        let r = ocr.recognize_with_confidence(region, &crop(panel, region))?;
        Ok((r.text.trim().to_string(), r.confidence))
    };
    let read = &read;
    let equipped_region = has_equipped_strip(&profile.regions, panel).then_some(w.equipped);
    // Every region is an independent model pass; fan them out so the panel
    // costs about one pass of wall time instead of eight.
    type Line = (String, f32);
    #[allow(clippy::type_complexity)]
    let (name, kind, secondary, secondary_value, base_atk, level, refinement, equipped): (
        Line, Line, Line, Line, Line, Line, Line, Line,
    ) = std::thread::scope(|scope| -> Result<_, OcrError> {
        let name = scope.spawn(move || read(w.name));
        let kind = scope.spawn(move || read(w.kind));
        let secondary = scope.spawn(move || read(w.secondary_label));
        let secondary_value = scope.spawn(move || read(w.secondary_value));
        let base_atk = scope.spawn(move || read(w.base_atk_value));
        let level = scope.spawn(move || read(w.level));
        let refinement = scope.spawn(move || read(w.refinement));
        let equipped = equipped_region.map(|r| scope.spawn(move || read(r)));
        Ok((
            join_read(name)?,
            join_read(kind)?,
            join_read(secondary)?,
            join_read(secondary_value)?,
            join_read(base_atk)?,
            join_read(level)?,
            join_read(refinement)?,
            equipped.map(join_read).transpose()?.unwrap_or((String::new(), 1.0)),
        ))
    })?;
    let (name, name_c) = name;
    let (kind, kind_c) = kind;
    let (secondary_label, secondary_label_c) = secondary;
    let (secondary_value, secondary_value_c) = secondary_value;
    let (base_atk, base_atk_c) = base_atk;
    let (level, level_c) = level;
    let (refinement, refinement_c) = refinement;
    let (equipped, equipped_c) = equipped;
    Ok(WeaponText {
        name,
        kind,
        secondary_label,
        secondary_value,
        base_atk,
        level,
        refinement,
        equipped,
        confidence: WeaponConfidence {
            name: name_c,
            kind: kind_c,
            secondary_label: secondary_label_c,
            secondary_value: secondary_value_c,
            base_atk: base_atk_c,
            level: level_c,
            refinement: refinement_c,
            equipped: equipped_c,
        },
    })
}

/// Per-region confidence for a character screen, parallel to [`CharacterText`].
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterConfidence {
    pub name: f32,
    pub level: f32,
    pub talents: [f32; 3],
}

impl CharacterConfidence {
    pub fn uniform(c: f32) -> Self {
        Self { name: c, level: c, talents: [c; 3] }
    }
}

/// Raw strings from a character screen composite. Only the open tab's
/// regions are read; the rest stay empty with confidence 1.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CharacterText {
    pub name: String,
    pub level: String,
    pub talents: [String; 3],
    /// The boxes the three talent levels were read from (candidates the
    /// model confirmed as `Lv. N`); the boost colour is judged inside them.
    pub talent_boxes: [crate::layout::Rect; 3],
    pub confidence: CharacterConfidence,
}

/// Whether a line reads like `Lv. N`: a short non-digit prefix and one or
/// two digits at the end, nothing else.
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

pub fn read_character_screen(
    ocr: &(dyn TextRecognizer + Sync),
    profile: &GameProfile,
    tab: crate::profile::Tab,
    composite: &RgbaImage,
) -> Result<CharacterText, OcrError> {
    use crate::profile::Tab;
    let s = &profile.character;
    let (got_w, got_h) = (composite.width(), composite.height());
    let (want_w, want_h) = s.composite_size();
    if (got_w, got_h) != (want_w, want_h) {
        return Err(OcrError::WrongPanelSize { got_w, got_h, want_w, want_h });
    }
    let read = |region: Region| -> Result<(String, f32), OcrError> {
        let r = ocr.recognize_with_confidence(region, &crop(composite, region))?;
        Ok((r.text.trim().to_string(), r.confidence))
    };
    let read = &read;
    let (name, name_c) = if tab == Tab::Attributes { read(s.name)? } else { (String::new(), 1.0) };
    let (level, level_c) = if tab == Tab::Attributes { read(s.level)? } else { (String::new(), 1.0) };
    let mut talents: [String; 3] = Default::default();
    let mut talents_c = [1.0f32; 3];
    let mut talent_boxes = s.talents.map(|r| r.rect);
    if tab == Tab::Talents {
        // Read every candidate concurrently, then keep the first three,
        // top to bottom, that read like a level (names and passives never
        // do) — the combat talents.
        let candidates: Vec<Region> = s.talent_candidates(composite).into_iter().take(12).collect();
        let reads: Vec<(String, f32)> = std::thread::scope(|scope| {
            let handles: Vec<_> = candidates.iter().map(|&r| scope.spawn(move || read(r))).collect();
            handles.into_iter().map(join_read).collect::<Result<_, OcrError>>()
        })?;
        let mut found = 0;
        for (candidate, (t, c)) in candidates.iter().zip(reads) {
            if looks_like_level(&t) {
                talents[found] = t;
                talents_c[found] = c;
                talent_boxes[found] = candidate.rect;
                found += 1;
                if found == 3 {
                    break;
                }
            }
        }
        for i in found..3 {
            talents_c[i] = 0.0; // nothing read: let the parser gate it
        }
    }
    Ok(CharacterText {
        name,
        level,
        talents,
        talent_boxes,
        confidence: CharacterConfidence { name: name_c, level: level_c, talents: talents_c },
    })
}

pub fn crop(panel: &RgbaImage, region: Region) -> RgbaImage {
    let r = region.rect;
    imageops::crop_imm(panel, r.x, r.y, r.w, r.h).to_image()
}

/// The "Equipped: <name>" strip at the bottom is a warm yellow band; without
/// it the description's cream (or the empty area's grey) shows there.
pub fn has_equipped_strip(regions: &Regions, panel: &RgbaImage) -> bool {
    let (x, y) = regions.equipped_anchor;
    if x >= panel.width() || y >= panel.height() {
        return false;
    }
    let [r, g, b, _] = panel.get_pixel(x, y).0;
    r >= 240 && g >= 215 && b <= 205 && g > b.saturating_add(25)
}

pub fn read_panel(
    ocr: &(dyn TextRecognizer + Sync),
    profile: &GameProfile,
    panel: &RgbaImage,
) -> Result<PanelText, OcrError> {
    let (got_w, got_h) = (panel.width(), panel.height());
    let (want_w, want_h) = (profile.panel.w, profile.panel.h);
    if (got_w, got_h) != (want_w, want_h) {
        return Err(OcrError::WrongPanelSize { got_w, got_h, want_w, want_h });
    }
    let regions = &profile.regions;
    let read = |region: Region| -> Result<(String, f32), OcrError> {
        let r = ocr.recognize_with_confidence(region, &crop(panel, region))?;
        Ok((r.text.trim().to_string(), r.confidence))
    };
    let read = &read;
    let equipped_region = has_equipped_strip(regions, panel).then_some(regions.equipped);
    // ~15 independent model passes; fan them out so the panel costs about
    // one pass of wall time.
    let (body, name, slot, main_label, main_value, level, equipped) =
        std::thread::scope(|scope| -> Result<_, OcrError> {
            let body: Vec<_> = (0..regions.body_rows).map(|i| scope.spawn(move || read(regions.body_row(i)))).collect();
            let name = scope.spawn(move || read(regions.name));
            let slot = scope.spawn(move || read(regions.slot));
            let main_label = scope.spawn(move || read(regions.main_label));
            let main_value = scope.spawn(move || read(regions.main_value));
            let level = scope.spawn(move || read(regions.level));
            let equipped = equipped_region.map(|r| scope.spawn(move || read(r)));
            Ok((
                body.into_iter().map(join_read).collect::<Result<Vec<_>, OcrError>>()?,
                join_read(name)?,
                join_read(slot)?,
                join_read(main_label)?,
                join_read(main_value)?,
                join_read(level)?,
                equipped.map(join_read).transpose()?.unwrap_or((String::new(), 1.0)),
            ))
        })?;
    let (mut rows, mut row_confidence) = (Vec::with_capacity(body.len()), Vec::with_capacity(body.len()));
    for (text, c) in body {
        rows.push(text);
        row_confidence.push(c);
    }
    let (name, name_c) = name;
    let (slot, slot_c) = slot;
    let (main_label, main_label_c) = main_label;
    let (main_value, main_value_c) = main_value;
    let (level, level_c) = level;
    let (equipped, equipped_c) = equipped;
    Ok(PanelText {
        name,
        slot,
        main_label,
        main_value,
        level,
        rows,
        equipped,
        confidence: Confidence {
            name: name_c,
            slot: slot_c,
            main_label: main_label_c,
            main_value: main_value_c,
            level: level_c,
            rows: row_confidence,
            equipped: equipped_c,
        },
    })
}

pub fn luma(p: &Rgba<u8>) -> u8 {
    let [r, g, b, _] = p.0;
    (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) as u8
}

/// Pixels darker than `threshold` become black, everything else white.
pub fn binarize(img: &RgbaImage, threshold: u8) -> RgbaImage {
    let mut out = RgbaImage::from_pixel(img.width(), img.height(), WHITE);
    for (x, y, p) in img.enumerate_pixels() {
        if luma(p) < threshold {
            out.put_pixel(x, y, BLACK);
        }
    }
    out
}

/// OCR engines miss text touching the edge; give it a white margin.
pub fn pad(img: &RgbaImage, px: u32) -> RgbaImage {
    let mut out = RgbaImage::from_pixel(img.width() + 2 * px, img.height() + 2 * px, WHITE);
    imageops::overlay(&mut out, img, i64::from(px), i64::from(px));
    out
}

const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

/// `Windows.Media.Ocr`, built into Windows 10/11. Reads 13% of the corpus
/// (it drops short tokens such as "HP"); kept as the harness baseline and
/// the fallback until a game's line model is trained.
#[cfg(feature = "windows-ocr")]
pub struct WindowsOcr {
    engine: windows::Media::Ocr::OcrEngine,
}

#[cfg(feature = "windows-ocr")]
impl WindowsOcr {
    pub fn new() -> Result<Self, OcrError> {
        let engine = windows::Media::Ocr::OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| OcrError::EngineUnavailable(e.message()))?;
        Ok(Self { engine })
    }

    /// What this engine wants: dark text on white with a margin.
    fn preprocess(crop: &RgbaImage, ground: Ground) -> RgbaImage {
        const PAD: u32 = 24;
        const BODY_THRESHOLD: u8 = 160;
        let img = match ground {
            Ground::Header | Ground::Badge | Ground::Scene => crop.clone(),
            Ground::Body => binarize(crop, BODY_THRESHOLD),
        };
        pad(&img, PAD)
    }
}

#[cfg(feature = "windows-ocr")]
impl TextRecognizer for WindowsOcr {
    fn recognize_with_confidence(&self, region: Region, crop: &RgbaImage) -> Result<Recognized, OcrError> {
        self.recognize(region, crop).map(|text| Recognized { text, confidence: 1.0 })
    }

    fn recognize(&self, region: Region, crop: &RgbaImage) -> Result<String, OcrError> {
        use windows::{
            Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
            Security::Cryptography::CryptographicBuffer,
        };
        let img = Self::preprocess(crop, region.ground);
        let recognize = || -> windows::core::Result<String> {
            let (w, h) = (img.width(), img.height());
            let mut bgra = img.as_raw().clone();
            for px in bgra.chunks_exact_mut(4) {
                px.swap(0, 2);
            }
            let buffer = CryptographicBuffer::CreateFromByteArray(&bgra)?;
            let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
                &buffer,
                BitmapPixelFormat::Bgra8,
                w as i32,
                h as i32,
                BitmapAlphaMode::Ignore,
            )?;
            let result = self.engine.RecognizeAsync(&bitmap)?.join()?;
            let mut lines = Vec::new();
            for line in result.Lines()? {
                lines.push(line.Text()?.to_string());
            }
            Ok(lines.join(" "))
        };
        recognize().map_err(|e| OcrError::Recognize(e.message()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::GENSHIN;

    #[test]
    fn binarize_maps_dark_to_black_and_light_to_white() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([236, 230, 218, 255])); // cream
        img.put_pixel(1, 0, Rgba([74, 74, 74, 255])); // body text grey
        let out = binarize(&img, 160);
        assert_eq!(*out.get_pixel(0, 0), WHITE);
        assert_eq!(*out.get_pixel(1, 0), BLACK);
    }

    #[test]
    fn pad_adds_white_margin() {
        let img = RgbaImage::from_pixel(3, 2, BLACK);
        let out = pad(&img, 4);
        assert_eq!((out.width(), out.height()), (11, 10));
        assert_eq!(*out.get_pixel(0, 0), WHITE);
        assert_eq!(*out.get_pixel(4, 4), BLACK);
        assert_eq!(*out.get_pixel(6, 5), BLACK);
        assert_eq!(*out.get_pixel(7, 6), WHITE);
    }

    /// Reports the region it was handed, so routing can be checked without
    /// a real engine.
    struct RegionEcho;
    impl TextRecognizer for RegionEcho {
        fn recognize_with_confidence(&self, region: Region, crop: &RgbaImage) -> Result<Recognized, OcrError> {
            assert_eq!((crop.width(), crop.height()), (region.rect.w, region.rect.h));
            // The level region is the "least confident" so the plumbing is visible.
            let confidence = if region.rect == GENSHIN.regions.level.rect { 0.3 } else { 0.9 };
            Ok(Recognized { text: format!(" {},{} ", region.rect.x, region.rect.y), confidence })
        }
    }

    fn at(r: Region) -> String {
        format!("{},{}", r.rect.x, r.rect.y)
    }

    #[test]
    fn read_panel_routes_every_region_and_trims() {
        let regions = &GENSHIN.regions;
        let panel = RgbaImage::from_pixel(GENSHIN.panel.w, GENSHIN.panel.h, WHITE);
        let text = read_panel(&RegionEcho, &GENSHIN, &panel).unwrap();
        assert_eq!(text.name, at(regions.name));
        assert_eq!(text.slot, at(regions.slot));
        assert_eq!(text.main_label, at(regions.main_label));
        assert_eq!(text.main_value, at(regions.main_value));
        assert_eq!(text.level, at(regions.level));
        assert_eq!(text.rows.len(), regions.body_rows);
        assert_eq!(text.rows[0], at(regions.body_row(0)));
        assert_eq!(text.rows[6], at(regions.body_row(6)));
        assert_eq!(text.equipped, "", "white panel has no equipped strip");
        assert_eq!(text.confidence.level, 0.3);
        assert_eq!(text.confidence.slot, 0.9);
        assert_eq!(text.confidence.rows.len(), regions.body_rows);
        assert_eq!(text.confidence.equipped, 1.0, "absent strip is not a confidence problem");
    }

    #[test]
    fn equipped_strip_is_read_when_present() {
        let regions = &GENSHIN.regions;
        let mut panel = RgbaImage::from_pixel(GENSHIN.panel.w, GENSHIN.panel.h, WHITE);
        let (x, y) = regions.equipped_anchor;
        panel.put_pixel(x, y, Rgba([255, 231, 187, 255]));
        assert!(has_equipped_strip(regions, &panel));
        let text = read_panel(&RegionEcho, &GENSHIN, &panel).unwrap();
        assert_eq!(text.equipped, at(regions.equipped));
        panel.put_pixel(x, y, Rgba([236, 229, 216, 255]));
        assert!(!has_equipped_strip(regions, &panel), "cream is not the strip");
    }

    #[test]
    fn read_panel_rejects_wrong_size() {
        let panel = RgbaImage::from_pixel(10, 10, WHITE);
        assert!(matches!(
            read_panel(&RegionEcho, &GENSHIN, &panel),
            Err(OcrError::WrongPanelSize { got_w: 10, got_h: 10, .. })
        ));
    }

    #[test]
    fn body_rows_step_by_pitch() {
        let regions = &GENSHIN.regions;
        assert_eq!(regions.body_row(0).rect.y, 356);
        assert_eq!(regions.body_row(4).rect.y, 511);
        assert_eq!(regions.body_row(1).rect.x, regions.body_row.rect.x);
    }
}
