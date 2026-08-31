//! Line-reading neural recognizer: a small CNN + CTC model trained on one
//! game's font, run in-process by `tract`. Reads a whole region as a
//! sequence, so touching letters never need to be cut apart.
//!
//! Preprocessing here must match `training/dataset.py` exactly.

use crate::layout::{Ground, Region};
use crate::ocr::{OcrError, Recognized, TextRecognizer};
use crate::profile::ModelSpec;
use std::path::Path;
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
    /// Loads a model installed in `dir`. A missing file is reported as
    /// [`OcrError::ModelNotInstalled`] so the UI can offer to fetch it;
    /// a corrupt one falls through to [`OcrError::BadModel`].
    pub fn from_spec(spec: &ModelSpec, dir: &Path) -> Result<Self, OcrError> {
        let missing = |path: &Path| OcrError::ModelNotInstalled {
            id: spec.id,
            path: path.display().to_string(),
        };
        let onnx = spec.onnx_path(dir);
        let charset = spec.charset_path(dir);
        let model_bytes = std::fs::read(&onnx).map_err(|_| missing(&onnx))?;
        let charset_text = std::fs::read_to_string(&charset).map_err(|_| missing(&charset))?;
        Self::new(&model_bytes, &charset_text)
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
/// collapse repeats, drop blanks (class 0). Also returns the lowest
/// probability among the emitted characters — the line's weakest link —
/// so callers can refuse to trust a guess. Empty output has confidence 1.
pub fn decode(logits: &[f32], classes: usize, charset: &[char]) -> Recognized {
    let chars = decode_chars(logits, classes, charset);
    let text: String = chars.iter().map(|(ch, _)| *ch).collect();
    Recognized { text, confidence: line_confidence(&chars) }
}

/// The parsers take digits and signs literally and snap everything else to
/// a closed vocabulary, so a line's confidence is the least certain
/// value-bearing character. Lines without any (labels, names) fall back to
/// their least certain letter; spaces never count.
pub fn line_confidence(chars: &[(char, f32)]) -> f32 {
    let is_value = |ch: char| ch.is_ascii_digit() || "+-.,%/".contains(ch);
    let min_over = |keep: &dyn Fn(char) -> bool| {
        chars.iter().filter(|(ch, _)| keep(*ch)).map(|(_, p)| *p).fold(1.0f32, f32::min)
    };
    if chars.iter().any(|(ch, _)| is_value(*ch)) {
        min_over(&is_value)
    } else {
        min_over(&|ch: char| !ch.is_whitespace())
    }
}

/// Greedy CTC decode: each emitted character with the probability of the
/// timestep that produced it.
pub fn decode_chars(logits: &[f32], classes: usize, charset: &[char]) -> Vec<(char, f32)> {
    let mut out = Vec::new();
    let mut prev = 0usize;
    for step in logits.chunks_exact(classes) {
        let (best, log_p) = step.iter().enumerate().fold((0, f32::NEG_INFINITY), |acc, (i, &v)| {
            if v > acc.1 { (i, v) } else { acc }
        });
        if best != 0 && best != prev {
            if let Some(&ch) = charset.get(best - 1) {
                out.push((ch, log_p.exp()));
            }
        }
        prev = best;
    }
    out
}

/// Text lines in a crop, as `(y0, y1)` row ranges of the grayscale image:
/// maximal runs of rows holding ink, ignoring runs under 6px. Wrapped piece
/// names put two lines in one region; each is read on its own.
pub fn text_bands(gray: &GrayImage) -> Vec<(u32, u32)> {
    let mut values: Vec<u8> = gray.pixels().map(|p| p.0[0]).collect();
    values.sort_unstable();
    let background = values[values.len() / 2];
    let ink_threshold = background.saturating_sub(60);
    let row_has_ink = |y: u32| (0..gray.width()).any(|x| gray.get_pixel(x, y).0[0] < ink_threshold);
    let mut bands = Vec::new();
    let mut start = None;
    for y in 0..=gray.height() {
        let ink = y < gray.height() && row_has_ink(y);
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

/// Grayscale, text black on white, `INPUT_H` tall, padded to `INPUT_W`.
/// Returns the image and the width the text actually occupies.
///
/// Every line reaches the model the same way regardless of what it was
/// drawn on: light-on-dark regions are inverted, the level badge is cut
/// out of its cream surround, and a per-line contrast stretch maps the
/// background (median) to white and the darkest ink (2nd percentile) to
/// black. Lines with no contrast (empty rows) come out plain white.
pub fn prepare(region: Region, crop: &RgbaImage) -> (GrayImage, u32) {
    let mut gray = match region.ground {
        Ground::Scene => scene_to_gray(crop),
        _ => imageops::grayscale(crop),
    };
    if region.ground == Ground::Badge {
        gray = badge_only(&gray);
    }
    if matches!(region.ground, Ground::Header | Ground::Badge | Ground::Scene) {
        for p in gray.pixels_mut() {
            p.0[0] = 255 - p.0[0];
        }
    }
    stretch_contrast(&mut gray);
    let scale = INPUT_H as f32 / gray.height() as f32;
    let width = ((gray.width() as f32 * scale).round() as u32).clamp(1, INPUT_W);
    let resized = imageops::resize(&gray, width, INPUT_H, imageops::FilterType::Triangle);
    let mut out = GrayImage::from_pixel(INPUT_W, INPUT_H, image::Luma([255]));
    imageops::overlay(&mut out, &resized, 0, 0);
    (out, width)
}

/// Text on a coloured scene. Luma keeps too little contrast when the scene
/// is bright and saturated (Geo gold, Dendro green), so the crop is also
/// projected onto the axis from the scene's median colour to its brightest
/// pixels, and whichever leaves fewer mid-grey pixels after inversion and
/// stretching wins. Deterministic, so training and reading agree.
fn scene_to_gray(crop: &RgbaImage) -> GrayImage {
    let luma = imageops::grayscale(crop);
    let Some(axis) = axis_projection(crop) else {
        return luma;
    };
    if blotch(&axis) < blotch(&luma) { axis } else { luma }
}

/// Fraction of mid-grey pixels once a light-on-dark gray is inverted and
/// stretched: the blotches a scene leaves around the text.
fn blotch(gray: &GrayImage) -> f32 {
    let mut g = gray.clone();
    for p in g.pixels_mut() {
        p.0[0] = 255 - p.0[0];
    }
    stretch_contrast(&mut g);
    let mid = g.pixels().filter(|p| (40..=215).contains(&p.0[0])).count();
    mid as f32 / g.pixels().len().max(1) as f32
}

/// Each pixel's position along the colour axis from the scene (median) to
/// the text (mean of the brightest 2%), 0 at the scene and 255 at the text.
fn axis_projection(crop: &RgbaImage) -> Option<GrayImage> {
    let px: Vec<[f32; 3]> = crop.pixels().map(|p| [f32::from(p.0[0]), f32::from(p.0[1]), f32::from(p.0[2])]).collect();
    if px.len() < 16 {
        return None;
    }
    let median = |c: usize| {
        let mut v: Vec<f32> = px.iter().map(|p| p[c]).collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    };
    let bg = [median(0), median(1), median(2)];
    let luma = |p: &[f32; 3]| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
    let mut by_luma: Vec<&[f32; 3]> = px.iter().collect();
    by_luma.sort_by(|a, b| luma(a).total_cmp(&luma(b)));
    let top = &by_luma[by_luma.len() - (by_luma.len() / 50).max(1)..];
    let text = [0, 1, 2].map(|c| top.iter().map(|p| p[c]).sum::<f32>() / top.len() as f32);
    let axis = [text[0] - bg[0], text[1] - bg[1], text[2] - bg[2]];
    let len = (axis[0].powi(2) + axis[1].powi(2) + axis[2].powi(2)).sqrt();
    if len < 30.0 {
        return None; // no text-coloured pixels to speak of
    }
    let mut out = GrayImage::new(crop.width(), crop.height());
    for (p, o) in px.iter().zip(out.pixels_mut()) {
        let t = ((p[0] - bg[0]) * axis[0] + (p[1] - bg[1]) * axis[1] + (p[2] - bg[2]) * axis[2]) / (len * len);
        o.0[0] = (t.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    Some(out)
}

/// The dark badge's bounding box, so the cream around it never becomes ink.
fn badge_only(gray: &GrayImage) -> GrayImage {
    let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in gray.enumerate_pixels() {
        if p.0[0] < 100 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 == u32::MAX || x1 - x0 < 8 || y1 - y0 < 8 {
        return gray.clone();
    }
    imageops::crop_imm(gray, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

/// Median → 255, 2nd percentile → 0, clamped. No-contrast lines → white.
fn stretch_contrast(gray: &mut GrayImage) {
    let mut values: Vec<u8> = gray.pixels().map(|p| p.0[0]).collect();
    values.sort_unstable();
    let background = values[values.len() / 2];
    let ink = values[values.len() / 50];
    if background.saturating_sub(ink) < 20 {
        for p in gray.pixels_mut() {
            p.0[0] = 255;
        }
        return;
    }
    let range = f32::from(background - ink);
    for p in gray.pixels_mut() {
        let v = (f32::from(p.0[0].saturating_sub(ink)) / range * 255.0).round();
        p.0[0] = v.clamp(0.0, 255.0) as u8;
    }
}

impl CrnnRecognizer {
    fn run(&self, region: Region, crop: &RgbaImage) -> Result<Recognized, OcrError> {
        let (flat, classes) = self.logits(region, crop)?;
        Ok(decode(&flat, classes, &self.charset))
    }

    /// Every character the model emits for a single-line crop with its
    /// probability — for inspecting what a low confidence came from.
    pub fn recognize_chars(&self, region: Region, crop: &RgbaImage) -> Result<Vec<(char, f32)>, OcrError> {
        let (flat, classes) = self.logits(region, crop)?;
        Ok(decode_chars(&flat, classes, &self.charset))
    }

    /// Raw `[T, C]` log-probabilities for one prepared crop, flattened.
    fn logits(&self, region: Region, crop: &RgbaImage) -> Result<(Vec<f32>, usize), OcrError> {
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
        Ok((flat, classes))
    }
}

impl TextRecognizer for CrnnRecognizer {
    fn recognize_with_confidence(&self, region: Region, crop: &RgbaImage) -> Result<Recognized, OcrError> {
        // A region holding several text lines (a wrapped name) is read one
        // line at a time; a single band is the common case.
        let gray = imageops::grayscale(crop);
        let bands = text_bands(&gray);
        if bands.len() < 2 {
            return self.run(region, crop);
        }
        let mut parts = Vec::with_capacity(bands.len());
        let mut confidence = 1.0f32;
        for (y0, y1) in bands {
            let pad = 2u32;
            let top = y0.saturating_sub(pad);
            let bottom = (y1 + pad).min(crop.height());
            let line = imageops::crop_imm(crop, 0, top, crop.width(), bottom - top).to_image();
            let read = self.run(region, &line)?;
            confidence = confidence.min(read.confidence);
            parts.push(read.text);
        }
        Ok(Recognized { text: parts.join(" "), confidence })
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
    fn confidence_follows_value_characters() {
        // A value line: the wobbly letter is ignored, the digit counts.
        let chars = [('D', 0.5), ('E', 0.99), ('F', 0.99), ('+', 0.95), ('1', 0.7), ('6', 0.99), (' ', 0.3)];
        assert!((line_confidence(&chars) - 0.7).abs() < 1e-6);
        // A label line: least certain letter, spaces excluded.
        let chars = [('H', 0.6), ('P', 0.9), (' ', 0.2)];
        assert!((line_confidence(&chars) - 0.6).abs() < 1e-6);
        assert!((line_confidence(&[]) - 1.0).abs() < 1e-6);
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
        assert_eq!(decode(&flat, 3, &charset).text, "aab");
    }

    #[test]
    fn confidence_is_the_weakest_character() {
        let charset = ['a'];
        // log-probs per step: confident 'a', blank, hesitant 'a'.
        let flat = vec![(0.05f32).ln(), (0.95f32).ln(), (0.9f32).ln(), (0.1f32).ln(), (0.45f32).ln(), (0.55f32).ln()];
        let out = decode(&flat, 2, &charset);
        assert_eq!(out.text, "aa");
        assert!((out.confidence - 0.55).abs() < 1e-5, "{}", out.confidence);
    }

    #[test]
    fn two_stacked_lines_make_two_bands() {
        let mut gray = GrayImage::from_pixel(40, 40, image::Luma([230]));
        for y in (4..14).chain(24..34) {
            for x in 5..30 {
                gray.put_pixel(x, y, image::Luma([40]));
            }
        }
        assert_eq!(text_bands(&gray), vec![(4, 14), (24, 34)]);
        assert!(text_bands(&GrayImage::from_pixel(40, 40, image::Luma([230]))).is_empty());
    }
}
