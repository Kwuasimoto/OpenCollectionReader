# Training the line reader

One small CNN+CTC model per game, trained on real captures of that game's
item panel. The Rust recognizer (`crates/ocr-core/src/crnn.rs`) runs the
exported ONNX file in-process with `tract`.

## Data

Label panels with `scripts/merge-labels.py`, then export training lines
(already preprocessed exactly as the recognizer does it):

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
