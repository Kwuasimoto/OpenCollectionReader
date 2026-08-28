# OpenCollectionReader — v1 Design

Date: 2026-08-28
Status: approved

## Purpose

Passive Genshin Impact artifact logger. The player opens Bag → Artifacts and
clicks through their inventory. The app watches the artifact detail panel on
screen, OCRs each new panel, and upserts the artifact into a GOOD-format JSON
file for import into Genshin Optimizer.

The app never sends input to the game. It reads the screen through Windows
Graphics Capture — the same API OBS uses. This keeps it inside Genshin's ToS,
which forbids automated keystrokes and mouse movement.

## Constraints

- Windows 10/11 only.
- v1 supports exactly: 1920×1080, borderless windowed, English client.
- Artifacts only. No weapons, no characters.
- Rust core. Tauri 2 shell. React + TypeScript + Tailwind frontend.
- No input injection, no process hooking, no memory reading. Ever.

## Architecture

Cargo workspace:

- `crates/core` — library crate. The whole pipeline. Zero UI knowledge.
- `src-tauri` — Tauri app. Thin shell: starts the pipeline on a background
  thread, forwards events to the webview, hosts the log plugin.
- `src/` — React frontend.

Pipeline: `capture → detect → ocr → parse → store`

### capture

Finds the Genshin window by title and starts a Windows Graphics Capture
session via the `windows-capture` crate. Delivers RGBA frames at ≤10/s.
Emits `Status::GameNotFound` when the window is missing and retries every 2s.

### detect

Crops the panel region (constants for 1080p), hashes the crop. Emits a
`PanelImage` only when the hash differs from the last emitted one and has
been identical for 2 consecutive samples.

### ocr

```rust
trait TextRecognizer {
    fn recognize(&self, img: &RgbaImage) -> Result<Vec<Line>, OcrError>;
}
struct Line { text: String, bbox: Rect }
```

One implementation: `WindowsOcr` over `Windows.Media.Ocr`. The image is
upscaled 2× before recognition.

### parse

`fn parse(lines: &[Line], img: &RgbaImage) -> Result<Artifact, ParseError>`

- Name, slot, main stat name/value, level, substats, set name, and equipped
  character come from OCR lines, located by vertical position.
- Rarity: count of yellow star blobs in the star row.
- Lock: red-pixel ratio in the lock icon region.
- Every name is fuzzy-snapped to the vocab (Jaro-Winkler, threshold 0.85).
  Below threshold → `ParseError::UnknownName`.
- Substat values are validated against roll tables.
  Invalid → `ParseError::ImplausibleValue`.

### store

Loads the `--input` GOOD file if present.
`upsert(artifact) -> Upsert::Inserted | Upsert::Duplicate`.
Exact-match dedup on all fields including `location`.
Writes the output file after every insert.

Output shape:

```json
{ "format": "GOOD", "version": 2, "source": "OpenCollectionReader", "artifacts": [] }
```

### vocab

Static tables: display name → GOOD key. Sets (~60), characters (~100),
slots (5), stats (13). Generated once from Genshin Optimizer's key lists and
committed as Rust constants.

## Data model (GOOD artifact)

```json
{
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
    { "key": "atk", "value": 49 },
    { "key": "critDMG_", "value": 14.0 }
  ]
}
```

`location` is `""` when unequipped.

## Events (core → shell → frontend)

- `status` — `{ state: Searching | Watching | Stopped, detail: string }`
- `artifact-logged` — `{ artifact, sessionCount, totalCount }`
- `artifact-duplicate` — `{ artifact }`
- `parse-rejected` — `{ reason, rejectPath }`
- Log lines via `tauri-plugin-log` with Webview and file targets.

## GUI (one window)

1. Status line: `Watching Genshin Impact (1920×1080)` / `Game not found — retrying`.
2. Counters: logged this session / total in file.
3. Last artifact card: name, slot, main stat, substats, equipped-to.
4. Log pane: live tail of the log file, warn/error highlighted.
5. Controls: output file picker, Start/Stop, Open rejects folder.

Always-on-top is a toggle.

## Error handling

- Each module has its own error enum (`thiserror`). No panics on bad input.
- Parse failures are non-fatal: raw OCR lines logged at WARN, panel PNG saved
  to `rejects/<timestamp>.png`, pipeline continues.
- Fatal: capture init failure, OCR engine unavailable (no English language
  pack). Surfaced in the status line and log with a plain-language message.

## Testing

- `parse`: unit tests on fixture line lists (including the Storm Cage panel)
  and edge cases: 4★, unequipped, unlocked, 3 substats.
- `store`: unit tests on fixture GOOD files: insert, duplicate, preserves
  unrelated entries.
- `ocr`: integration test on `fixtures/storm-cage.png`, skipped when the OCR
  engine is unavailable.
- `detect`: same image twice → one emit; two different images → two emits.
- `capture`: manual.

## Out of scope for v1

Other resolutions, other languages, weapons and characters, leveled-artifact
tracking, custom OCR model, overlay mode, auto-update.

## Plan of work

1. Spike (half day): capture one frame → PNG; run Windows OCR on the Storm
   Cage PNG → print lines. Confirms the two unknowns before real code.
2. Core modules in pipeline order, with tests (1.5 days).
3. Tauri shell + React UI (1 day).
