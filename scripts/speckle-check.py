"""How much background sparkle survives in recorded character composites.

    training/.venv/Scripts/python.exe scripts/speckle-check.py [samples_dir] [ids...]

For every character composite (520x1340) it counts, per text region, the
bright blobs that are too small to be glyph strokes (<= 6 px): those are
sparkles the recognizer would have to read through. Compare raw single
frames with samples recorded after the per-pixel-minimum change.
"""

import os
import sys
from pathlib import Path

import numpy as np
from PIL import Image

DEFAULT_DIR = Path(os.environ.get("APPDATA", "")) / "com.opencollectionreader.app" / "samples"
# Composite coordinates, matching crates/ocr-core/src/games/genshin/mod.rs.
REGIONS = {
    "header": ((125, 20, 345, 62), 120),
    "name": ((62, 568, 340, 42), 200),
    "level": ((62, 645, 340, 40), 200),
    "talent0": ((200, 608, 100, 28), 200),
    "talent1": ((200, 699, 100, 28), 200),
    "talent2": ((200, 791, 100, 28), 200),
}
SPECK_MAX_AREA = 6


def components(mask: np.ndarray) -> list[int]:
    """Areas of 8-connected components in a boolean mask."""
    h, w = mask.shape
    seen = np.zeros_like(mask, dtype=bool)
    areas = []
    for y0 in range(h):
        for x0 in range(w):
            if not mask[y0, x0] or seen[y0, x0]:
                continue
            stack, area = [(y0, x0)], 0
            seen[y0, x0] = True
            while stack:
                y, x = stack.pop()
                area += 1
                for dy in (-1, 0, 1):
                    for dx in (-1, 0, 1):
                        ny, nx = y + dy, x + dx
                        if 0 <= ny < h and 0 <= nx < w and mask[ny, nx] and not seen[ny, nx]:
                            seen[ny, nx] = True
                            stack.append((ny, nx))
            areas.append(area)
    return areas


def main() -> None:
    args = sys.argv[1:]
    src = Path(args[0]) if args and Path(args[0]).is_dir() else DEFAULT_DIR
    ids = [a for a in args if not Path(a).is_dir()]
    files = sorted(src.glob("*.png"))
    if ids:
        files = [f for f in files if f.stem in ids]
    print(f"{'id':>4} {'header':>14} {'name':>14} {'level':>14} {'talents':>14}   (specks / blobs per region)")
    for f in files:
        im = Image.open(f).convert("RGB")
        if im.size != (520, 1340):
            continue
        arr = np.asarray(im).astype(int)
        cells = []
        talents = [0, 0]
        for key, ((x, y, w, h), thr) in REGIONS.items():
            mask = arr[y : y + h, x : x + w].min(axis=2) > thr
            areas = components(mask)
            specks = sum(1 for a in areas if a <= SPECK_MAX_AREA)
            if key.startswith("talent"):
                talents[0] += specks
                talents[1] += len(areas)
            else:
                cells.append(f"{specks:>5} / {len(areas):<6}")
        cells.append(f"{talents[0]:>5} / {talents[1]:<6}")
        print(f"{f.stem:>4} " + " ".join(cells))


if __name__ == "__main__":
    main()
