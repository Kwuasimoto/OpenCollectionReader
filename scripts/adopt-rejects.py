"""Bring rejected panels into the training corpus.

    python scripts/adopt-rejects.py [rejects_dir]

Copies every PNG the app saved to its rejects folder into fixtures/samples/
under the next free ids, prints those ids, and clears the rejects folder.
Label them with scripts/merge-labels.py, re-export lines, retrain — errors
seen in real use become training data instead of recurring.
"""

import os
import shutil
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SAMPLES = REPO / "fixtures" / "samples"
DEFAULT_REJECTS = Path(os.environ.get("APPDATA", "")) / "com.opencollectionreader.app" / "rejects"


def main() -> None:
    rejects = Path(sys.argv[1]) if len(sys.argv) > 1 else DEFAULT_REJECTS
    pngs = sorted(rejects.glob("*.png")) if rejects.is_dir() else []
    if not pngs:
        print(f"no rejects in {rejects}")
        return
    existing = [int(p.stem) for p in SAMPLES.glob("*.png") if p.stem.isdigit()]
    next_id = max(existing, default=-1) + 1
    adopted = []
    for png in pngs:
        target = SAMPLES / f"{next_id:03}.png"
        shutil.copy2(png, target)
        adopted.append(f"{next_id:03}")
        next_id += 1
    for png in pngs:
        png.unlink()
    print(f"adopted {len(adopted)} rejects as samples {adopted[0]}..{adopted[-1]}")
    print("next: label them with scripts/merge-labels.py, then `cargo run -p ocr-core --example export_lines`")


if __name__ == "__main__":
    main()
