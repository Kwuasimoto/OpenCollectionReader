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

Steps (done): write tests → `cargo test -p ocr-core` fails to compile → implement → passes → commit `feat(core): model, layout, vocab`.

---

- [x] **Done** — commit `58aebca`. Final code:

`crates/ocr-core/Cargo.toml`:

```toml
[package]
name = "ocr-core"
version = "0.1.0"
description = "OpenCollectionReader pipeline: capture, detect, OCR, parse, store"
edition.workspace = true
publish = false

[dependencies]
image.workspace = true
windows-capture.workspace = true
windows.workspace = true
serde = { version = "1", features = ["derive"] }
serde_json = "1"
strsim = "0.11"
thiserror = "2"
log = "0.4"
```

`crates/ocr-core/src/lib.rs`:

```rust
//! OpenCollectionReader core: `capture → detect → ocr → parse → store`.
//!
//! No UI knowledge lives here. The Tauri shell drives [`pipeline::start`]
//! and forwards [`pipeline::Event`]s to the frontend.

pub mod capture;
pub mod detect;
pub mod layout;
pub mod model;
pub mod ocr;
pub mod parse;
pub mod pipeline;
pub mod store;
pub mod vocab;

pub use model::{Artifact, GoodFile, Substat};
```

`crates/ocr-core/src/model.rs`:

```rust
//! GOOD (Genshin Open Object Description) shapes, as Genshin Optimizer
//! imports them. Field names are GOOD's, so serde renames are explicit.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Substat {
    pub key: String,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    #[serde(rename = "setKey")]
    pub set_key: String,
    #[serde(rename = "slotKey")]
    pub slot_key: String,
    pub level: u8,
    pub rarity: u8,
    #[serde(rename = "mainStatKey")]
    pub main_stat_key: String,
    /// Character key, or `""` when unequipped.
    pub location: String,
    pub lock: bool,
    pub substats: Vec<Substat>,
}

/// A GOOD file. Unknown top-level fields (`characters`, `weapons`, …) are kept
/// in `extra` so an export from Genshin Optimizer survives a load/save cycle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoodFile {
    pub format: String,
    pub version: u32,
    pub source: String,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl GoodFile {
    pub const SOURCE: &'static str = "OpenCollectionReader";

    pub fn empty() -> Self {
        Self {
            format: "GOOD".into(),
            version: 2,
            source: Self::SOURCE.into(),
            artifacts: Vec::new(),
            extra: serde_json::Map::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn storm_cage() -> Artifact {
        Artifact {
            set_key: "EmblemOfSeveredFate".into(),
            slot_key: "sands".into(),
            level: 20,
            rarity: 5,
            main_stat_key: "enerRech_".into(),
            location: "Xiangling".into(),
            lock: true,
            substats: vec![
                Substat { key: "critRate_".into(), value: 6.6 },
                Substat { key: "hp_".into(), value: 4.1 },
                Substat { key: "atk".into(), value: 49.0 },
                Substat { key: "critDMG_".into(), value: 14.0 },
            ],
        }
    }

    #[test]
    fn artifact_serializes_to_good_field_names() {
        let v = serde_json::to_value(storm_cage()).unwrap();
        assert_eq!(
            v,
            json!({
                "setKey": "EmblemOfSeveredFate",
                "slotKey": "sands",
                "level": 20,
                "rarity": 5,
                "mainStatKey": "enerRech_",
                "location": "Xiangling",
                "lock": true,
                "substats": [
                    { "key": "critRate_", "value": 6.6 },
                    { "key": "hp_", "value": 4.1 },
                    { "key": "atk", "value": 49.0 },
                    { "key": "critDMG_", "value": 14.0 }
                ]
            })
        );
    }

    #[test]
    fn good_file_round_trips_unknown_fields() {
        let input = json!({
            "format": "GOOD",
            "version": 2,
            "source": "Genshin Optimizer",
            "characters": [{ "key": "Xiangling", "level": 90 }],
            "artifacts": []
        });
        let file: GoodFile = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(file.extra["characters"], input["characters"]);
        let out = serde_json::to_value(&file).unwrap();
        assert_eq!(out["characters"], input["characters"]);
        assert_eq!(out["source"], "Genshin Optimizer");
    }
}
```

`crates/ocr-core/src/layout.rs`:

```rust
//! Screen geometry for 1920×1080 borderless. Measured from a live capture in
//! the spike; see the spec's Layout section. All region coordinates are in
//! panel space (origin at the panel's top-left).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: u32, y: u32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }
}

/// What the text sits on. Decides preprocessing in `ocr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    /// Light text on the orange/purple header gradient: OCR the raw pixels.
    Header,
    /// Dark text on the cream body: binarize.
    Body,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub rect: Rect,
    pub ground: Ground,
}

const fn region(x: u32, y: u32, w: u32, h: u32, ground: Ground) -> Region {
    Region { rect: Rect::new(x, y, w, h), ground }
}

/// Artifact detail panel in screen coordinates.
pub const PANEL: Rect = Rect::new(1308, 118, 503, 849);

pub const NAME: Region = region(20, 8, 440, 52, Ground::Header);
pub const SLOT: Region = region(20, 68, 300, 36, Ground::Header);
pub const MAIN_LABEL: Region = region(20, 150, 300, 40, Ground::Header);
pub const MAIN_VALUE: Region = region(20, 182, 300, 50, Ground::Header);
pub const LEVEL: Region = region(28, 306, 90, 42, Ground::Header);
pub const SUBS: [Region; 4] = [
    region(54, 356, 426, 34, Ground::Body),
    region(54, 395, 426, 34, Ground::Body),
    region(54, 433, 426, 34, Ground::Body),
    region(54, 472, 426, 34, Ground::Body),
];
pub const SET: Region = region(20, 512, 400, 40, Ground::Body);
pub const EQUIPPED: Region = region(80, 795, 400, 44, Ground::Body);

/// Row through the middle of the rarity stars, and the x span they occupy.
pub const STAR_ROW_Y: u32 = 258;
pub const STAR_X_RANGE: (u32, u32) = (20, 260);

/// The lock button (red when locked, grey when not).
pub const LOCK: Rect = Rect::new(370, 305, 45, 42);

/// Background samples away from text and the item art. The header is warm
/// orange-brown for 5★ and purple for 4★; the body is cream for every
/// rarity. Anything else means no artifact panel is showing.
pub const HEADER_ANCHORS: [(u32, u32); 2] = [(250, 20), (250, 240)];
pub const BODY_ANCHOR: (u32, u32) = (250, 300);
```

`crates/ocr-core/src/vocab.rs`:

```rust
//! Closed vocabulary: everything the panel can say, mapped to GOOD keys.
//!
//! Set and character keys are copied verbatim from Genshin Optimizer
//! (`libs/gi/consts/src/{artifact,character}.ts`, fetched 2026-08-28).
//! Matching normalizes both sides to lowercase alphanumerics, so the display
//! name "Emblem of Severed Fate" and the key `EmblemOfSeveredFate` compare
//! equal without a separate display-name table. Jaro-Winkler handles OCR
//! misreads like "Xiangting".

use strsim::jaro_winkler;

const THRESHOLD: f64 = 0.85;

pub const SET_KEYS: &[&str] = &[
    "ADayCarvedFromRisingWinds",
    "Adventurer",
    "ArchaicPetra",
    "AubadeOfMorningstarAndMoon",
    "Berserker",
    "BlizzardStrayer",
    "BloodstainedChivalry",
    "BraveHeart",
    "CelestialGift",
    "CrimsonWitchOfFlames",
    "DeepwoodMemories",
    "DefendersWill",
    "DesertPavilionChronicle",
    "DisenchantmentInDeepShadow",
    "EchoesOfAnOffering",
    "EmblemOfSeveredFate",
    "FinaleOfTheDeepGalleries",
    "FlowerOfParadiseLost",
    "FragmentOfHarmonicWhimsy",
    "Gambler",
    "GildedDreams",
    "GladiatorsFinale",
    "GoldenTroupe",
    "HeartOfDepth",
    "HeartOfTheFurnace",
    "HuskOfOpulentDreams",
    "Instructor",
    "Lavawalker",
    "LongNightsOath",
    "LuckyDog",
    "MaidenBeloved",
    "MarechausseeHunter",
    "MartialArtist",
    "NightOfTheSkysUnveiling",
    "NighttimeWhispersInTheEchoingWoods",
    "NoblesseOblige",
    "NymphsDream",
    "ObsidianCodex",
    "OceanHuedClam",
    "PaleFlame",
    "PrayersForDestiny",
    "PrayersForIllumination",
    "PrayersForWisdom",
    "PrayersToSpringtime",
    "ResolutionOfSojourner",
    "RetracingBolide",
    "ScarletProof",
    "Scholar",
    "ScrollOfTheHeroOfCinderCity",
    "ShimenawasReminiscence",
    "SilkenMoonsSerenade",
    "SongOfDaysPast",
    "TenacityOfTheMillelith",
    "TheExile",
    "ThunderingFury",
    "Thundersoother",
    "TinyMiracle",
    "TravelingDoctor",
    "UnfinishedReverie",
    "VermillionHereafter",
    "ViridescentVenerer",
    "VourukashasGlow",
    "WanderersTroupe",
];

/// Non-traveler characters. The Traveler's in-game name is player-chosen,
/// so pieces equipped on them cannot be attributed and get `location: ""`.
pub const CHARACTER_KEYS: &[&str] = &[
    "Aino",
    "Albedo",
    "Alhaitham",
    "Aloy",
    "Alyosha",
    "Amber",
    "AratakiItto",
    "Arlecchino",
    "Baizhu",
    "Barbara",
    "Beidou",
    "Bennett",
    "Candace",
    "Charlotte",
    "Chasca",
    "Chevreuse",
    "Chiori",
    "Chongyun",
    "Citlali",
    "Clorinde",
    "Collei",
    "Columbina",
    "Cyno",
    "Dahlia",
    "Dehya",
    "Diluc",
    "Diona",
    "Dori",
    "Durin",
    "Emilie",
    "Escoffier",
    "Eula",
    "Faruzan",
    "Fischl",
    "Flins",
    "Freminet",
    "Furina",
    "Gaming",
    "Ganyu",
    "Gorou",
    "HuTao",
    "Iansan",
    "Illuga",
    "Ifa",
    "Ineffa",
    "Jahoda",
    "Jean",
    "Kachina",
    "KaedeharaKazuha",
    "Kaeya",
    "KamisatoAyaka",
    "KamisatoAyato",
    "Kaveh",
    "Keqing",
    "Kinich",
    "Kirara",
    "Klee",
    "KujouSara",
    "KukiShinobu",
    "LanYan",
    "Lauma",
    "Layla",
    "Linnea",
    "Lisa",
    "Lohen",
    "Lynette",
    "Lyney",
    "Mavuika",
    "Mika",
    "Mona",
    "Mualani",
    "Nahida",
    "Navia",
    "Nefer",
    "Neuvillette",
    "Nicole",
    "Nilou",
    "Ningguang",
    "Noelle",
    "Odette",
    "Ororon",
    "Prune",
    "Qiqi",
    "RaidenShogun",
    "Razor",
    "Rosaria",
    "Sandrone",
    "SangonomiyaKokomi",
    "Sayu",
    "Sethos",
    "Shenhe",
    "ShikanoinHeizou",
    "Sigewinne",
    "Skirk",
    "Somnia",
    "Sucrose",
    "Tartaglia",
    "Thoma",
    "Tighnari",
    "Varesa",
    "Varka",
    "Venti",
    "Wanderer",
    "Wriothesley",
    "Xiangling",
    "Xianyun",
    "Xiao",
    "Xilonen",
    "Xingqiu",
    "Xinyan",
    "YaeMiko",
    "Yanfei",
    "Yaoyao",
    "Yelan",
    "Yoimiya",
    "YumemizukiMizuki",
    "YunJin",
    "Zhongli",
    "Zibai",
];

/// (display name, GOOD key)
pub const SLOTS: &[(&str, &str)] = &[
    ("Flower of Life", "flower"),
    ("Plume of Death", "plume"),
    ("Sands of Eon", "sands"),
    ("Goblet of Eonothem", "goblet"),
    ("Circlet of Logos", "circlet"),
];

/// (display name, GOOD key). Percent variants of HP/ATK/DEF (`hp_`, …) are
/// derived by the parser from the presence of a `%` in the value.
pub const STATS: &[(&str, &str)] = &[
    ("HP", "hp"),
    ("ATK", "atk"),
    ("DEF", "def"),
    ("Elemental Mastery", "eleMas"),
    ("Energy Recharge", "enerRech_"),
    ("Healing Bonus", "heal_"),
    ("CRIT Rate", "critRate_"),
    ("CRIT DMG", "critDMG_"),
    ("Physical DMG Bonus", "physical_dmg_"),
    ("Anemo DMG Bonus", "anemo_dmg_"),
    ("Geo DMG Bonus", "geo_dmg_"),
    ("Electro DMG Bonus", "electro_dmg_"),
    ("Hydro DMG Bonus", "hydro_dmg_"),
    ("Pyro DMG Bonus", "pyro_dmg_"),
    ("Cryo DMG Bonus", "cryo_dmg_"),
    ("Dendro DMG Bonus", "dendro_dmg_"),
];

/// Lowercase alphanumerics only: `"Gladiator's Finale"` → `"gladiatorsfinale"`.
pub fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Best candidate for `text`: an exact normalized match wins outright;
/// otherwise the highest Jaro-Winkler score at or above [`THRESHOLD`].
fn snap<'a>(text: &str, candidates: impl Iterator<Item = (&'a str, &'a str)>) -> Option<&'a str> {
    let needle = normalize(text);
    if needle.is_empty() {
        return None;
    }
    let mut best: Option<(f64, &'a str)> = None;
    for (display, key) in candidates {
        let hay = normalize(display);
        if hay == needle {
            return Some(key);
        }
        let score = jaro_winkler(&needle, &hay);
        if score >= THRESHOLD && best.is_none_or(|(s, _)| score > s) {
            best = Some((score, key));
        }
    }
    best.map(|(_, key)| key)
}

pub fn snap_set(text: &str) -> Option<&'static str> {
    snap(text, SET_KEYS.iter().map(|k| (*k, *k)))
}

pub fn snap_character(text: &str) -> Option<&'static str> {
    snap(text, CHARACTER_KEYS.iter().map(|k| (*k, *k)))
}

pub fn snap_slot(text: &str) -> Option<&'static str> {
    snap(text, SLOTS.iter().copied())
}

pub fn snap_stat(text: &str) -> Option<&'static str> {
    snap(text, STATS.iter().copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_after_normalize() {
        assert_eq!(snap_set("Emblem of Severed Fate:"), Some("EmblemOfSeveredFate"));
        assert_eq!(snap_set("Gladiator's Finale"), Some("GladiatorsFinale"));
        assert_eq!(snap_set("Ocean-Hued Clam"), Some("OceanHuedClam"));
        assert_eq!(snap_character("Kamisato Ayaka"), Some("KamisatoAyaka"));
        assert_eq!(snap_slot("Sands of Eon"), Some("sands"));
    }

    #[test]
    fn ocr_typo_snaps() {
        assert_eq!(snap_character("Xiangting"), Some("Xiangling"));
        assert_eq!(snap_set("Emblen of Severed Fatc"), Some("EmblemOfSeveredFate"));
        assert_eq!(snap_stat("CRIT Rare"), Some("critRate_"));
    }

    #[test]
    fn unrelated_text_is_none() {
        assert_eq!(snap_set("Press to use Lock Assistance"), None);
        assert_eq!(snap_character(""), None);
        assert_eq!(snap_slot("Storm Cage"), None);
    }

    #[test]
    fn stat_display_maps_to_key() {
        assert_eq!(snap_stat("Hp"), Some("hp"));
        assert_eq!(snap_stat("ATK"), Some("atk"));
        assert_eq!(snap_stat("Energy Recharge"), Some("enerRech_"));
        assert_eq!(snap_stat("CRIT DMG"), Some("critDMG_"));
        assert_eq!(snap_stat("Pyro DMG Bonus"), Some("pyro_dmg_"));
    }
}
```


---

### Task 2: OCR regions → PanelText

**Files:**
- Create: `crates/ocr-core/src/ocr.rs`, `crates/ocr-core/tests/ocr_fixture.rs`

**Interfaces:**
- Consumes `layout::*`.
- Produces `ocr::TextRecognizer { fn recognize(&self, region: &RgbaImage) -> Result<String, OcrError> }`, `ocr::WindowsOcr::new() -> Result<WindowsOcr, OcrError>`, `ocr::PanelText { name, slot, main_label, main_value, level, subs: [String; 4], set, equipped }`, `ocr::read_panel(&dyn TextRecognizer, &RgbaImage) -> Result<PanelText, OcrError>`, `ocr::preprocess(&RgbaImage, Region) -> RgbaImage` (raw/binarized + pad per region kind).

Tests: `ocr::tests::binarize_maps_dark_to_black_and_light_to_white`, `ocr::tests::pad_adds_white_margin`; integration `reads_every_region_of_storm_cage_fixture` (skips with a message if `WindowsOcr::new()` fails).

Steps (done): tests → fail → implement → pass → commit `feat(core): per-region Windows OCR`.

---

- [x] **Done** — commit `3a48d24`. Final code:

`crates/ocr-core/src/ocr.rs`:

```rust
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
```

`crates/ocr-core/tests/ocr_fixture.rs`:

```rust
//! Reads every region of the Storm Cage fixture through Windows OCR.
//! Skips with a message when the engine is unavailable on this machine.

use image::RgbaImage;
use ocr_core::ocr::{WindowsOcr, read_panel};
use ocr_core::vocab::normalize;

pub fn fixture() -> RgbaImage {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
    image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
}

/// Loose comparison for raw OCR output: case and punctuation dropped, and the
/// two digit misreads the parser corrects anyway (`O`→`0`, `l`→`1`) applied.
fn loosely(s: &str) -> String {
    normalize(s).replace('o', "0").replace('l', "1")
}

#[test]
fn reads_every_region_of_storm_cage_fixture() {
    let Ok(ocr) = WindowsOcr::new() else {
        eprintln!("skipping: Windows OCR engine unavailable");
        return;
    };
    let text = read_panel(&ocr, &fixture()).unwrap();

    assert_eq!(loosely(&text.name), loosely("Storm Cage"));
    assert_eq!(loosely(&text.slot), loosely("Sands of Eon"));
    assert_eq!(loosely(&text.main_label), loosely("Energy Recharge"));
    assert_eq!(loosely(&text.main_value), loosely("51.8%"));
    assert_eq!(loosely(&text.level), loosely("+20"));
    assert_eq!(loosely(&text.subs[0]), loosely("CRIT Rate+6.6%"));
    assert_eq!(loosely(&text.subs[1]), loosely("HP+4.1%"));
    assert_eq!(loosely(&text.subs[2]), loosely("ATK+49"));
    assert_eq!(loosely(&text.subs[3]), loosely("CRIT DMG+14.0%"));
    assert_eq!(loosely(&text.set), loosely("Emblem of Severed Fate:"));
    assert_eq!(loosely(&text.equipped), loosely("Equipped: Xiangling"));
}
```


---

### Task 3: Parse PanelText → Artifact

**Files:**
- Create: `crates/ocr-core/src/parse.rs`

**Interfaces:**
- Consumes `ocr::PanelText`, `vocab::*`, `layout::{STAR_ROW_Y, STAR_X_RANGE, LOCK}`, `model::*`.
- Produces `parse::parse(&PanelText, &RgbaImage) -> Result<Artifact, ParseError>`, `parse::normalize_number(&str) -> String`, `parse::rarity_from_stars(&RgbaImage) -> u8`, `parse::is_locked(&RgbaImage) -> bool`, `parse::plausible_substat(key, value, rarity) -> bool`.
- `ParseError::{UnknownName(String), BadNumber(String), ImplausibleValue { key, value }, BadLevel(String), BadRarity(u8)}`.

Tests: `storm_cage_fixture_text_parses`, `normalizes_ocr_digits` (`"Hp+4.l%"` → hp_ 4.1), `three_substats_ok`, `unequipped_is_empty_location`, `unknown_character_is_empty_location`, `implausible_substat_rejected` (critRate_ 6.5 at 5★), `flat_main_stat_has_no_underscore`, `rarity_from_fixture_is_5`, `lock_from_fixture_is_true`.

Steps (done): tests → fail → implement → pass → commit `feat(core): parse panel text into GOOD artifact`.

---

- [x] **Done** — commit `99451c8`. Final code:

`crates/ocr-core/src/parse.rs`:

```rust
//! [`PanelText`] + panel pixels → GOOD [`Artifact`].
//!
//! Names are snapped to the closed vocab; numbers get the two digit fixes
//! Windows OCR needs on the game font; substat values are checked against the
//! roll tables so a misread digit is rejected instead of stored.

use crate::layout;
use crate::model::{Artifact, Substat};
use crate::ocr::PanelText;
use crate::vocab;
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
}

pub fn parse(text: &PanelText, panel: &RgbaImage) -> Result<Artifact, ParseError> {
    let slot_key = vocab::snap_slot(&text.slot).ok_or_else(|| unknown("slot", &text.slot))?;
    let (_, main_percent) = parse_value("main stat value", &text.main_value)?;
    let main_stat_key = stat_key("main stat", &text.main_label, main_percent)?;
    let level = parse_level(&text.level)?;
    let rarity = rarity_from_stars(panel);
    if !(1..=5).contains(&rarity) {
        return Err(ParseError::BadRarity(rarity));
    }
    let lock = is_locked(panel);

    // A piece with three substats shows the set name where the fourth
    // substat would be, and the 2-piece bonus where the set name would be.
    let mut subs: Vec<&str> = text.subs.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let mut set_text = text.set.as_str();
    if let Some(last) = subs.last()
        && !last.contains('+')
        && vocab::snap_set(last.trim_end_matches(':')).is_some()
    {
        set_text = last;
        subs.pop();
    }
    let set_key = vocab::snap_set(set_text.trim_end_matches(':'))
        .ok_or_else(|| unknown("set", set_text))?;

    let substats = subs
        .into_iter()
        .map(|line| parse_substat(line, rarity))
        .collect::<Result<Vec<_>, _>>()?;

    Ok(Artifact {
        set_key: set_key.into(),
        slot_key: slot_key.into(),
        level,
        rarity,
        main_stat_key,
        location: parse_equipped(&text.equipped),
        lock,
        substats,
    })
}

fn unknown(what: &'static str, text: &str) -> ParseError {
    ParseError::UnknownName { what, text: text.to_string() }
}

/// Fix the digit misreads Windows OCR makes on the game font, then keep only
/// what a number needs: `"14.O%"` → `"14.0%"`, `"+2O"` → `"20"`.
pub fn normalize_number(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'O' | 'o' => '0',
            'l' | 'I' | '|' => '1',
            c => c,
        })
        .filter(|c| c.is_ascii_digit() || matches!(c, '.' | '%'))
        .collect()
}

/// `(value, had_percent_sign)`
fn parse_value(what: &'static str, s: &str) -> Result<(f64, bool), ParseError> {
    let n = normalize_number(s);
    let percent = n.ends_with('%');
    n.trim_end_matches('%')
        .parse::<f64>()
        .map(|v| (v, percent))
        .map_err(|_| ParseError::BadNumber { what, text: s.to_string() })
}

/// HP/ATK/DEF come in flat and percent flavours; the label is the same, the
/// `%` on the value tells them apart.
fn stat_key(what: &'static str, label: &str, percent: bool) -> Result<String, ParseError> {
    let key = vocab::snap_stat(label).ok_or_else(|| unknown(what, label))?;
    Ok(if percent && matches!(key, "hp" | "atk" | "def") {
        format!("{key}_")
    } else {
        key.to_string()
    })
}

fn parse_level(s: &str) -> Result<u8, ParseError> {
    let n = normalize_number(s);
    match n.parse::<u8>() {
        Ok(level) if level <= 20 => Ok(level),
        _ => Err(ParseError::BadLevel(s.to_string())),
    }
}

fn parse_substat(line: &str, rarity: u8) -> Result<Substat, ParseError> {
    let cleaned = line.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let (label, value) = cleaned
        .rsplit_once('+')
        .ok_or_else(|| ParseError::BadNumber { what: "substat", text: line.to_string() })?;
    let (value, percent) = parse_value("substat value", value)?;
    let key = stat_key("substat", label, percent)?;
    if !plausible_substat(&key, value, rarity) {
        return Err(ParseError::ImplausibleValue { key, value, rarity });
    }
    Ok(Substat { key, value })
}

/// `"Equipped: Xiangling"` → `"Xiangling"`. Unknown names (the Traveler's
/// player-chosen name, or a misread) become `""` with a warning rather than
/// blocking the artifact.
fn parse_equipped(s: &str) -> String {
    let s = s.trim();
    let rest = match s.to_ascii_lowercase().find("equipped") {
        Some(i) => &s[i + "equipped".len()..],
        None => s,
    };
    let name = rest.trim_start_matches(|c: char| c == ':' || c.is_whitespace()).trim();
    if name.is_empty() {
        return String::new();
    }
    match vocab::snap_character(name) {
        Some(key) => key.to_string(),
        None => {
            log::warn!("unknown equipped character {name:?}; leaving location empty");
            String::new()
        }
    }
}

/// Number of yellow star blobs along the star row.
pub fn rarity_from_stars(panel: &RgbaImage) -> u8 {
    let y = layout::STAR_ROW_Y;
    let (x0, x1) = layout::STAR_X_RANGE;
    if y >= panel.height() {
        return 0;
    }
    let mut stars = 0u8;
    let mut run = 0u32;
    for x in x0..x1.min(panel.width()) {
        let [r, g, b, _] = panel.get_pixel(x, y).0;
        let yellow = r >= 200 && g >= 150 && b <= 120;
        if yellow {
            run += 1;
        } else {
            if run >= 6 {
                stars += 1;
            }
            run = 0;
        }
    }
    if run >= 6 {
        stars += 1;
    }
    stars
}

/// The padlock glyph is coral (`~(254,138,117)`) when locked and grey when
/// not. On the fixture the glyph covers ~23% of the box; grey scores 0.
pub fn is_locked(panel: &RgbaImage) -> bool {
    let r = layout::LOCK;
    let (mut coral, mut total) = (0u32, 0u32);
    for y in r.y..(r.y + r.h).min(panel.height()) {
        for x in r.x..(r.x + r.w).min(panel.width()) {
            let [rr, g, b, _] = panel.get_pixel(x, y).0;
            total += 1;
            if rr >= 200 && g <= 170 && b <= 150 && rr > g.saturating_add(60) {
                coral += 1;
            }
        }
    }
    total > 0 && coral as f32 / total as f32 >= 0.08
}

/// Per-roll values, lowest to highest. 4★ rolls are 0.8× the 5★ ones.
fn roll_values(key: &str, rarity: u8) -> Option<[f64; 4]> {
    let five: [f64; 4] = match key {
        "hp" => [209.13, 239.00, 268.88, 298.75],
        "atk" => [13.62, 15.56, 17.51, 19.45],
        "def" => [16.20, 18.52, 20.83, 23.15],
        "hp_" | "atk_" => [4.08, 4.66, 5.25, 5.83],
        "def_" => [5.10, 5.83, 6.56, 7.29],
        "eleMas" => [16.32, 18.65, 20.98, 23.31],
        "enerRech_" => [4.53, 5.18, 5.83, 6.48],
        "critRate_" => [2.72, 3.11, 3.50, 3.89],
        "critDMG_" => [5.44, 6.22, 6.99, 7.77],
        _ => return None,
    };
    match rarity {
        5 => Some(five),
        4 => Some(five.map(|v| v * 0.8)),
        _ => None,
    }
}

/// Can `value` be the displayed sum of 1–6 rolls of this substat at this
/// rarity? Percent stats display one decimal, flat stats an integer, so the
/// tolerance is half a display unit. Rarities without a table are accepted.
pub fn plausible_substat(key: &str, value: f64, rarity: u8) -> bool {
    let Some(rolls) = roll_values(key, rarity) else {
        return true;
    };
    if value <= 0.0 {
        return false;
    }
    let tolerance = if key.ends_with('_') { 0.051 } else { 0.51 };
    fn search(rolls: &[f64; 4], start: usize, left: u8, sum: f64, value: f64, tol: f64) -> bool {
        if (sum - value).abs() <= tol && left < MAX_ROLLS {
            return true;
        }
        if left == 0 || sum > value + tol {
            return false;
        }
        (start..4).any(|i| search(rolls, i, left - 1, sum + rolls[i], value, tol))
    }
    const MAX_ROLLS: u8 = 6;
    search(&rolls, 0, MAX_ROLLS, 0.0, value, tolerance)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> RgbaImage {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
        image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
    }

    /// Raw strings Windows OCR produced for the fixture in the spike, warts included.
    fn storm_cage_text() -> PanelText {
        PanelText {
            name: "Storm Cage".into(),
            slot: "Sands of Eon".into(),
            main_label: "Energy Recharge".into(),
            main_value: "51.8%".into(),
            level: "+20".into(),
            subs: [
                "CRIT Rate+6.6%".into(),
                "Hp+4.l%".into(),
                "ATK+49".into(),
                "CRIT DMG+14.O%".into(),
            ],
            set: "Emblem of Severed Fate:".into(),
            equipped: "Equipped: Xiangling".into(),
        }
    }

    fn sub(key: &str, value: f64) -> Substat {
        Substat { key: key.into(), value }
    }

    #[test]
    fn storm_cage_fixture_text_parses() {
        let artifact = parse(&storm_cage_text(), &fixture()).unwrap();
        assert_eq!(
            artifact,
            Artifact {
                set_key: "EmblemOfSeveredFate".into(),
                slot_key: "sands".into(),
                level: 20,
                rarity: 5,
                main_stat_key: "enerRech_".into(),
                location: "Xiangling".into(),
                lock: true,
                substats: vec![
                    sub("critRate_", 6.6),
                    sub("hp_", 4.1),
                    sub("atk", 49.0),
                    sub("critDMG_", 14.0),
                ],
            }
        );
    }

    #[test]
    fn normalizes_ocr_digits() {
        assert_eq!(normalize_number("14.O%"), "14.0%");
        assert_eq!(normalize_number("+2O"), "20");
        assert_eq!(normalize_number("4.l%"), "4.1%");
        assert_eq!(parse_substat("• Hp+4.l%", 5), Ok(sub("hp_", 4.1)));
    }

    #[test]
    fn level_parses_plus_prefix() {
        assert_eq!(parse_level("+20"), Ok(20));
        assert_eq!(parse_level("+0"), Ok(0));
        assert_eq!(parse_level("+21"), Err(ParseError::BadLevel("+21".into())));
        assert_eq!(parse_level("x"), Err(ParseError::BadLevel("x".into())));
    }

    #[test]
    fn three_substats_shift_the_set_name_up() {
        let mut text = storm_cage_text();
        text.subs[3] = "Emblem of Severed Fate:".into();
        text.set = "2-Piece Set: Energy Recharge".into();
        let artifact = parse(&text, &fixture()).unwrap();
        assert_eq!(artifact.substats.len(), 3);
        assert_eq!(artifact.set_key, "EmblemOfSeveredFate");
    }

    #[test]
    fn unequipped_is_empty_location() {
        let mut text = storm_cage_text();
        text.equipped = String::new();
        assert_eq!(parse(&text, &fixture()).unwrap().location, "");
    }

    #[test]
    fn unknown_character_is_empty_location() {
        assert_eq!(parse_equipped("Equipped: Aether"), "");
        assert_eq!(parse_equipped("Equipped Xiangting"), "Xiangling");
    }

    #[test]
    fn implausible_substat_rejected() {
        let mut text = storm_cage_text();
        text.subs[0] = "CRIT Rate+6.5%".into();
        assert_eq!(
            parse(&text, &fixture()),
            Err(ParseError::ImplausibleValue { key: "critRate_".into(), value: 6.5, rarity: 5 })
        );
    }

    #[test]
    fn plausibility_follows_roll_tables() {
        assert!(plausible_substat("critRate_", 3.9, 5)); // one high roll
        assert!(plausible_substat("critRate_", 23.3, 5)); // six high rolls
        assert!(!plausible_substat("critRate_", 27.2, 5)); // seven rolls
        assert!(plausible_substat("atk", 49.0, 5)); // 13.62+15.56+19.45
        assert!(plausible_substat("critRate_", 2.2, 4)); // 4★ single low roll
        assert!(!plausible_substat("critRate_", 2.7, 4)); // between 4★ values
        assert!(plausible_substat("anemo_dmg_", 99.0, 5)); // no table → accepted
        assert!(plausible_substat("critRate_", 99.0, 3)); // no 3★ table → accepted
    }

    #[test]
    fn flat_main_stat_has_no_underscore() {
        assert_eq!(stat_key("main stat", "ATK", false), Ok("atk".into()));
        assert_eq!(stat_key("main stat", "HP", true), Ok("hp_".into()));
        assert_eq!(stat_key("main stat", "Energy Recharge", true), Ok("enerRech_".into()));
        assert_eq!(stat_key("main stat", "Elemental Mastery", false), Ok("eleMas".into()));
    }

    #[test]
    fn rarity_from_fixture_is_5() {
        assert_eq!(rarity_from_stars(&fixture()), 5);
    }

    #[test]
    fn lock_from_fixture_is_true() {
        assert!(is_locked(&fixture()));
    }
}
```


---

### Task 4: Store

**Files:**
- Create: `crates/ocr-core/src/store.rs`

**Interfaces:**
- Consumes `model::*`.
- Produces `store::Store::load(path: &Path) -> Result<Store, StoreError>` (missing file → empty store), `Store::upsert(&mut self, a: Artifact) -> Upsert` (`Upsert::{Inserted, Duplicate}`), `Store::save(&self, path: &Path) -> Result<(), StoreError>`, `Store::len()`.

Tests: `insert_then_duplicate`, `same_stats_different_location_are_distinct`, `load_missing_file_is_empty`, `save_writes_good_header`, `extra_fields_survive_load_save`.

Steps (done): tests → fail → implement → pass → commit `feat(core): GOOD store with exact-match dedup`.

---

- [x] **Done** — commit `99451c8`. Final code:

`crates/ocr-core/src/store.rs`:

```rust
//! The GOOD file on disk, with exact-match dedup.

use crate::model::{Artifact, GoodFile};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("read {path}: {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("parse {path}: {source}")]
    Parse {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("write {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upsert {
    Inserted,
    Duplicate,
}

#[derive(Debug, Clone, Default)]
pub struct Store {
    file: GoodFile,
}

impl Default for GoodFile {
    fn default() -> Self {
        Self::empty()
    }
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// A missing file is an empty store. Unknown top-level fields of an
    /// existing file (a Genshin Optimizer export, say) are kept.
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        let display = path.display().to_string();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::new()),
            Err(source) => return Err(StoreError::Read { path: display, source }),
        };
        let file = serde_json::from_str(&text).map_err(|source| StoreError::Parse { path: display, source })?;
        Ok(Self { file })
    }

    /// Exact match on every field, `location` included, is a duplicate.
    pub fn upsert(&mut self, artifact: Artifact) -> Upsert {
        if self.file.artifacts.contains(&artifact) {
            Upsert::Duplicate
        } else {
            self.file.artifacts.push(artifact);
            Upsert::Inserted
        }
    }

    /// Writes via a temp file + rename so a crash mid-write cannot truncate
    /// the user's collection.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let display = path.display().to_string();
        let write_err = |source| StoreError::Write { path: display.clone(), source };
        let mut file = self.file.clone();
        file.source = GoodFile::SOURCE.into();
        let json = serde_json::to_string_pretty(&file).expect("GoodFile always serializes");
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(write_err)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(write_err)?;
        std::fs::rename(&tmp, path).map_err(write_err)
    }

    pub fn len(&self) -> usize {
        self.file.artifacts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.file.artifacts.is_empty()
    }

    pub fn artifacts(&self) -> &[Artifact] {
        &self.file.artifacts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Substat;
    use std::path::PathBuf;

    fn piece(location: &str) -> Artifact {
        Artifact {
            set_key: "EmblemOfSeveredFate".into(),
            slot_key: "sands".into(),
            level: 20,
            rarity: 5,
            main_stat_key: "enerRech_".into(),
            location: location.into(),
            lock: true,
            substats: vec![Substat { key: "critRate_".into(), value: 6.6 }],
        }
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ocr-core-store-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("out.good.json")
    }

    #[test]
    fn insert_then_duplicate() {
        let mut store = Store::new();
        assert_eq!(store.upsert(piece("Xiangling")), Upsert::Inserted);
        assert_eq!(store.upsert(piece("Xiangling")), Upsert::Duplicate);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn same_stats_different_location_are_distinct() {
        let mut store = Store::new();
        store.upsert(piece("Xiangling"));
        assert_eq!(store.upsert(piece("")), Upsert::Inserted);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn load_missing_file_is_empty() {
        let store = Store::load(Path::new("Z:/definitely/not/here.json")).unwrap();
        assert!(store.is_empty());
    }

    #[test]
    fn save_writes_good_header_and_reloads() {
        let path = temp_path("roundtrip");
        let mut store = Store::new();
        store.upsert(piece("Xiangling"));
        store.save(&path).unwrap();

        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["format"], "GOOD");
        assert_eq!(json["version"], 2);
        assert_eq!(json["source"], "OpenCollectionReader");

        let reloaded = Store::load(&path).unwrap();
        assert_eq!(reloaded.artifacts(), store.artifacts());
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn extra_fields_survive_load_save() {
        let path = temp_path("extra");
        std::fs::write(
            &path,
            r#"{"format":"GOOD","version":2,"source":"Genshin Optimizer",
                "characters":[{"key":"Xiangling","level":90}],"artifacts":[]}"#,
        )
        .unwrap();
        let mut store = Store::load(&path).unwrap();
        store.upsert(piece("Xiangling"));
        store.save(&path).unwrap();
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["characters"][0]["key"], "Xiangling");
        assert_eq!(json["artifacts"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn load_rejects_bad_json() {
        let path = temp_path("bad");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(matches!(Store::load(&path), Err(StoreError::Parse { .. })));
    }
}
```


---

### Task 5: Detect

**Files:**
- Create: `crates/ocr-core/src/detect.rs`

**Interfaces:**
- Consumes `layout::HEADER_ANCHORS`.
- Produces `detect::Detector::new()`, `Detector::observe(&mut self, panel: &RgbaImage) -> Option<RgbaImage>` (returns the panel to OCR when stable-and-new), `detect::hash_panel(&RgbaImage) -> u64`, `detect::header_is_artifact(&RgbaImage) -> bool`.

Tests: `same_panel_emits_once_after_two_samples`, `changed_panel_emits_again`, `non_artifact_header_never_emits`, `fixture_header_is_artifact`.

Steps (done): tests → fail → implement → pass → commit `feat(core): panel change detection`.

---

- [x] **Done** — commit `99451c8`. Final code:

`crates/ocr-core/src/detect.rs`:

```rust
//! Decide when a *new* artifact panel is on screen, so OCR runs once per
//! artifact the player clicks instead of once per frame.

use crate::layout;
use image::RgbaImage;

/// Consecutive identical samples before a panel counts as settled. At 10
/// samples/s this is a 200ms hold, longer than the game's panel animation.
const STABLE_SAMPLES: u8 = 2;

#[derive(Debug, Default)]
pub struct Detector {
    /// Hash of the panel most recently handed to OCR.
    last_emitted: Option<u64>,
    /// Candidate hash and how many consecutive samples have matched it.
    pending: Option<(u64, u8)>,
}

impl Detector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one panel crop per sample. Returns the panel when its header
    /// looks like an artifact, it has held still for [`STABLE_SAMPLES`], and
    /// it differs from the last one emitted.
    pub fn observe(&mut self, panel: &RgbaImage) -> Option<RgbaImage> {
        if !header_is_artifact(panel) {
            self.pending = None;
            return None;
        }
        let hash = hash_panel(panel);
        if self.last_emitted == Some(hash) {
            self.pending = None;
            return None;
        }
        let seen = match self.pending {
            Some((pending, seen)) if pending == hash => seen + 1,
            _ => 1,
        };
        if seen < STABLE_SAMPLES {
            self.pending = Some((hash, seen));
            return None;
        }
        self.pending = None;
        self.last_emitted = Some(hash);
        Some(panel.clone())
    }

    /// Forget the last emitted panel, e.g. after capture restarts.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// FNV-1a over every fourth pixel's RGB. Cheap enough to run per sample.
pub fn hash_panel(panel: &RgbaImage) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    for px in panel.pixels().step_by(4) {
        for &channel in &px.0[..3] {
            hash ^= u64::from(channel);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    hash
}

/// Every header anchor must be warm (5★) or purple (4★) and the body anchor
/// must be cream. The blurred inventory behind an empty panel slot fails
/// one or the other.
pub fn header_is_artifact(panel: &RgbaImage) -> bool {
    let pixel = |(x, y): (u32, u32)| -> Option<[u8; 3]> {
        (x < panel.width() && y < panel.height()).then(|| {
            let [r, g, b, _] = panel.get_pixel(x, y).0;
            [r, g, b]
        })
    };
    let header_ok = layout::HEADER_ANCHORS.iter().all(|&at| {
        pixel(at).is_some_and(|[r, g, b]| is_warm(r, g, b) || is_purple(r, g, b))
    });
    let body_ok = pixel(layout::BODY_ANCHOR).is_some_and(|[r, g, b]| is_cream(r, g, b));
    header_ok && body_ok
}

/// Orange through dark brown: the 5★ header gradient runs from
/// `(187,104,50)` at the title strip down to `(114,88,83)`.
fn is_warm(r: u8, g: u8, b: u8) -> bool {
    r >= 100 && r > g && g > b && r - b >= 25
}

fn is_purple(r: u8, g: u8, b: u8) -> bool {
    b >= 120 && b > r && b > g.saturating_add(30)
}

/// The body background, `(236,229,216)` on the fixture.
fn is_cream(r: u8, g: u8, b: u8) -> bool {
    r >= 215 && g >= 205 && b >= 190 && r >= g && g >= b
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn fixture() -> RgbaImage {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
        image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
    }

    fn altered_fixture() -> RgbaImage {
        let mut img = fixture();
        for y in 400..420 {
            for x in 100..150 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        img
    }

    #[test]
    fn fixture_header_is_artifact() {
        assert!(header_is_artifact(&fixture()));
        assert!(!header_is_artifact(&RgbaImage::from_pixel(503, 849, Rgba([255, 255, 255, 255]))));
        assert!(is_purple(155, 109, 200));
        assert!(is_warm(187, 104, 50) && is_warm(114, 88, 83));
        assert!(!is_warm(236, 229, 216) && is_cream(236, 229, 216));
    }

    #[test]
    fn hash_changes_with_content() {
        assert_ne!(hash_panel(&fixture()), hash_panel(&altered_fixture()));
        assert_eq!(hash_panel(&fixture()), hash_panel(&fixture()));
    }

    #[test]
    fn same_panel_emits_once_after_two_samples() {
        let mut d = Detector::new();
        let panel = fixture();
        assert!(d.observe(&panel).is_none());
        assert!(d.observe(&panel).is_some());
        assert!(d.observe(&panel).is_none());
        assert!(d.observe(&panel).is_none());
    }

    #[test]
    fn changed_panel_emits_again() {
        let mut d = Detector::new();
        let a = fixture();
        let b = altered_fixture();
        d.observe(&a);
        assert!(d.observe(&a).is_some());
        assert!(d.observe(&b).is_none());
        assert!(d.observe(&b).is_some());
        assert!(d.observe(&b).is_none());
    }

    #[test]
    fn flicker_does_not_emit() {
        let mut d = Detector::new();
        let a = fixture();
        let b = altered_fixture();
        assert!(d.observe(&a).is_none());
        assert!(d.observe(&b).is_none());
        assert!(d.observe(&a).is_none());
        assert!(d.observe(&a).is_some());
    }

    #[test]
    fn non_artifact_header_never_emits() {
        let mut d = Detector::new();
        let blank = RgbaImage::from_pixel(503, 849, Rgba([40, 40, 40, 255]));
        for _ in 0..4 {
            assert!(d.observe(&blank).is_none());
        }
    }

    #[test]
    fn reset_allows_the_same_panel_again() {
        let mut d = Detector::new();
        let panel = fixture();
        d.observe(&panel);
        assert!(d.observe(&panel).is_some());
        d.reset();
        d.observe(&panel);
        assert!(d.observe(&panel).is_some());
    }
}
```


---

### Task 6: Capture + pipeline

**Files:**
- Create: `crates/ocr-core/src/capture.rs`, `crates/ocr-core/src/pipeline.rs`
- Delete: `crates/spike/`

**Interfaces:**
- Produces `capture::run_capture(stop: Arc<AtomicBool>, interval: Duration, on_panel: Box<dyn FnMut(RgbaImage) + Send>) -> Result<(), CaptureError>` (blocks until stop or window closed; `CaptureError::WindowNotFound` when the game is not running).
- Produces `pipeline::Config { output: PathBuf, input: Option<PathBuf>, rejects_dir: PathBuf }`, `pipeline::State::{Searching, Watching, Stopped}`, `pipeline::Event::{Status{state,detail}, ArtifactLogged{name,artifact,session_count,total_count}, Duplicate{name,artifact}, Rejected{reason,reject_path}}` (all `Serialize`), `pipeline::start(cfg, sink: impl Fn(Event) + Send + 'static) -> Result<Handle, PipelineError>`, `Handle::stop(self)`.

Tests: manual — run the pipeline from a temporary example against the live game; observe `ArtifactLogged` for Storm Cage and the GOOD file on disk.

Steps (done): implement → manual run (Storm Cage logged live, 117ms panel→disk) → delete spike → commit `feat(core): capture and pipeline; remove spike`.

- [x] **Done** — commit `(this commit)`. Final code:

`crates/ocr-core/src/capture.rs`:

```rust
//! Frames from the game window via Windows Graphics Capture, cropped to the
//! artifact panel. The same API OBS uses: no input, no hooks, no memory.

use crate::layout;
use image::RgbaImage;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use thiserror::Error;
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

pub const WINDOW_TITLE: &str = "Genshin Impact";
const SUPPORTED: (i32, i32) = (1920, 1080);

#[derive(Debug, Error)]
pub enum CaptureError {
    #[error("game window not found (looking for a title containing {WINDOW_TITLE:?})")]
    WindowNotFound,
    #[error("game window is {0}x{1}; v1 supports 1920x1080 borderless only")]
    UnsupportedSize(i32, i32),
    #[error("capture failed: {0}")]
    Failed(String),
}

/// Receives one panel crop per sample.
pub type PanelSink = Box<dyn FnMut(RgbaImage) + Send>;

struct Flags {
    stop: Arc<AtomicBool>,
    on_panel: PanelSink,
}

struct Handler {
    stop: Arc<AtomicBool>,
    on_panel: PanelSink,
    scratch: Vec<u8>,
    warned_size: bool,
}

impl GraphicsCaptureApiHandler for Handler {
    type Flags = Flags;
    type Error = Box<dyn std::error::Error + Send + Sync>;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self {
            stop: ctx.flags.stop,
            on_panel: ctx.flags.on_panel,
            scratch: Vec::new(),
            warned_size: false,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame<'_>,
        control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        if self.stop.load(Ordering::Relaxed) {
            control.stop();
            return Ok(());
        }
        let p = layout::PANEL;
        if frame.width() < p.x + p.w || frame.height() < p.y + p.h {
            if !self.warned_size {
                log::warn!(
                    "frame is {}x{}, smaller than the panel needs; is the game still 1920x1080?",
                    frame.width(),
                    frame.height()
                );
                self.warned_size = true;
            }
            return Ok(());
        }
        let panel = {
            let fb = frame.buffer_crop(p.x, p.y, p.x + p.w, p.y + p.h)?;
            let bytes = fb.as_nopadding_buffer(&mut self.scratch);
            RgbaImage::from_raw(p.w, p.h, bytes.to_vec())
        };
        match panel {
            Some(img) => (self.on_panel)(img),
            None => log::error!("panel buffer had the wrong length"),
        }
        Ok(())
    }

    fn on_closed(&mut self) -> Result<(), Self::Error> {
        log::info!("game window closed");
        Ok(())
    }
}

/// Blocks until `stop` is set or the game window closes. Every sample of the
/// panel region (at most one per `interval`) goes to `on_panel`.
pub fn run_capture(
    stop: Arc<AtomicBool>,
    interval: Duration,
    on_panel: PanelSink,
) -> Result<(), CaptureError> {
    let window = Window::from_contains_name(WINDOW_TITLE).map_err(|_| CaptureError::WindowNotFound)?;
    let failed = |e: windows_capture::window::Error| CaptureError::Failed(e.to_string());
    let size = (window.width().map_err(failed)?, window.height().map_err(failed)?);
    if size != SUPPORTED {
        return Err(CaptureError::UnsupportedSize(size.0, size.1));
    }
    log::info!("capturing {:?} ({}x{})", window.title().unwrap_or_default(), size.0, size.1);
    let settings = Settings::new(
        window,
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::WithoutBorder,
        SecondaryWindowSettings::Default,
        MinimumUpdateIntervalSettings::Custom(interval),
        DirtyRegionSettings::Default,
        ColorFormat::Rgba8,
        Flags { stop, on_panel },
    );
    Handler::start(settings).map_err(|e| CaptureError::Failed(format!("{e:?}")))
}
```

`crates/ocr-core/src/pipeline.rs`:

```rust
//! Wires `capture → detect → ocr → parse → store` on a background thread and
//! reports through [`Event`]s. The only entry point a UI needs.

use crate::capture::{self, CaptureError, PanelSink};
use crate::detect::Detector;
use crate::model::Artifact;
use crate::ocr::{self, PanelText, WindowsOcr};
use crate::parse;
use crate::store::{Store, Upsert};
use image::RgbaImage;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Panel samples per second come from this; OCR only runs on change.
pub const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const RETRY_DELAY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct Config {
    /// GOOD file to write after every accepted artifact.
    pub output: PathBuf,
    /// Existing GOOD file to merge into. Defaults to `output` if it exists.
    pub input: Option<PathBuf>,
    /// Where panels that failed to parse are saved for inspection.
    pub rejects_dir: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Searching,
    Watching,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Event {
    Status {
        state: State,
        detail: String,
    },
    ArtifactLogged {
        name: String,
        artifact: Artifact,
        session_count: usize,
        total_count: usize,
    },
    Duplicate {
        name: String,
        artifact: Artifact,
    },
    Rejected {
        reason: String,
        reject_path: Option<PathBuf>,
    },
}

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error(transparent)]
    Store(#[from] crate::store::StoreError),
    #[error(transparent)]
    Ocr(#[from] crate::ocr::OcrError),
    #[error("pipeline thread failed to start")]
    ThreadStart,
}

type Sink = Box<dyn Fn(Event) + Send + Sync>;

pub struct Handle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Handle {
    /// Signals the pipeline to stop and waits for it (at most one sample
    /// interval plus whatever OCR is in flight).
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts the pipeline. Returns once the store is loaded and the OCR engine
/// is up, so those failures surface here rather than in the log alone.
pub fn start(cfg: Config, sink: impl Fn(Event) + Send + Sync + 'static) -> Result<Handle, PipelineError> {
    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), PipelineError>>();
    let thread_stop = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("ocr-pipeline".into())
        .spawn(move || {
            // WinRT objects are created on the thread that uses them.
            let init = || -> Result<Session, PipelineError> {
                let store = Store::load(cfg.input.as_deref().unwrap_or(&cfg.output))?;
                log::info!("store has {} artifacts", store.len());
                let ocr = WindowsOcr::new()?;
                Ok(Session {
                    cfg,
                    store,
                    ocr,
                    detector: Detector::new(),
                    session_count: 0,
                    state: State::Searching,
                    sink: Box::new(sink),
                })
            };
            match init() {
                Ok(session) => {
                    let _ = ready_tx.send(Ok(()));
                    run(session, thread_stop);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            }
        })
        .map_err(|_| PipelineError::ThreadStart)?;
    ready_rx.recv().map_err(|_| PipelineError::ThreadStart)??;
    Ok(Handle { stop, thread: Some(thread) })
}

struct Session {
    cfg: Config,
    store: Store,
    ocr: WindowsOcr,
    detector: Detector,
    session_count: usize,
    state: State,
    sink: Sink,
}

impl Session {
    fn set_state(&mut self, state: State, detail: impl Into<String>) {
        let detail = detail.into();
        if self.state != state {
            log::info!("{state:?}: {detail}");
        }
        self.state = state;
        (self.sink)(Event::Status { state, detail });
    }

    fn on_panel(&mut self, sample: RgbaImage) {
        if self.state != State::Watching {
            self.set_state(State::Watching, "Watching Genshin Impact (1920x1080)");
        }
        let Some(panel) = self.detector.observe(&sample) else {
            return;
        };
        let started = Instant::now();
        let text = match ocr::read_panel(&self.ocr, &panel) {
            Ok(text) => text,
            Err(e) => return self.reject(format!("ocr: {e}"), &panel),
        };
        log::debug!("panel text: {text:?}");
        let artifact = match parse::parse(&text, &panel) {
            Ok(artifact) => artifact,
            Err(e) => return self.reject(format!("{e} — text: {text:?}"), &panel),
        };
        match self.store.upsert(artifact.clone()) {
            Upsert::Inserted => {
                if let Err(e) = self.store.save(&self.cfg.output) {
                    log::error!("save failed: {e}");
                    (self.sink)(Event::Rejected { reason: format!("save failed: {e}"), reject_path: None });
                    return;
                }
                self.session_count += 1;
                log::info!(
                    "logged {} {} {} +{} [{} total] in {}ms",
                    text.name,
                    artifact.slot_key,
                    artifact.main_stat_key,
                    artifact.level,
                    self.store.len(),
                    started.elapsed().as_millis()
                );
                (self.sink)(Event::ArtifactLogged {
                    name: text.name,
                    artifact,
                    session_count: self.session_count,
                    total_count: self.store.len(),
                });
            }
            Upsert::Duplicate => {
                log::info!("duplicate {} {} (already in file)", text.name, artifact.slot_key);
                (self.sink)(Event::Duplicate { name: text.name, artifact });
            }
        }
    }

    fn reject(&mut self, reason: String, panel: &RgbaImage) {
        let reject_path = save_reject(&self.cfg.rejects_dir, panel);
        log::warn!("rejected: {reason}");
        (self.sink)(Event::Rejected { reason, reject_path });
    }
}

fn save_reject(dir: &Path, panel: &RgbaImage) -> Option<PathBuf> {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis();
    let path = dir.join(format!("{millis}.png"));
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|()| panel.save(&path).map_err(std::io::Error::other)) {
        log::error!("could not save reject to {}: {e}", path.display());
        return None;
    }
    Some(path)
}

fn lock(s: &Mutex<Session>) -> MutexGuard<'_, Session> {
    s.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run(session: Session, stop: Arc<AtomicBool>) {
    let session = Arc::new(Mutex::new(session));

    while !stop.load(Ordering::Relaxed) {
        let on_panel: PanelSink = {
            let session = Arc::clone(&session);
            Box::new(move |panel| lock(&session).on_panel(panel))
        };
        match capture::run_capture(Arc::clone(&stop), SAMPLE_INTERVAL, on_panel) {
            Ok(()) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let mut s = lock(&session);
                s.detector.reset();
                s.set_state(State::Searching, "Game window closed — waiting for it to come back");
            }
            Err(CaptureError::WindowNotFound) => {
                lock(&session).set_state(State::Searching, "Game not found — is Genshin Impact running?");
            }
            Err(e) => {
                log::error!("{e}");
                lock(&session).set_state(State::Searching, e.to_string());
            }
        }
        sleep_unless_stopped(&stop, RETRY_DELAY);
    }
    lock(&session).set_state(State::Stopped, "Stopped");
}

fn sleep_unless_stopped(stop: &AtomicBool, total: Duration) {
    let step = Duration::from_millis(100);
    let deadline = Instant::now() + total;
    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(step);
    }
}

// Keep the type reachable for docs and downstream logging even though the
// UI never constructs one.
#[allow(dead_code)]
fn _panel_text_is_public(_: PanelText) {}
```

`crates/ocr-core/examples/run.rs`:

```rust
//! Manual end-to-end check against the live game.
//!
//!   cargo run -p ocr-core --example run -- <output.good.json> <seconds>
//!
//! Open Bag → Artifacts in game, click a few pieces, watch the events.

use ocr_core::pipeline::{Config, Event, start};
use std::path::PathBuf;
use std::time::Duration;

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Debug
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("[{}][{}] {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

fn main() {
    let mut args = std::env::args().skip(1);
    let output = PathBuf::from(args.next().unwrap_or_else(|| "out.good.json".into()));
    let seconds: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(20);

    log::set_logger(&StderrLogger).expect("logger");
    log::set_max_level(log::LevelFilter::Debug);

    let cfg = Config { output, input: None, rejects_dir: PathBuf::from("rejects") };
    let handle = match start(cfg, |event: Event| println!("EVENT {}", serde_json::to_string(&event).unwrap())) {
        Ok(handle) => handle,
        Err(e) => {
            eprintln!("start failed: {e}");
            std::process::exit(1);
        }
    };
    std::thread::sleep(Duration::from_secs(seconds));
    handle.stop();
    println!("stopped");
}
```
