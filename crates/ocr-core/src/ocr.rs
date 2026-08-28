//! Per-region text recognition.
//!
//! Whole-panel OCR silently drops short lines (`HP+4.1%`) and upscaling turns
//! `%` into `0/0`; per-region OCR at 1× reads all eleven regions correctly
//! (spike, 2026-08-28). So the panel is read one [`Region`] at a time.

use crate::layout::{self, Ground, Region};
use image::{Rgba, RgbaImage, imageops};
use thiserror::Error;
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
};

const PAD: u32 = 24;
const BODY_THRESHOLD: u8 = 160;

#[derive(Debug, Error)]
pub enum OcrError {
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
    /// Text in a single preprocessed region, lines joined by a space.
    fn recognize(&self, region: &RgbaImage) -> Result<String, OcrError>;
}

/// Raw strings from each panel region, trimmed, before any parsing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PanelText {
    pub name: String,
    pub slot: String,
    pub main_label: String,
    pub main_value: String,
    pub level: String,
    pub subs: [String; 4],
    pub set: String,
    pub equipped: String,
}

pub fn read_panel(ocr: &dyn TextRecognizer, panel: &RgbaImage) -> Result<PanelText, OcrError> {
    let (got_w, got_h) = (panel.width(), panel.height());
    let (want_w, want_h) = (layout::PANEL.w, layout::PANEL.h);
    if (got_w, got_h) != (want_w, want_h) {
        return Err(OcrError::WrongPanelSize { got_w, got_h, want_w, want_h });
    }
    let read = |region: Region| -> Result<String, OcrError> {
        ocr.recognize(&preprocess(panel, region)).map(|s| s.trim().to_string())
    };
    Ok(PanelText {
        name: read(layout::NAME)?,
        slot: read(layout::SLOT)?,
        main_label: read(layout::MAIN_LABEL)?,
        main_value: read(layout::MAIN_VALUE)?,
        level: read(layout::LEVEL)?,
        subs: [
            read(layout::SUBS[0])?,
            read(layout::SUBS[1])?,
            read(layout::SUBS[2])?,
            read(layout::SUBS[3])?,
        ],
        set: read(layout::SET)?,
        equipped: read(layout::EQUIPPED)?,
    })
}

/// Crop the region out of the panel and make it engine-friendly.
pub fn preprocess(panel: &RgbaImage, region: Region) -> RgbaImage {
    let r = region.rect;
    let crop = imageops::crop_imm(panel, r.x, r.y, r.w, r.h).to_image();
    let img = match region.ground {
        Ground::Header => crop,
        Ground::Body => binarize(&crop, BODY_THRESHOLD),
    };
    pad(&img, PAD)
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

/// `Windows.Media.Ocr`, built into Windows 10/11. No models to ship.
pub struct WindowsOcr {
    engine: OcrEngine,
}

impl WindowsOcr {
    pub fn new() -> Result<Self, OcrError> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()
            .map_err(|e| OcrError::EngineUnavailable(e.message()))?;
        Ok(Self { engine })
    }
}

impl TextRecognizer for WindowsOcr {
    fn recognize(&self, region: &RgbaImage) -> Result<String, OcrError> {
        let recognize = || -> windows::core::Result<String> {
            let (w, h) = (region.width(), region.height());
            let mut bgra = region.as_raw().clone();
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

    #[test]
    fn binarize_maps_dark_to_black_and_light_to_white() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([236, 230, 218, 255])); // cream
        img.put_pixel(1, 0, Rgba([74, 74, 74, 255])); // body text grey
        let out = binarize(&img, BODY_THRESHOLD);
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

    /// Reports the size it was handed, so routing of regions can be checked
    /// without a real engine.
    struct SizeEcho;
    impl TextRecognizer for SizeEcho {
        fn recognize(&self, region: &RgbaImage) -> Result<String, OcrError> {
            Ok(format!(" {}x{} ", region.width(), region.height()))
        }
    }

    #[test]
    fn read_panel_routes_every_region_and_trims() {
        let panel = RgbaImage::from_pixel(layout::PANEL.w, layout::PANEL.h, WHITE);
        let text = read_panel(&SizeEcho, &panel).unwrap();
        let padded = |r: Region| format!("{}x{}", r.rect.w + 2 * PAD, r.rect.h + 2 * PAD);
        assert_eq!(text.name, padded(layout::NAME));
        assert_eq!(text.slot, padded(layout::SLOT));
        assert_eq!(text.main_label, padded(layout::MAIN_LABEL));
        assert_eq!(text.main_value, padded(layout::MAIN_VALUE));
        assert_eq!(text.level, padded(layout::LEVEL));
        assert_eq!(text.subs[3], padded(layout::SUBS[3]));
        assert_eq!(text.set, padded(layout::SET));
        assert_eq!(text.equipped, padded(layout::EQUIPPED));
    }

    #[test]
    fn read_panel_rejects_wrong_size() {
        let panel = RgbaImage::from_pixel(10, 10, WHITE);
        assert!(matches!(
            read_panel(&SizeEcho, &panel),
            Err(OcrError::WrongPanelSize { got_w: 10, got_h: 10, .. })
        ));
    }
}
