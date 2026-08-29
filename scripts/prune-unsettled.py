"""Find (and optionally delete) character samples captured while the screen
was still animating in — the same rules the pipeline now applies before it
records: Attributes must show the name, Talents its three level lines,
Constellation its node glyphs.

    training/.venv/Scripts/python.exe scripts/prune-unsettled.py            # list
    training/.venv/Scripts/python.exe scripts/prune-unsettled.py --delete   # remove them and their labels
"""

import json
import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image

SAMPLES = Path(os.environ.get("APPDATA", "")) / "com.opencollectionreader.app" / "samples"
# Composite coordinates (380x1190), matching crates/ocr-core/src/games/genshin/mod.rs.
NODES = [(80, 568), (132, 678), (170, 788), (168, 900), (133, 1010), (60, 1122)]
TABS = {"attributes": 105, "constellation": 313, "talents": 383}


def talent_bands(white: np.ndarray) -> int:
    col = white[420:900, 160:258].sum(axis=1)
    bands, start = 0, None
    for i, v in enumerate(col):
        if v >= 3 and start is None:
            start = i
        if v < 3 and start is not None:
            if i - start >= 6:
                bands += 1
            start = None
    return bands


def settled(im: np.ndarray) -> tuple[str, bool]:
    white = im.min(axis=2) > 200
    lit = [t for t, y in TABS.items() if white[y - 25 : y + 25, 0:380].sum() >= 500]
    tab = lit[0] if len(lit) == 1 else "?"
    if tab == "attributes":
        return tab, bool(white[418:460, 22:362].sum() >= 150)
    if tab == "talents":
        return tab, talent_bands(white) >= 3
    if tab == "constellation":
        glyphs = sum(int(white[cy - 10 : cy + 10, cx - 10 : cx + 10].sum()) for cx, cy in NODES)
        return tab, glyphs >= 120
    return tab, False


def main() -> None:
    delete = "--delete" in sys.argv
    unsettled = []
    for path in sorted(SAMPLES.glob("*.png")):
        im = np.asarray(Image.open(path).convert("RGB")).astype(int)
        if im.shape[:2] != (1190, 380):
            continue
        tab, ok = settled(im)
        if not ok:
            unsettled.append((path, tab))
    for path, tab in unsettled:
        print(f"{path.stem}  {tab}")
    print(f"{len(unsettled)} unsettled character samples")
    if not delete or not unsettled:
        return
    ids = {p.stem for p, _ in unsettled}
    for path, _ in unsettled:
        path.unlink()
    labels = SAMPLES / "labels.jsonl"
    if labels.exists():
        kept = [l for l in labels.read_text(encoding="utf-8").splitlines() if l.strip() and json.loads(l)["id"] not in ids]
        labels.write_text("\n".join(kept) + ("\n" if kept else ""), encoding="utf-8")
    print(f"deleted {len(ids)}")


if __name__ == "__main__":
    main()
