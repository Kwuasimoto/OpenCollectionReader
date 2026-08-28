"""Merge compact ground-truth lines from stdin into fixtures/samples/labels.jsonl.

Line format (pipe-separated):
  id|name|setKey|slotKey|level|rarity|mainStatKey|mainValue|location|lock|subs
  subs: key=value,key=value,...   lock: 1/0   location: "" for unequipped
  a trailing "!" on a substat value marks it "(unactivated)" in game

Example:
  001|Ornate Kabuto|EmblemOfSeveredFate|circlet|20|5|hp_|46.6%|Zhongli|0|atk_=10.5,enerRech_=6.5
"""
import json
import sys
from pathlib import Path

LABELS = Path(__file__).resolve().parent.parent / "fixtures" / "samples" / "labels.jsonl"


def parse_line(line: str) -> dict:
    parts = [p.strip() for p in line.split("|")]
    if len(parts) != 11:
        raise SystemExit(f"expected 11 fields, got {len(parts)}: {line!r}")
    id_, name, set_key, slot, level, rarity, main, main_value, location, lock, subs = parts
    substats = []
    for pair in filter(None, subs.split(",")):
        key, value = pair.split("=")
        sub = {"key": key.strip(), "value": float(value.rstrip("!"))}
        if value.endswith("!"):
            sub["unactivated"] = True
        substats.append(sub)
    return {
        "id": id_,
        "name": name,
        "mainValue": main_value,
        "artifact": {
            "setKey": set_key,
            "slotKey": slot,
            "level": int(level),
            "rarity": int(rarity),
            "mainStatKey": main,
            "location": location,
            "lock": lock == "1",
            "substats": substats,
        },
    }


def main() -> None:
    existing = {}
    if LABELS.exists():
        for raw in LABELS.read_text(encoding="utf-8").splitlines():
            if raw.strip():
                row = json.loads(raw)
                existing[row["id"]] = row
    added = 0
    for raw in sys.stdin.read().splitlines():
        if not raw.strip() or raw.startswith("#"):
            continue
        row = parse_line(raw)
        existing[row["id"]] = row
        added += 1
    with LABELS.open("w", encoding="utf-8", newline="\n") as f:
        for id_ in sorted(existing):
            f.write(json.dumps(existing[id_], ensure_ascii=False) + "\n")
    print(f"merged {added}; labels.jsonl now has {len(existing)} samples")


if __name__ == "__main__":
    main()
