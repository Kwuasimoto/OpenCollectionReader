# Training the line reader

One small CNN+CTC model per game, trained on real captures of that game's
item panel. The Rust recognizer (`crates/ocr-core/src/crnn.rs`) runs the
exported ONNX file in-process with `tract`.

## Data

Collect panels in the app: tick **Record panels for training** on the Scan
tab, press Start and click through your artifacts, weapons, or a character's
Attributes / Constellation / Talents tabs. Then label them on the
**Review** tab — the current model pre-fills every field, you correct and
press *Save & next* (or *Not an artifact* for weapons, gadgets, map cards).
Labels go to `labels.jsonl` next to the recorded PNGs. Move the reviewed
set into the corpus:

```
python scripts/adopt-samples.py
```

(`scripts/merge-labels.py` is the older, hand-written label path.) Then
export training lines, already preprocessed exactly as the recognizer does
it:

```
cargo run -p ocr-core --example export_lines
```

This writes `training/data/lines/*.png` + `training/data/manifest.tsv`
(git-ignored) and prints which characters each font still lacks.

## Environment (once)

```
cd training
python -m venv .venv
.venv\Scripts\activate
pip install -r requirements.txt
```

## Train

```
python -u train.py --split even  # honest number: train on even ids, validate on odd
python -u train.py --split all   # ship: train on everything
```

Outputs `models/genshin.onnx` and `models/genshin.charset.txt` at the repo
root; the Genshin profile embeds both. Then measure the whole pipeline:

```
cargo test -p ocr-core --test corpus -- --nocapture
```
