# Glyph Recognizer Implementation Plan

> **Superseded 2026-08-28** by `2026-08-28-crnn-recognizer.md`. Template matching inherits the letter-segmentation problem (kerned pairs such as `rm` merge into one blob); the per-game line model reads whole lines and needs no segmentation. Kept for the record; the code was never committed.

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development (recommended) or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace Windows OCR with a deterministic template recognizer trained from the labeled corpus, measured by a harness over all 195 samples. Baseline to beat: 26/195 (13%) parsed with Windows OCR.

**Architecture:** The game renders one font at fixed sizes and positions, so text recognition reduces to: binarize the region → split into lines → connected components → merge x-overlapping components into glyphs → match each glyph against an atlas of labeled templates (IoU) → assemble with spaces. The atlas is built from the corpus by aligning segmented glyphs with the known strings (only when glyph count equals character count), then embedded in the crate as JSON. `TextRecognizer` grows a `Region` parameter so the recognizer knows the font class; Windows OCR stays as a fallback for regions with unknown glyphs.

**Tech Stack:** Rust, `image`, `serde_json`. No new runtime dependencies.

## Global Constraints

- Accuracy is measured on `fixtures/samples/labels.jsonl` by `tests/corpus.rs`; report per-field accuracy and list every failing sample. Train/test split by sample id parity first (honest number), then train on all for the shipped atlas.
- No upscaling, no external models, nothing to download at runtime. Atlas ships inside the binary via `include_str!`.
- Body layout is not fixed: 2–4 substats, a wrapped "(unactivated)" continuation line, the set name on the first row after the substats, and an optional "Equipped:" strip at the bottom. `read_panel` scans rows and classifies them instead of assuming positions.
- Unactivated substats carry `unactivated: true` in `Substat` (serde `skip_serializing_if` false) so GOOD output for normal pieces is unchanged.

## File Structure

```
crates/ocr-core/src/glyph.rs       Ink/Mask, split_lines, segment (components + merge), spaces
crates/ocr-core/src/atlas.rs       Template, Atlas (add/dedupe, best_match, JSON)
crates/ocr-core/src/recognizer.rs  GlyphRecognizer: TextRecognizer over the atlas
crates/ocr-core/src/layout.rs      Region gains `font: Font`; body row constants; equipped strip anchor
crates/ocr-core/src/ocr.rs         TextRecognizer::recognize(region, crop); read_panel row scan; PanelText.subs: Vec<String>
crates/ocr-core/src/parse.rs       "(unactivated)" handling; continuation lines; 2–4 substats
crates/ocr-core/data/atlas.json    trained templates
crates/ocr-core/examples/train_atlas.rs   corpus → atlas.json (all, or even ids only)
crates/ocr-core/tests/corpus.rs    accuracy harness
```

---

### Task 1: Segmentation (`glyph.rs`)
Interfaces: `Ink::{Light, Dark}`, `Mask::from_image(img, ink, threshold)`, `Mask::badge(img)` (white text inside the dark level badge), `split_lines(&Mask) -> Vec<Band>`, `segment(&Mask, band) -> Vec<Glyph{x,y,w,h,bits}>` (8-connectivity, merge when x-ranges overlap ≥ 2px, drop area < 3), `spaced(&[Glyph]) -> Vec<(bool, &Glyph)>` (space when gap ≥ 0.3 × band height).
Tests on synthetic bitmaps: two blobs → two glyphs in x order; stacked dot over stem → one glyph; two bands → two lines; wide gap → space flag.

### Task 2: Atlas (`atlas.rs`)
Interfaces: `Font` (from layout), `Template{ch, font, w, h, dy, bits}`, `Atlas::add(font, ch, dy, &Glyph) -> bool` (dedupe at IoU ≥ 0.95), `Atlas::best(font, dy, &Glyph) -> Option<(char, f32)>` (size within ±2px, |dy| ≤ 3, IoU ≥ 0.72), `Atlas::to_json/from_json`.
Tests: add then best returns same char; different size not matched; JSON round trip.

### Task 3: Recognizer + layout + read_panel
`GlyphRecognizer::embedded()` loads `data/atlas.json`. `recognize(region, crop)`: mask by `region.ground` → lines → glyphs → chars ('?' when no match) → string. `read_panel` reads header regions, then body rows 1..=6 and the equipped strip when its colour anchor is present. Tests: read_panel on fixture 000 via a fake recognizer echoing region names.

### Task 4: Parser updates
Rows: substat lines contain '+'; a row that is exactly "(unactivated)" flags the previous substat; the first row that snaps to a set key ends the substats; rows after it are ignored. Tests: 2, 3, 4 substats; wrapped unactivated; unequipped.

### Task 5: Training + harness
`train_atlas` aligns glyphs to expected strings per region (set display names for the 20 corpus sets live in the example). `tests/corpus.rs` runs both recognizers over the corpus and prints accuracy. Iterate thresholds until the odd-id test split is ≥ 99%, then train on all and commit `atlas.json`.
