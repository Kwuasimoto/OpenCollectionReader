"""Move panels recorded and labeled in the app into the training corpus.

    python scripts/adopt-samples.py [samples_dir]

Reads <samples_dir>/labels.jsonl (written by the app's Review tab), copies
each labeled PNG into fixtures/samples/ under the next free id, appends the
label with that id to fixtures/samples/labels.jsonl, and moves negatives
(panels marked "not an artifact") into fixtures/negatives/. Unlabeled
panels are left where they are. Adopted files are removed from the app
folder so the next session starts clean.
"""

import json
import os
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SAMPLES = REPO / "fixtures" / "samples"
NEGATIVES = REPO / "fixtures" / "negatives"
DEFAULT_DIR = Path(os.environ.get("APPDATA", "")) / "com.opencollectionreader.app" / "samples"


def main() -> None:
    src = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_DIR
    labels_path = src / "labels.jsonl"
    if not labels_path.exists():
        print(f"no labels.jsonl in {src}; label panels on the Review tab first")
        return
    labels = [json.loads(l) for l in labels_path.read_text(encoding="utf-8").splitlines() if l.strip()]
    existing = [int(p.stem) for p in SAMPLES.glob("*.png") if p.stem.isdigit()]
    next_id = max(existing, default=-1) + 1
    adopted, negatives, missing = 0, 0, 0
    if not labels:
        print("labels.jsonl is empty; nothing to adopt")
        return
    corpus_labels = SAMPLES / "labels.jsonl"
    with corpus_labels.open("a", encoding="utf-8", newline="\n") as out:
        for label in labels:
            png = src / f"{label['id']}.png"
            if not png.exists():
                missing += 1
                continue
            has_item = label.get("artifact") or label.get("weapon") or label.get("kind") == "character"
            if label.get("negative"):
                NEGATIVES.mkdir(exist_ok=True)
                shutil.move(str(png), NEGATIVES / f"app-{label['id']}.png")
                negatives += 1
                continue
            if not has_item:
                print(f"  {label['id']}: label has no item and is not marked negative — left in place")
                missing += 1
                continue
            new_id = f"{next_id:03}"
            shutil.move(str(png), SAMPLES / f"{new_id}.png")
            row = {**label, "id": new_id}
            out.write(json.dumps(row, ensure_ascii=False) + "\n")
            next_id += 1
            adopted += 1
    # Never destroy review work: the consumed label file is kept beside the
    # folder under a dated name until the next adoption.
    stamp = __import__("datetime").datetime.now().strftime("%Y%m%d-%H%M%S")
    labels_path.rename(src / f"labels.adopted-{stamp}.jsonl")
    print(f"adopted {adopted} labeled panels into fixtures/samples, {negatives} negatives, {missing} skipped")
    print("next: cargo run -p ocr-core --example export_lines, then retrain (training/README.md)")


if __name__ == "__main__":
    main()
