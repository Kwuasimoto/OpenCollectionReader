"""Fetch one game's corpus and model from OpenCollectionReader-data.

The bulk data — labeled corpus PNGs and trained models — lives in the
companion repo as release assets, so a bare clone of this repo stays small.
Pull the data for the game you're working on:

    python scripts/fetch-data.py --list      # what's available
    python scripts/fetch-data.py genshin     # corpus -> fixtures/samples/
                                             # model  -> models/

Every download is verified against the SHA-256 the catalogue publishes.
An existing fixtures/samples/labels.jsonl is never overwritten — it is
tracked, human-reviewed work; the zip's copy is only a snapshot.
"""

import hashlib
import json
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
SAMPLES = REPO / "fixtures" / "samples"
MODELS = REPO / "models"
CATALOGUE_URL = "https://raw.githubusercontent.com/Kwuasimoto/OpenCollectionReader-data/master/catalogue.json"


def fetch(url: str) -> bytes:
    with urllib.request.urlopen(url, timeout=120) as r:
        return r.read()


def fetch_verified(url: str, expected_sha256: str, expected_bytes: int) -> bytes:
    print(f"  {url}")
    data = fetch(url)
    digest = hashlib.sha256(data).hexdigest()
    if digest != expected_sha256:
        raise SystemExit(
            f"error: {url} is corrupt — expected sha256 {expected_sha256}, got {digest}"
        )
    if len(data) != expected_bytes:
        raise SystemExit(f"error: {url} — expected {expected_bytes} bytes, got {len(data)}")
    return data


def install_corpus(entry: dict) -> None:
    corpus = entry.get("corpus")
    if not corpus:
        print("  (no corpus published for this game)")
        return
    data = fetch_verified(f"{corpus['url']}/{corpus['file']}", corpus["sha256"], corpus["bytes"])
    SAMPLES.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryFile() as tmp:
        tmp.write(data)
        extracted = 0
        with zipfile.ZipFile(tmp) as z:
            for name in z.namelist():
                # Flat archive of NNN.png + labels.jsonl; anything else
                # (paths, absolute names) is refused rather than extracted.
                if "/" in name or "\\" in name or ".." in name:
                    raise SystemExit(f"error: unexpected path in corpus zip: {name!r}")
                if name == "labels.jsonl":
                    if not (SAMPLES / name).exists():
                        z.extract(name, SAMPLES)
                    continue
                if not name.endswith(".png"):
                    raise SystemExit(f"error: unexpected file in corpus zip: {name!r}")
                z.extract(name, SAMPLES)
                extracted += 1
    print(f"  {extracted} panels -> {SAMPLES}")


def install_model(entry: dict) -> None:
    MODELS.mkdir(parents=True, exist_ok=True)
    for f in entry["files"]:
        data = fetch_verified(f"{entry['url']}/{f['file']}", f["sha256"], f["bytes"])
        (MODELS / f["file"]).write_bytes(data)
    print(f"  model r{entry['revision']} -> {MODELS}")


def main() -> int:
    args = sys.argv[1:]
    if len(args) != 1:
        print("usage: python scripts/fetch-data.py <game-id> | --list", file=sys.stderr)
        return 2

    catalogue = json.loads(fetch(CATALOGUE_URL).decode("utf-8"))
    entries = {e["id"]: e for e in catalogue["models"]}

    if args == ["--list"]:
        for e in entries.values():
            corpus = e.get("corpus")
            panels = f"{corpus['panels']} panels" if corpus else "no corpus"
            print(f"  {e['id']:12} {e['name']} — model r{e['revision']}, {panels}")
        return 0

    game = args[0]
    entry = entries.get(game)
    if entry is None:
        print(f"error: the catalogue does not offer {game!r} — try --list", file=sys.stderr)
        return 1

    print(f"fetching {entry['name']} data:")
    install_corpus(entry)
    install_model(entry)
    print("done — cargo test -p ocr-core --test corpus -- --nocapture")
    return 0


if __name__ == "__main__":
    sys.exit(main())
