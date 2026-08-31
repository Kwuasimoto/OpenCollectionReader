"""Pack the labeled corpus into a release-ready zip.

The corpus lives in the OpenCollectionReader-data repo as a release asset,
not in this repo's history. After adopting new samples (adopt-samples.py),
run this to build the next corpus zip and print the catalogue snippet:

    python scripts/pack-corpus.py genshin
    # -> target/corpus/genshin-corpus.zip, bytes, sha256, catalogue JSON

Then upload the zip as a `genshin-corpus-vN` release in the data repo and
paste the snippet into its catalogue.json.

PNGs are stored uncompressed (they don't recompress); labels.jsonl is
included so the zip is self-describing on its own.
"""

import hashlib
import json
import sys
import zipfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SAMPLES = REPO / "fixtures" / "samples"


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: python scripts/pack-corpus.py <game-id>", file=sys.stderr)
        return 2
    game = sys.argv[1]

    labels = SAMPLES / "labels.jsonl"
    pngs = sorted(SAMPLES.glob("*.png"))
    if not labels.is_file():
        print(f"error: {labels} not found", file=sys.stderr)
        return 1
    labeled = sum(1 for line in labels.read_text(encoding="utf-8").splitlines() if line.strip())
    if len(pngs) < labeled:
        print(
            f"error: {len(pngs)} PNGs on disk but {labeled} labels — the corpus is "
            f"incomplete. Run: python scripts/fetch-data.py {game}",
            file=sys.stderr,
        )
        return 1

    out_dir = REPO / "target" / "corpus"
    out_dir.mkdir(parents=True, exist_ok=True)
    out = out_dir / f"{game}-corpus.zip"

    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_STORED) as z:
        z.write(labels, "labels.jsonl")
        for png in pngs:
            z.write(png, png.name)

    data = out.read_bytes()
    sha = hashlib.sha256(data).hexdigest()
    print(f"wrote {out} — {len(pngs)} panels, {len(data)} bytes")
    print(f"sha256 {sha}")
    print("\ncatalogue snippet:")
    print(
        json.dumps(
            {
                "corpus": {
                    "url": f"https://github.com/Kwuasimoto/OpenCollectionReader-data/releases/download/{game}-corpus-vN",
                    "file": out.name,
                    "bytes": len(data),
                    "sha256": sha,
                    "panels": len(pngs),
                }
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
