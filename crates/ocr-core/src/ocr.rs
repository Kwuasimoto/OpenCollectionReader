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

pub trait TextRecognizer {
    /// Text in one region, given its raw crop. Lines joined by a space.
    fn recognize(&self, region: Region, crop: &RgbaImage) -> Result<String, OcrError>;
}

/// The recognizer the profile asks for: the game's line model when it has
/// been trained, otherwise Windows OCR when that engine is compiled in.
pub fn build_recognizer(profile: &GameProfile) -> Result<Box<dyn TextRecognizer + Send>, OcrError> {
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
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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

pub fn read_panel(ocr: &dyn TextRecognizer, profile: &GameProfile, panel: &RgbaImage) -> Result<PanelText, OcrError> {
    let (got_w, got_h) = (panel.width(), panel.height());
    let (want_w, want_h) = (profile.panel.w, profile.panel.h);
    if (got_w, got_h) != (want_w, want_h) {
        return Err(OcrError::WrongPanelSize { got_w, got_h, want_w, want_h });
    }
    let regions = &profile.regions;
    let read = |region: Region| -> Result<String, OcrError> {
        ocr.recognize(region, &crop(panel, region)).map(|s| s.trim().to_string())
    };
    let mut rows = Vec::with_capacity(regions.body_rows);
    for i in 0..regions.body_rows {
        rows.push(read(regions.body_row(i))?);
    }
    let equipped = if has_equipped_strip(regions, panel) { read(regions.equipped)? } else { String::new() };
    Ok(PanelText {
        name: read(regions.name)?,
        slot: read(regions.slot)?,
        main_label: read(regions.main_label)?,
        main_value: read(regions.main_value)?,
        level: read(regions.level)?,
        rows,
        equipped,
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
            Ground::Header | Ground::Badge => crop.clone(),
            Ground::Body => binarize(crop, BODY_THRESHOLD),
        };
        pad(&img, PAD)
    }
}

#[cfg(feature = "windows-ocr")]
impl TextRecognizer for WindowsOcr {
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
        fn recognize(&self, region: Region, crop: &RgbaImage) -> Result<String, OcrError> {
            assert_eq!((crop.width(), crop.height()), (region.rect.w, region.rect.h));
            Ok(format!(" {},{} ", region.rect.x, region.rect.y))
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
