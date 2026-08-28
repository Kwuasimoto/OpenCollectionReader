# Per-game CRNN recognizer behind a game-profile seam

## Context

Windows OCR reads only 26 of the 195 labeled artifact panels (13%): it drops short tokens (`HP`, `ATK`), mangles `%`, and offers no knob to fix either. The glyph-atlas experiment (template matching) works in principle but inherits the one genuinely hard problem — cutting a line into letters when this font kerns pairs like `rm` into a single blob — and every fix for that is a hand-written heuristic.

Decision (discussed and agreed): replace text recognition with a **small per-game line-reading network (CNN + CTC)** trained on real captures from that game, run in-process by a pure-Rust ONNX runtime, and injected through a **game profile** so the engine, layout, vocab and parser for a game are one unit and a second game (HSR, ZZZ — both have GOOD-derived optimizer formats) is a new profile, not a rewrite. The line model removes segmentation entirely: it reads `• CRIT Rate+6.6%` as one strip and emits the string.

Kept from the current tree: capture/detect/store/pipeline/UI, `TextRecognizer` boundary, the 195-panel labeled corpus, the labeling tools, and the accuracy harness. Retired: Windows OCR as an engine (stays only as the harness baseline behind a feature), and the uncommitted atlas modules.

The user has agreed to capture any in-game data the model needs.

## Architecture

```
GameProfile (data + fn pointers, one per game)
  ├─ window_title, panel rect, regions (name/slot/main/level/body rows/equipped), anchors
  ├─ model bytes (ONNX) + charset            ← the injected engine
  └─ parse: fn(&PanelText, &RgbaImage) -> Result<Artifact, ParseError>

pipeline::start(profile, cfg, sink)
  capture → detect(profile.anchors) → read_panel(profile.regions, recognizer) → profile.parse → store
                                            └─ CrnnRecognizer: TextRecognizer (tract-onnx)
```

Strategy pattern at `TextRecognizer`; the profile is the composition root. Engines are Cargo features so an unused engine is not compiled in: `crnn` (default), `windows-ocr` (harness baseline only).

Deliberately deferred (YAGNI, documented): a parser trait and a generic store — `Artifact` stays the GOOD shape until a second game exists. Multi-resolution: fixed input height makes the model scale-tolerant; region coordinates stay 1080p-only in v1.

## Files

### Rust — `crates/ocr-core`
- **Create `src/profile.rs`** — `GameProfile` struct: `name`, `window_title`, `panel: Rect`, `regions: Regions` (fields for `name, slot, main_label, main_value, level, equipped`, `body_row(i)`, `body_rows`, `header_anchors`, `body_anchor`, `equipped_anchor`, `star_row`, `lock`), `model: &'static [u8]`, `charset: &'static str`, `parse: ParseFn`. Move the constants from `src/layout.rs` into `src/games/genshin.rs` as `pub static GENSHIN: GameProfile` (with `include_bytes!("../../models/genshin.onnx")`, `include_str!("../../models/genshin.charset.txt")`). `layout.rs` keeps only `Rect`, `Region`, `Ground`, `Font`.
- **Create `src/crnn.rs`** — `CrnnRecognizer { plan, charset }`; `from_profile(&GameProfile) -> Result<Self, OcrError>`; `impl TextRecognizer`: crop → grayscale → invert when `Ground::Header`/`Badge` (text becomes dark on light like body rows) → resize to height 32 keeping aspect → pad width to 512 with background → `[1,1,32,512]` f32 → run → greedy CTC decode (argmax per column, collapse repeats, drop blank). Runtime: `tract-onnx` 0.23 (`onnx().model_for_read(...)?.with_input_fact(0, f32::fact([1,1,32,512]).into())?.into_optimized()?.into_runnable()?`).
- **Modify `src/ocr.rs`** — `read_panel(recognizer, profile, panel)` reads from `profile.regions` instead of `layout::*`; keep `PanelText { rows: Vec<String>, .. }`; `WindowsOcr` behind `#[cfg(feature = "windows-ocr")]`.
- **Modify `src/detect.rs`, `src/parse.rs`** — take anchors / star row / lock rect from the profile (`parse` becomes `games::genshin::parse`, the profile's `parse` fn). Keep the row-classification logic written today (`parse_rows`: substat rows contain `+`, `(unactivated)` marker rows flag the previous substat, first row snapping to a set key ends the list).
- **Modify `src/pipeline.rs`** — `start(profile: &'static GameProfile, cfg, sink)`; builds `CrnnRecognizer::from_profile` on the pipeline thread; `capture::run_capture` takes `profile.window_title`/`panel`.
- **Delete** `src/glyph.rs`, `src/atlas.rs`, `src/recognizer.rs`, `data/atlas.json`, `examples/train_atlas.rs`, `examples/segdump.rs` (uncommitted experiment; the decision is recorded in the spec).
- **Create `examples/export_lines.rs`** — turns the labeled corpus into CRNN training lines. For each sample: header regions with their known text (name, slot display, main-stat label, main value, `+level`); body rows classified **by pixels, not OCR**: a row with the bullet blob at crop x≈13 is a substat (next label substat, text `• Label+value[ (unactivated)]` with the suffix only if the row is wide enough to hold it, else the following row is the `(unactivated)` continuation), a row with green ink is the set name (`<display>:`, stop), everything after is ignored; `Equipped: <Spaced Name>` when the strip anchor is yellow and `location` is non-empty. Writes `training/data/lines/<id>-<region>.png` (raw RGB crops) + `training/data/manifest.tsv` (`path \t font \t text`). Set display names for the corpus's 20 sets live here (already written in `train_atlas.rs`, move them).
- **Create `examples/coverage.rs`** (or extend `export_lines`) — per font: required characters from the closed vocab (all 64 set names, 121 character names, stat/slot labels, digits, `+.%,:()•-'`) minus characters present in the manifest → prints gaps and which sets/characters would cover them. Today's gaps: Body `- L U z`; Level `9`; Equipped `A C D I J L N O P R T V W f j v w`.
- **Modify `tests/corpus.rs`** — default engine `crnn`; `OCR_ENGINE=windows` only with the feature; raise `MIN_ACCURACY` to 0.99 once reached. Keep `OCR_SPLIT=even|odd`.
- **Modify `Cargo.toml`** — add `tract-onnx = "0.23"`, features `crnn` (default) and `windows-ocr`; `windows` dependency becomes optional under `windows-ocr`. Update `examples/run.rs`, `label_samples.rs` (uses `WindowsOcr` → make it use the profile's recognizer) and `src-tauri/src/pipeline.rs` (`pipeline::start(&games::GENSHIN, ...)`).

### Python — `training/` (new; `python -m venv training/.venv` on the installed 3.14 and `pip install torch numpy pillow onnx onnxruntime`; if PyTorch has no 3.14 wheel, install Python 3.12 via `winget install Python.Python.3.12` and use that. `uv` is not installed. CPU training is enough for a ~1M-parameter model; CUDA on the 1080 Ti is optional.)
- `training/requirements.txt` — torch, numpy, pillow, onnx, onnxruntime.
- `training/dataset.py` — reads `data/manifest.tsv`; preprocessing identical to the Rust side (grayscale, invert header/badge fonts, height 32, pad to 512); augmentation: ±2px shifts, scale 0.95–1.05, brightness/contrast jitter, gaussian noise, light blur. Charset = union of manifest characters (+ blank); written to `models/genshin.charset.txt`.
- `training/model.py` — CNN-only sequence model: 5 conv blocks (3×3 conv + BN + ReLU, pooling that brings height 32→1 and width 512→128), 1×1 conv to `len(charset)+1` logits per column, `log_softmax`. No recurrent layers (keeps tract happy and inference ~1–3 ms). ~1M params, ~4 MB fp32.
- `training/train.py` — CTC loss, AdamW, 40–60 epochs; split by sample id parity (`even` train / `odd` val) for the honest number, then `all` for the shipped model; reports line accuracy and CER; exports `models/genshin.onnx` (opset 13, fixed `[1,1,32,512]`), round-trips it through onnxruntime to confirm identical output.
- `training/README.md` — the three commands (create/activate venv + `pip install -r requirements.txt`, `python train.py --split even`, `python train.py --split all`).

### Docs
- `docs/superpowers/specs/2026-08-28-opencollectionreader-design.md` — replace the `ocr` section (per-region CRNN via profile; Windows OCR retired with the 13% number), add a "Game profile" section, note the deferred generic-store point.
- `docs/superpowers/plans/2026-08-28-glyph-recognizer.md` — mark superseded; new plan `2026-08-28-crnn-recognizer.md` mirrors this file.

## Data collection (the user's part)
Run `capture_samples` again (already built) while clicking through, aiming at the coverage gaps the tool prints. From today's numbers: pieces **equipped on characters whose names contain** `A C D I J L N O P R T V W f j v w` (e.g. Albedo, Chongyun, Diluc, Arataki Itto, Jean, Lisa, Noelle, Ororon, Razor, Tighnari, Venti, Wriothesley, Kujou Sara, Neuvillette, Sigewinne); any piece at **+9 or +19**; pieces from sets containing `L U z -` (Lavawalker / Lucky Dog / Long Night's Oath, Unfinished Reverie, Blizzard Strayer, Ocean-Hued Clam) if owned. New panels get labeled the same way as today (`merge-labels.py`), then `export_lines` and retrain. ~50–100 more panels is plenty; more variety beats more count.

## Order of work
1. Profile seam + feature flags + deletion of atlas modules; `cargo test` green with a stub recognizer (harness excluded until a model exists). Commit.
2. `export_lines` + `coverage`; commit the manifest tooling (not the generated PNGs — add `training/data/` to `.gitignore`). Print the shopping list for the user.
3. Python training on the current corpus (`--split even`) → first honest accuracy number from `tests/corpus.rs --nocapture`. Iterate augmentation/epochs until val ≥ 99% on lines.
4. Collect the extra panels → label → retrain `--split all` → commit `models/genshin.onnx` + charset (~4 MB, fine in git).
5. Wire into the shell (`&games::GENSHIN`), live check against the game, screenshot, commit.

## Verification
- `cargo test -p ocr-core` (unit) and `cargo test -p ocr-core --test corpus -- --nocapture` (prints per-field accuracy and every failing sample; asserts `MIN_ACCURACY`).
- `OCR_SPLIT=odd` with a model trained on `even` = the honest generalization number; target ≥ 99% panels perfect before shipping.
- Live: Start in the app with Bag → Artifacts open; the two previously failing pieces (HP circlet, flowers/plumes) must log; rejects folder stays empty across a 20-piece click-through.
