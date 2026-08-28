# Core Pipeline Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development (recommended) or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A UI-agnostic library crate `ocr-core` that watches the Genshin window, OCRs the artifact detail panel when it changes, parses it into a GOOD artifact, dedups, and writes the GOOD file — emitting events the Tauri shell can forward.

**Architecture:** One module per pipeline stage, pure where possible (`model`, `vocab`, `layout`, `parse`, `store`, `detect` have no I/O and are unit-tested), thin where not (`ocr` wraps Windows.Media.Ocr, `capture` wraps windows-capture). `pipeline` wires them on a background thread behind a `Handle` with `stop()`. All fallible calls return `Result` with a per-module `thiserror` enum; parse failures are non-fatal.

**Tech Stack:** Rust 1.97 edition 2024, `windows-capture` 2.0.1, `windows` 0.62 (`Media_Ocr`), `image` 0.25, `strsim`, `serde`/`serde_json`, `thiserror`, `log`.

## Global Constraints

- 1920×1080 borderless, English client. Panel origin `(1308, 118)`, size `503×849` (spec: Layout).
- Per-region OCR at 1×; header regions raw, body regions binarized at luma < 160; 24px white pad; never upscale (spec: ocr).
- Numeric normalization before parsing: `O`→`0`, `l`/`I`→`1` (spec: parse).
- GOOD keys come verbatim from Genshin Optimizer `libs/gi/consts` (64 sets, 121 non-traveler characters, fetched 2026-08-28). Traveler is not matchable (player-chosen name) → `location: ""` with a WARN.
- Exact-match dedup on every field including `location` (spec: store).
- No input to the game, no process hooking, no memory reads.
- The crate must not depend on `tauri`. Events are plain `serde::Serialize` types.

## File Structure

```
crates/ocr-core/
  Cargo.toml
  src/lib.rs          re-exports
  src/model.rs        Artifact, Substat, GoodFile (GOOD serde shapes)
  src/vocab.rs        SET_KEYS, CHARACTER_KEYS, SLOTS, STATS; normalize(); snap_*()
  src/layout.rs       Rect; PANEL; region constants; star row; lock box
  src/ocr.rs          TextRecognizer trait; WindowsOcr; preprocessing; read_panel() -> PanelText
  src/parse.rs        parse(PanelText, panel image) -> Artifact; rarity; lock; roll validation
  src/store.rs        Store: load/upsert/save
  src/detect.rs       Detector: hash + stability + header anchor
  src/capture.rs      run_capture(): windows-capture → panel crops
  src/pipeline.rs     Config, Event, State, start() -> Handle
  tests/ocr_fixture.rs  integration test on fixtures/storm-cage.png
```

---

### Task 1: Crate skeleton, model, layout, vocab

**Files:**
- Create: `crates/ocr-core/Cargo.toml`, `src/lib.rs`, `src/model.rs`, `src/layout.rs`, `src/vocab.rs`
- Modify: `Cargo.toml` (workspace deps: `strsim`, `thiserror`, `serde`, `serde_json`, `log`)

**Interfaces:**
- Produces `model::Artifact { set_key, slot_key, level: u8, rarity: u8, main_stat_key, location, lock, substats: Vec<Substat> }` serializing to GOOD field names; `model::GoodFile { format, version, source, artifacts, extra }` where `extra` flattens unknown top-level fields so a GO export round-trips.
- Produces `layout::Rect { x, y, w, h }`, `layout::PANEL`, `layout::NAME/SLOT/MAIN_LABEL/MAIN_VALUE/LEVEL/SUBS[4]/SET/EQUIPPED`, `layout::STAR_ROW_Y`, `layout::STAR_X_RANGE`, `layout::LOCK`.
- Produces `vocab::normalize(&str) -> String`, `vocab::snap_set/snap_character/snap_slot/snap_stat(&str) -> Option<&'static str>`.

Tests: `model::tests::artifact_serializes_to_good_field_names`, `model::tests::good_file_round_trips_unknown_fields`, `vocab::tests::{exact_after_normalize, ocr_typo_snaps, unrelated_text_is_none, stat_display_maps_to_key}`.

Steps: write tests → `cargo test -p ocr-core` fails to compile → implement → passes → commit `feat(core): model, layout, vocab`.

---

### Task 2: OCR regions → PanelText

**Files:**
- Create: `crates/ocr-core/src/ocr.rs`, `crates/ocr-core/tests/ocr_fixture.rs`

**Interfaces:**
- Consumes `layout::*`.
- Produces `ocr::TextRecognizer { fn recognize(&self, region: &RgbaImage) -> Result<String, OcrError> }`, `ocr::WindowsOcr::new() -> Result<WindowsOcr, OcrError>`, `ocr::PanelText { name, slot, main_label, main_value, level, subs: [String; 4], set, equipped }`, `ocr::read_panel(&dyn TextRecognizer, &RgbaImage) -> Result<PanelText, OcrError>`, `ocr::preprocess(&RgbaImage, Region) -> RgbaImage` (raw/binarized + pad per region kind).

Tests: `ocr::tests::binarize_maps_dark_to_black_and_light_to_white`, `ocr::tests::pad_adds_white_margin`; integration `reads_every_region_of_storm_cage_fixture` (skips with a message if `WindowsOcr::new()` fails).

Steps: tests → fail → implement → pass → commit `feat(core): per-region Windows OCR`.

---

### Task 3: Parse PanelText → Artifact

**Files:**
- Create: `crates/ocr-core/src/parse.rs`

**Interfaces:**
- Consumes `ocr::PanelText`, `vocab::*`, `layout::{STAR_ROW_Y, STAR_X_RANGE, LOCK}`, `model::*`.
- Produces `parse::parse(&PanelText, &RgbaImage) -> Result<Artifact, ParseError>`, `parse::normalize_number(&str) -> String`, `parse::rarity_from_stars(&RgbaImage) -> u8`, `parse::is_locked(&RgbaImage) -> bool`, `parse::plausible_substat(key, value, rarity) -> bool`.
- `ParseError::{UnknownName(String), BadNumber(String), ImplausibleValue { key, value }, BadLevel(String), BadRarity(u8)}`.

Tests: `storm_cage_fixture_text_parses`, `normalizes_ocr_digits` (`"Hp+4.l%"` → hp_ 4.1), `three_substats_ok`, `unequipped_is_empty_location`, `unknown_character_is_empty_location`, `implausible_substat_rejected` (critRate_ 6.5 at 5★), `flat_main_stat_has_no_underscore`, `rarity_from_fixture_is_5`, `lock_from_fixture_is_true`.

Steps: tests → fail → implement → pass → commit `feat(core): parse panel text into GOOD artifact`.

---

### Task 4: Store

**Files:**
- Create: `crates/ocr-core/src/store.rs`

**Interfaces:**
- Consumes `model::*`.
- Produces `store::Store::load(path: &Path) -> Result<Store, StoreError>` (missing file → empty store), `Store::upsert(&mut self, a: Artifact) -> Upsert` (`Upsert::{Inserted, Duplicate}`), `Store::save(&self, path: &Path) -> Result<(), StoreError>`, `Store::len()`.

Tests: `insert_then_duplicate`, `same_stats_different_location_are_distinct`, `load_missing_file_is_empty`, `save_writes_good_header`, `extra_fields_survive_load_save`.

Steps: tests → fail → implement → pass → commit `feat(core): GOOD store with exact-match dedup`.

---

### Task 5: Detect

**Files:**
- Create: `crates/ocr-core/src/detect.rs`

**Interfaces:**
- Consumes `layout::HEADER_ANCHORS`.
- Produces `detect::Detector::new()`, `Detector::observe(&mut self, panel: &RgbaImage) -> Option<RgbaImage>` (returns the panel to OCR when stable-and-new), `detect::hash_panel(&RgbaImage) -> u64`, `detect::header_is_artifact(&RgbaImage) -> bool`.

Tests: `same_panel_emits_once_after_two_samples`, `changed_panel_emits_again`, `non_artifact_header_never_emits`, `fixture_header_is_artifact`.

Steps: tests → fail → implement → pass → commit `feat(core): panel change detection`.

---

### Task 6: Capture + pipeline

**Files:**
- Create: `crates/ocr-core/src/capture.rs`, `crates/ocr-core/src/pipeline.rs`
- Delete: `crates/spike/`

**Interfaces:**
- Produces `capture::run_capture(stop: Arc<AtomicBool>, interval: Duration, on_panel: Box<dyn FnMut(RgbaImage) + Send>) -> Result<(), CaptureError>` (blocks until stop or window closed; `CaptureError::WindowNotFound` when the game is not running).
- Produces `pipeline::Config { output: PathBuf, input: Option<PathBuf>, rejects_dir: PathBuf }`, `pipeline::State::{Searching, Watching, Stopped}`, `pipeline::Event::{Status{state,detail}, ArtifactLogged{name,artifact,session_count,total_count}, Duplicate{name,artifact}, Rejected{reason,reject_path}}` (all `Serialize`), `pipeline::start(cfg, sink: impl Fn(Event) + Send + 'static) -> Result<Handle, PipelineError>`, `Handle::stop(self)`.

Tests: manual — run the pipeline from a temporary example against the live game; observe `ArtifactLogged` for Storm Cage and the GOOD file on disk.

Steps: implement → manual run → delete spike → commit `feat(core): capture and pipeline; remove spike`.
