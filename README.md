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

| corpus (run 4, 2026-08-30) | panels | perfect |
|---|---|---|
| artifacts (5★ and 4★, 20 sets, 31 characters) | 370 | 370 (100%) |
| weapons (3★–5★, all types) | 34 | 34 (100%) |
| character tabs (Attributes / Constellation / Talents) | 91 | 90 (98.9%) — Anemo 12/12, Cryo 13/14, Dendro 9/9, Electro 21/21, Geo 12/12, Hydro 8/8, Pyro 15/15 |

"Perfect" is strict: one wrong digit, a wrong boost flag or a low-confidence
region counts as a miss, and nothing wrong is ever accepted (0 wrong-but-accepted
across all three corpora). Run: 24 epochs, 4,306 real + 5,240 synthetic lines,
best validation line accuracy 99.8%, CER 0.02%, 79 min on CPU.

## Training your own model

See [training/README.md](training/README.md): record panels from the app
(the "Record panels for training" toggle), label them on the Review tab,
adopt them into `fixtures/samples`, export lines, train.
