"""When each recorded sample was saved and what the pipeline read from it.

    training/.venv/Scripts/python.exe scripts/sample-timeline.py [--since HH:MM] [--from ID]

Joins the app's samples folder with its log: one line per sample with the
save time, the kind (Bag panel or character tab), the model's reading and
the parser's verdict. The log rotates with the app, so this covers the
current log file only.
"""

import argparse
import os
import re
from pathlib import Path

from PIL import Image

SAMPLES = Path(os.environ.get("APPDATA", "")) / "com.opencollectionreader.app" / "samples"
LOG = Path(os.environ.get("LOCALAPPDATA", "")) / "com.opencollectionreader.app" / "logs" / "OpenCollectionReader.log"
STAMP = re.compile(r"^\[(\d{4}-\d{2}-\d{2})\]\[(\d{2}:\d{2}:\d{2})\]\[(\w+)\]\[[^\]]+\] (.*)$")


def tab_of(path: Path) -> str:
    im = Image.open(path).convert("RGB")
    if im.size != (520, 1340):
        return "panel"
    px = im.load()
    lit = []
    for name, y in (("attributes", 155), ("constellation", 363), ("talents", 433)):
        n = 0
        for yy in range(y - 25, y + 25):
            for xx in range(100, 480):
                r, g, b = px[xx, yy]
                if min(r, g, b) > 200:
                    n += 1
        if n >= 500:
            lit.append(name)
    return lit[0] if len(lit) == 1 else "?"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--since", help="HH:MM, only samples saved at or after this time (today's log)")
    ap.add_argument("--from", dest="from_id", type=int, help="only samples with an id at or above this")
    args = ap.parse_args()

    # Log: sample N saved -> the lines that followed until the next save.
    events: dict[int, dict] = {}
    current = None
    for raw in LOG.read_text(encoding="utf-8", errors="replace").splitlines():
        m = STAMP.match(raw)
        if not m:
            continue
        day, clock, level, msg = m.groups()
        saved = re.match(r"sample (\d+) saved to", msg)
        if saved:
            current = int(saved.group(1))
            events[current] = {"day": day, "time": clock, "read": "", "verdict": ""}
            continue
        if current is None:
            continue
        e = events[current]
        if "text:" in msg and not e["read"]:
            e["read"] = re.sub(r"confidence: .*$", "", msg.split("text: ", 1)[1]).strip()[:150]
        elif msg.startswith("rejected:"):
            e["verdict"] = msg.split(" — ")[0]
        elif msg.startswith("logged") or msg.startswith("character ") and " in " in msg:
            e["verdict"] = msg.split(" in ")[0][:90]
        elif msg.startswith("skipped:"):
            e["verdict"] = msg[:90]
        elif msg.startswith("duplicate"):
            e["verdict"] = msg[:90]

    for path in sorted(SAMPLES.glob("*.png")):
        n = int(path.stem)
        if args.from_id and n < args.from_id:
            continue
        e = events.get(n)
        when = f"{e['day']} {e['time']}" if e else "(not in current log)"
        if args.since and (not e or e["time"] < args.since + ":00"):
            continue
        print(f"{n:03d}  {when}  {tab_of(path):13s} {e['verdict'] if e else '':45s} {e['read'] if e else ''}")


if __name__ == "__main__":
    main()
