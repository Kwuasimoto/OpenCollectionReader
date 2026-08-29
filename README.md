# OpenCollectionReader

A passive scanner for Genshin Impact that never sends input to the game.
While you click through your own Bag and character screens it reads the
screen, parses what it sees and writes a [GOOD](https://frzyc.github.io/genshin-optimizer/#/doc)
file that Genshin Optimizer imports: artifacts, weapons and characters.

- Rust core (capture via Windows Graphics Capture, a per-game line-reading
  model run in-process with `tract`), Tauri 2 + React desktop app.
- Windows, 1920×1080 borderless, English client.
- Nothing is sent to the game and nothing is read from its memory: it is a
  screen reader.

## How it reads

Every screen region is cut out, normalized, and read by a small CNN+CTC
line model trained on real captures of the game's own font (plus synthetic
lines rendered with that font). The parsers then snap names to Genshin
Optimizer's key lists and validate numbers against the game's tables
(artifact main-stat curves, substat roll values, level caps), so a misread
is rejected rather than written.

## Model accuracy

Every training run leaves `training/runs/<run>/` with `config.json`,
`metrics.csv`, `summary.json` and the graph below (`training/plot.py`).

![training curves of the latest run](training/runs/run4-characters/metrics.png)

Accuracy of the shipped model on the labeled corpus (`cargo test -p ocr-core --test corpus -- --nocapture`),
"perfect" meaning every field of the panel parsed exactly as labeled:

| corpus | panels | perfect |
|---|---|---|
| artifacts (5★ and 4★, 20 sets, 31 characters) | 370 | see latest run below |
| weapons (3★–5★, all types) | 34 | see latest run below |
| character tabs (Attributes / Constellation / Talents, all seven elements) | 91 | see latest run below |

The table is refreshed after each run from the harness output.

## Training your own model

See [training/README.md](training/README.md): record panels from the app
(the "Record panels for training" toggle), label them on the Review tab,
adopt them into `fixtures/samples`, export lines, train.
