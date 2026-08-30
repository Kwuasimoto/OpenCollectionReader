# OpenCollectionReader — v1 Design

Date: 2026-08-28
Status: v1 implemented (all four phases done 2026-08-28)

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

### Game profile

`profile::GameProfile` is the composition root for one game: window title,
supported size, panel rect, `Regions` (all geometry and colour anchors), the
embedded model + charset, and a `parse` function. `games::genshin::GENSHIN`
is the only profile in v1. Capture, detect, read, store, pipeline and the
UI are written against the profile and never against a game. Engines are
Cargo features (`crnn` default, `windows-ocr` optional) so unused engines
are not compiled in.

Deferred until a second game exists: a parser trait and a generic store
(`Artifact` stays the GOOD shape).

### capture

Finds the Genshin window by title and starts a Windows Graphics Capture
session via the `windows-capture` crate. Delivers RGBA frames at ≤10/s.
Emits `Status::GameNotFound` when the window is missing and retries every 2s.

### detect

Crops the panel region (see Layout), hashes the crop. Emits a `PanelImage`
only when the hash differs from the last emitted one and has been identical
for 2 consecutive samples. Before emitting, checks anchor pixels in the header
band are orange (5★) or purple (4★); anything else means no artifact is
selected and the frame is skipped without OCR.

### ocr

```rust
trait TextRecognizer {
    fn recognize(&self, region: Region, crop: &RgbaImage) -> Result<String, OcrError>;
}
```

The engine is a **per-game line-reading model** (small CNN + CTC, trained
on real captures of that game's font, run in-process by `tract-onnx`),
chosen by the game profile and built by `ocr::build_recognizer`. It reads
each region as one strip — no letter segmentation, no per-token heuristics.
Preprocessing (`crnn::prepare`: grayscale, dark-on-light, 32px tall, padded
to 512px) is shared with training via `examples/export_lines`, which emits
already-preprocessed lines.

Retired engines, with the numbers that retired them (195-panel corpus):

- `Windows.Media.Ocr`: 26/195 panels correct. Drops short tokens (`HP`,
  `ATK`), mangles `%`. Kept behind the `windows-ocr` feature as the harness
  baseline and the fallback until a game's model is trained.
- Glyph-template atlas: never shipped; kerned pairs (`rm`) merge into one
  blob and every fix is a heuristic.

Body rows are read individually (2–4 substats, optional wrapped
"(unactivated)" line, then the set name) and classified by the parser.

### parse

```rust
struct PanelText {
    name: String, slot: String, main_label: String, main_value: String,
    level: String, subs: [String; 4], set: String, equipped: String,
}
fn parse(text: &PanelText, img: &RgbaImage) -> Result<Artifact, ParseError>
```

- Numeric tokens are normalized before parsing: `O` → `0`, `l`/`I` → `1`.
  (Windows OCR reads `14.0%` as `14.O%` and `4.1%` as `4.l%`.)
- Rarity: count of yellow star blobs in the star row.
- Lock: red-pixel ratio in the lock icon region.
- Every name is fuzzy-snapped to the vocab (Jaro-Winkler, threshold 0.85).
  Below threshold → `ParseError::UnknownName`.
- Substat values are validated against roll tables.
  Invalid → `ParseError::ImplausibleValue`.
- An empty `subs[3]` is normal (artifacts with 3 substats); an empty
  `equipped` means unequipped.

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

## Layout (1920×1080, borderless)

Measured from a live capture in the spike. Panel origin `(1308, 118)`,
size `503×849`. Regions in panel coordinates `(x, y, w, h)`:

| region     | x  | y   | w   | h  | text on   |
|------------|----|-----|-----|----|-----------|
| name       | 20 | 8   | 440 | 52 | header    |
| slot       | 20 | 68  | 300 | 36 | header    |
| main_label | 20 | 150 | 300 | 40 | header    |
| main_value | 20 | 182 | 300 | 50 | header    |
| level      | 28 | 306 | 90  | 42 | header    |
| sub1..4    | 54 | 356 + 38.7·i | 426 | 34 | body |
| set        | 20 | 512 | 400 | 40 | body      |
| equipped   | 80 | 795 | 400 | 44 | body      |

Stars row is at y ≈ 245–270 (counted along y = 258); lock box is
`(370, 305, 45, 42)` — the padlock glyph is coral `(254,138,117)` when locked
and covers ~23% of the box, grey when not; threshold 8%.

Panel-present check: header anchors `(250, 20)` and `(250, 240)` must both be
warm (5★ gradient runs `(187,104,50)` → `(114,88,83)`) or purple (4★), and the
body anchor `(250, 300)` must be cream `(236,229,216)`.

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

## GUI (one window, three tabs)

**Scan** (default):

1. Status line: `Watching Genshin Impact (1920×1080)` / `Game not found — retrying`.
2. Counters: logged this session / total in file.
3. Last artifact card: name, slot, main stat, substats, equipped-to.
4. Log pane: live tail of the log file, warn/error highlighted.
5. Controls: output file picker, Start/Stop, "Record panels for training"
   checkbox (saves every detected panel as `<app data>/samples/NNN.png`),
   Open rejects / samples folder.

**Review**: labels recorded panels for training a model, so users can build
a corpus for their own font/language without hand-writing JSON. Pages
through the samples folder; for each panel the current model reads the
image and the parser's result pre-fills an editable form (name, set, slot,
main stat + shown value, level, rarity, equipped-on, lock, up to four
substats with an unactivated flag). *Save & next* writes the label to
`labels.jsonl` next to the samples (same schema as
`fixtures/samples/labels.jsonl`) and advances to the next unlabeled panel;
*Not an artifact* records a negative. `scripts/adopt-samples.py` moves a
reviewed set into `fixtures/samples` / `fixtures/negatives`.

**Characters** (scan and record, same Start button): the capture also
delivers three pieces of the character screen — the element badge, the
tab-label strip and the right column — stacked into one 380×1190
composite; the header's character name is captured only as a pixel
profile to notice a character switch, never read. A screen is identified by the open tab (the glowing label), the badge
element and a column signature of the header name; it is read once, from
the per-pixel minimum of ~600 ms of settled frames (content finished
animating in: name visible / three level lines / node glyphs), and again
only when tab, element or name changes — sparkles and the idle animation
change none of these. Attributes → key from the column name (unknown name =
`Traveler<Element>`, element from the badge hue), level and ascension from
`Level n / cap`; Constellation → lit nodes (bright ring); Talents → the
first three white `Lv. n` lines (an alternate sprint or a wrapped name
shifts them), cyan = C3/C5 boost, minus 3. Constellation and Talents
attach to the character whose Attributes were read last while the header
name looks the same; read earlier, they wait for it. One entry per
character is written once all three tabs were seen; re-visiting a tab
updates it. Composites are recorded and reviewed like panels (kind
`character`, one label per tab).

**Log**: the log pane full-height, with "Log test" and "Log folder".

Always-on-top is a toggle in the header.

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
- `ocr`: integration test — every region of `fixtures/storm-cage.png` reads
  the expected string; skipped when the OCR engine is unavailable.
- `detect`: same image twice → one emit; two different images → two emits.
- `capture`: manual.

## Second game playbook

v1 ships Genshin only; a second game (HSR, ZZZ) is a second `games/<game>/`
module and profile, not a rewrite. The rules that keep that true:

- **Dependency direction**: engine modules (`capture`, `detect`, `crnn`,
  `ocr`, `pipeline`, `store`) never import `games/*` outside `#[cfg(test)]`.
  Game content — panel colors, label prefixes, vocab, geometry — lives in
  the game module and reaches the engine as profile data or fn pointers
  (`is_item`, `is_level_line`, `kind_of`, `parse`, `parse_weapon`,
  `read_character`).
- **What transfers unchanged**: capture, the detector mechanics, the CRNN
  engine and the per-game model/charset training pipeline, the settle /
  hold / queue machinery, most UI plumbing.
- **Generalized only when the second game's shapes are on the table**
  (deliberate YAGNI — guessing them now is the wrong abstraction): the
  GOOD-specific `model.rs` / `store.rs` (HSR targets a different optimizer
  format), the `Tab`/`TabData` three-tab character flow, the `Event`
  variants, and the parse output types (they become game-owned entries
  then). The shell also grows a profile picker — it hardcodes `&GENSHIN`
  today.

## Out of scope for v1

Other resolutions, other languages, weapons and characters, leveled-artifact
tracking, custom OCR model, overlay mode, auto-update.

## Spike results (2026-08-28)

Both unknowns resolved; see `crates/spike` (to be deleted once `core` lands).

- Capture: `windows-capture` 2.0.1, release build, game running. Session
  setup to first frame 108ms (one-time). Frames delivered at 51 fps. GPU→CPU
  copy + hash of the panel crop: 0.85ms avg, 4.5ms max. Full 1080p frame copy:
  0.97ms avg. The real app throttles to 10 samples/s via
  `MinimumUpdateIntervalSettings::Custom(100ms)`, so steady-state cost is
  ~1% of one core. `DrawBorderSettings::WithoutBorder` works. No input to the
  game.
- OCR: `windows` 0.62 + `Windows.Media.Ocr`. Async results are awaited with
  `.join()` (`.get()` no longer exists in `windows-future` 0.3).
- Whole-panel OCR is unreliable; per-region OCR is reliable. Numbers above.

## Plan of work

1. ~~Spike~~ — done.
2. ~~Tauri shell + log file + log pane~~ — done (moved ahead of core so
   every later module lands with visible diagnostics).
3. ~~Core modules in pipeline order, with tests~~ — done; 34 unit tests +
   1 OCR integration test; live run logs Storm Cage in 117ms.
4. ~~Wire the pipeline into the shell~~ — done; verified live from the app
   (two artifacts logged, 113ms and 110ms panel→disk).
