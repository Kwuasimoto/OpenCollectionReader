//! Line-reading neural recognizer: a small CNN + CTC model trained on one
//! game's font, run in-process by `tract`. Reads a whole region as a
//! sequence, so touching letters never need to be cut apart.
//!
//! Preprocessing here must match `training/dataset.py` exactly.

use crate::layout::{Ground, Region};
use crate::ocr::{OcrError, TextRecognizer};
use crate::profile::GameProfile;
use image::{GrayImage, RgbaImage, imageops};
use std::sync::Arc;
use tract_onnx::prelude::*;

/// Model input: one grayscale line, `INPUT_H` tall, padded to `INPUT_W` wide.
pub const INPUT_H: u32 = 32;
pub const INPUT_W: u32 = 512;

pub struct CrnnRecognizer {
    plan: Arc<TypedRunnableModel>,
    /// Index 0 is the CTC blank; `charset[i - 1]` is class `i`.
    charset: Vec<char>,
}

impl CrnnRecognizer {
    pub fn from_profile(profile: &GameProfile) -> Result<Self, OcrError> {
        if profile.model.is_empty() {
            return Err(OcrError::ModelUnavailable(profile.name));
        }
        Self::new(profile.model, profile.charset)
    }

    pub fn new(model: &[u8], charset: &str) -> Result<Self, OcrError> {
        let bad = |e: TractError| OcrError::BadModel(e.to_string());
        let plan = tract_onnx::onnx()
            .model_for_read(&mut std::io::Cursor::new(model))
            .map_err(bad)?
            .with_input_fact(
                0,
                InferenceFact::dt_shape(f32::datum_type(), tvec!(1, 1, INPUT_H as usize, INPUT_W as usize)),
            )
            .map_err(bad)?
            .into_optimized()
            .map_err(bad)?
            .into_runnable()
            .map_err(bad)?;
        let charset: Vec<char> = charset.lines().filter_map(|l| l.chars().next()).collect();
        if charset.is_empty() {
            return Err(OcrError::BadModel("empty charset".into()));
        }
        Ok(Self { plan, charset })
    }

}

/// Greedy CTC decode of `[T, C]` log-probabilities: best class per step,
/// collapse repeats, drop blanks (class 0).
pub fn decode(logits: &[f32], classes: usize, charset: &[char]) -> String {
    let mut out = String::new();
    let mut prev = 0usize;
    for step in logits.chunks_exact(classes) {
        let (best, _) = step.iter().enumerate().fold((0, f32::NEG_INFINITY), |acc, (i, &v)| {
            if v > acc.1 { (i, v) } else { acc }
        });
        if best != 0 && best != prev {
            if let Some(&ch) = charset.get(best - 1) {
                out.push(ch);
            }
        }
        prev = best;
    }
    out
}

/// Grayscale, text dark on light, `INPUT_H` tall, padded to `INPUT_W`.
/// Returns the image and the width the text actually occupies.
pub fn prepare(region: Region, crop: &RgbaImage) -> (GrayImage, u32) {
    let mut gray = imageops::grayscale(crop);
    if matches!(region.ground, Ground::Header | Ground::Badge) {
        for p in gray.pixels_mut() {
            p.0[0] = 255 - p.0[0];
        }
    }
    let scale = INPUT_H as f32 / gray.height() as f32;
    let width = ((gray.width() as f32 * scale).round() as u32).clamp(1, INPUT_W);
    let resized = imageops::resize(&gray, width, INPUT_H, imageops::FilterType::Triangle);
    let background = *resized.get_pixel(0, 0);
    let mut out = GrayImage::from_pixel(INPUT_W, INPUT_H, background);
    imageops::overlay(&mut out, &resized, 0, 0);
    (out, width)
}

impl TextRecognizer for CrnnRecognizer {
    fn recognize(&self, region: Region, crop: &RgbaImage) -> Result<String, OcrError> {
        let (img, _) = prepare(region, crop);
        let data: Vec<f32> = img.pixels().map(|p| (f32::from(p.0[0]) / 255.0 - 0.5) / 0.5).collect();
        let input = tract_ndarray::Array4::from_shape_vec((1, 1, INPUT_H as usize, INPUT_W as usize), data)
            .map_err(|e| OcrError::Recognize(e.to_string()))?;
        let result = self
            .plan
            .run(tvec!(Tensor::from(input).into()))
            .map_err(|e| OcrError::Recognize(e.to_string()))?;
        // Expected shape [1, T, C].
        let view = result[0]
            .to_plain_array_view::<f32>()
            .map_err(|e| OcrError::Recognize(e.to_string()))?;
        let classes = *view.shape().last().unwrap_or(&1);
        let flat: Vec<f32> = view.iter().copied().collect();
        Ok(decode(&flat, classes, &self.charset))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Font, Rect};
    use image::Rgba;

    #[test]
    fn prepare_normalizes_height_and_pads_width() {
        let region = Region { rect: Rect::new(0, 0, 100, 50), ground: Ground::Body, font: Font::Body };
        let crop = RgbaImage::from_pixel(100, 50, Rgba([236, 229, 216, 255]));
        let (img, width) = prepare(region, &crop);
        assert_eq!((img.width(), img.height()), (INPUT_W, INPUT_H));
        assert_eq!(width, 64);
        assert_eq!(img.get_pixel(0, 0).0[0], img.get_pixel(INPUT_W - 1, INPUT_H - 1).0[0]);
    }

    #[test]
    fn prepare_inverts_header_crops() {
        let region = Region { rect: Rect::new(0, 0, 10, 10), ground: Ground::Header, font: Font::Slot };
        let crop = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 255]));
        let (img, _) = prepare(region, &crop);
        assert_eq!(img.get_pixel(0, 0).0[0], 255);
    }

    #[test]
    fn greedy_decode_collapses_repeats_and_blanks() {
        // charset: a b; classes: 0=blank 1=a 2=b
        let charset = ['a', 'b'];
        let steps = [
            [0.1, 0.9, 0.0], // a
            [0.1, 0.9, 0.0], // a (repeat)
            [0.9, 0.0, 0.1], // blank
            [0.1, 0.9, 0.0], // a again
            [0.0, 0.1, 0.9], // b
        ];
        let flat: Vec<f32> = steps.iter().flatten().copied().collect();
        assert_eq!(decode(&flat, 3, &charset), "aab");
    }
}
