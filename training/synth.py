"""Synthetic training lines rendered with the game's own font.

    python synth.py --font "<path to zh-cn.ttf>" [--count 4000]

Renders every string the artifact panel can show — all set names, all
character names, every stat label, plausible numbers, every level — and
appends them to data/manifest.tsv with `synth-` ids. Synthetic lines are
used for training only; validation is always real captures.

The font is HoYoverse's: read it from the game install, never commit it.
Rendered text is normalized the same way the Rust recognizer normalizes a
crop (grayscale, contrast stretch, 32px tall, padded to 512), so real and
synthetic lines look alike to the model. Rendering is not pixel-identical
to the game engine; that is what the real captures are for.
"""

from __future__ import annotations

import argparse
import random
import re
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

from dataset import INPUT_H, INPUT_W

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent

STATS = {
    "hp": "HP", "atk": "ATK", "def": "DEF", "eleMas": "Elemental Mastery", "enerRech_": "Energy Recharge",
    "heal_": "Healing Bonus", "critRate_": "CRIT Rate", "critDMG_": "CRIT DMG", "physical_dmg_": "Physical DMG Bonus",
    "anemo_dmg_": "Anemo DMG Bonus", "geo_dmg_": "Geo DMG Bonus", "electro_dmg_": "Electro DMG Bonus",
    "hydro_dmg_": "Hydro DMG Bonus", "pyro_dmg_": "Pyro DMG Bonus", "cryo_dmg_": "Cryo DMG Bonus",
    "dendro_dmg_": "Dendro DMG Bonus",
}
SUBSTAT_LABELS = ["HP", "ATK", "DEF", "Elemental Mastery", "Energy Recharge", "CRIT Rate", "CRIT DMG"]
SLOTS = ["Flower of Life", "Plume of Death", "Sands of Eon", "Goblet of Eonothem", "Circlet of Logos"]
WEAPON_TYPES = ["Sword", "Claymore", "Polearm", "Bow", "Catalyst"]
ELEMENTS = ["Anemo", "Geo", "Electro", "Dendro", "Hydro", "Pyro", "Cryo"]
LEVEL_CAPS = [20, 40, 50, 60, 70, 80, 90]


def rust_str_list(path: Path, const: str) -> list[str]:
    """Pull a `pub const NAME: &[&str] = &[ "..", .. ];` list out of vocab.rs."""
    src = path.read_text(encoding="utf-8")
    body = src.split(f"pub const {const}: &[&str] = &[", 1)[1].split("];", 1)[0]
    return re.findall(r'"([^"]+)"', body)


def rust_pair_list(path: Path, const: str) -> list[tuple[str, str]]:
    """Pull a `pub const NAME: &[(&str, &str)] = &[ ("a", "b"), .. ];` list out of vocab.rs."""
    src = path.read_text(encoding="utf-8")
    body = src.split(f"pub const {const}: &[(&str, &str)] = &[", 1)[1].split("];", 1)[0]
    return re.findall(r'\("([^"]+)", "([^"]+)"\)', body)


def spaced(key: str) -> str:
    return re.sub(r"([a-z])([A-Z])", r"\1 \2", key)


def set_display_names() -> list[str]:
    src = (REPO / "crates/ocr-core/examples/export_lines.rs").read_text(encoding="utf-8")
    return re.findall(r'\("[A-Za-z]+", "([^"]+)"\)', src)


def normalize(img: Image.Image) -> Image.Image:
    """Mirror of `crnn::prepare` for a dark-on-light render: contrast
    stretch (median -> 255, 2nd percentile -> 0), height 32, pad to 512."""
    arr = np.asarray(img.convert("L"), dtype=np.float32)
    flat = np.sort(arr.ravel())
    background = flat[len(flat) // 2]
    ink = flat[len(flat) // 50]
    if background - ink < 20:
        arr = np.full_like(arr, 255.0)
    else:
        arr = np.clip((arr - ink) / (background - ink) * 255.0, 0, 255)
    gray = Image.fromarray(arr.astype(np.uint8), "L")
    scale = INPUT_H / gray.height
    width = max(1, min(INPUT_W, round(gray.width * scale)))
    resized = gray.resize((width, INPUT_H), Image.BILINEAR)
    out = Image.new("L", (INPUT_W, INPUT_H), 255)
    out.paste(resized, (0, 0))
    return out


class Renderer:
    def __init__(self, font_path: str, rng: random.Random):
        self.font_path = font_path
        self.rng = rng
        self.cache: dict[int, ImageFont.FreeTypeFont] = {}

    def font(self, size: int) -> ImageFont.FreeTypeFont:
        if size not in self.cache:
            self.cache[size] = ImageFont.truetype(self.font_path, size)
        return self.cache[size]

    def line(self, text: str, size: int, height: int, bullet: bool = False, x0: int = 0, dim_from: int | None = None) -> Image.Image:
        """One text line on a plain ground, sized like the real crop.
        `dim_from` renders the tail of `text` from that index in a lighter
        ink, like the level cap on a weapon badge (`Lv. 60/60`)."""
        size += self.rng.randint(-1, 1)
        font = self.font(size)
        bg = self.rng.choice([(236, 229, 216), (255, 231, 187), (240, 236, 228), (250, 250, 250)])
        ink = self.rng.choice([(74, 74, 74), (60, 60, 70), (90, 90, 90), (40, 40, 40)])
        text_w = int(font.getlength(text)) + x0 + 24
        width = max(text_w, 60)
        img = Image.new("RGB", (width, height), bg)
        d = ImageDraw.Draw(img)
        ascent, descent = font.getmetrics()
        y = (height - (ascent + descent)) // 2 + self.rng.randint(-1, 1)
        x = x0 + self.rng.randint(0, 2)
        if bullet:
            # The font has no bullet glyph; the game's is a ~5px dot.
            r = 2
            cy = height // 2 + 1
            d.ellipse((x + 11 - r, cy - r, x + 11 + r, cy + r), fill=ink)
            x += 24
        if dim_from is None:
            d.text((x, y), text, font=font, fill=ink)
        else:
            head, tail = text[:dim_from], text[dim_from:]
            d.text((x, y), head, font=font, fill=ink)
            dim = self.rng.choice([(150, 150, 150), (135, 140, 145), (160, 158, 155)])
            d.text((x + font.getlength(head), y), tail, font=font, fill=dim)
        return img


def percent_value(rng: random.Random) -> str:
    return f"{rng.uniform(2.0, 62.2):.1f}%"


def flat_value(rng: random.Random, big: bool) -> str:
    if big:
        v = rng.randint(200, 4780)
        return f"{v:,}" if rng.random() < 0.6 else str(v)
    return str(rng.randint(10, 300))


def generate(font_path: str, count: int, seed: int) -> list[tuple[Image.Image, str, str]]:
    rng = random.Random(seed)
    r = Renderer(font_path, rng)
    sets = set_display_names()
    characters = [spaced(k) for k in rust_str_list(REPO / "crates/ocr-core/src/games/genshin/vocab.rs", "CHARACTER_KEYS")]
    out: list[tuple[Image.Image, str, str]] = []

    def add(font_class: str, img: Image.Image, text: str) -> None:
        out.append((normalize(img), font_class, text))

    # Body rows: substats, set names, continuation lines. ~55% of the budget.
    for _ in range(int(count * 0.55)):
        kind = rng.random()
        if kind < 0.6:
            label = rng.choice(SUBSTAT_LABELS)
            percent = label in ("Energy Recharge", "CRIT Rate", "CRIT DMG") or (label in ("HP", "ATK", "DEF") and rng.random() < 0.5)
            value = percent_value(rng) if percent else flat_value(rng, False)
            text = f"• {label}+{value}"
            if rng.random() < 0.3:
                text += " (unactivated)"
            add("Body", r.line(text[2:], 24, 34, bullet=True), text)
        elif kind < 0.9:
            text = f"{rng.choice(sets)}:"
            add("Body", r.line(text, 24, 34), text)
        else:
            add("Body", r.line("(unactivated)", 24, 34), "(unactivated)")

    # Equipped strip: every character, several times. ~15%.
    for _ in range(int(count * 0.15)):
        text = f"Equipped: {rng.choice(characters)}"
        add("Equipped", r.line(text, 27, 44, x0=4), text)

    # Header: slot, main label, main value (bold big), level badge. ~30%.
    for _ in range(int(count * 0.10)):
        text = rng.choice(SLOTS)
        add("Slot", r.line(text, 21, 36), text)
    for _ in range(int(count * 0.08)):
        text = rng.choice(list(STATS.values()))
        add("MainLabel", r.line(text, 24, 36), text)
    for _ in range(int(count * 0.08)):
        text = percent_value(rng) if rng.random() < 0.6 else flat_value(rng, True)
        add("Big", r.line(text, 40, 46), text)
    for _ in range(int(count * 0.04)):
        text = f"+{rng.randint(0, 20)}"
        add("Level", r.line(text, 22, 34, x0=6), text)

    # Weapons: names, type line, Base ATK, level badge with a dim cap,
    # refinement line, mid-size secondary values. ~22% on top.
    weapons = [spaced(k) for _, k in rust_pair_list(REPO / "crates/ocr-core/src/games/genshin/vocab.rs", "WEAPON_KEYS")]
    for _ in range(int(count * 0.08)):
        text = rng.choice(weapons)
        if rng.random() < 0.08:
            text = f'"{text}"'
        add("Big", r.line(text, 34, 52), text)
    for _ in range(int(count * 0.02)):
        text = rng.choice(WEAPON_TYPES)
        add("Slot", r.line(text, 21, 36), text)
    for _ in range(int(count * 0.01)):
        add("MainLabel", r.line("Base ATK", 24, 36), "Base ATK")
    for _ in range(int(count * 0.05)):
        cap = rng.choice(LEVEL_CAPS)
        level = cap if rng.random() < 0.5 else rng.randint(1, cap)
        text = f"Lv. {level}/{cap}"
        add("Level", r.line(text, 22, 34, x0=6, dim_from=text.index("/")), text)
    for _ in range(int(count * 0.03)):
        text = f"Refinement Rank {rng.randint(1, 5)}"
        add("Body", r.line(text, 24, 34), text)
    for _ in range(int(count * 0.03)):
        text = percent_value(rng) if rng.random() < 0.7 else flat_value(rng, False)
        add("Mid", r.line(text, 20, 32), text)

    # Character screen: header `Element / Name`, `Level n / cap` with a dim
    # cap, `Lv. n` talent lines. ~9% on top.
    for _ in range(int(count * 0.03)):
        text = f"{rng.choice(ELEMENTS)} / {rng.choice(characters)}"
        add("CharName", r.line(text, 26, 62, x0=8), text)
    for _ in range(int(count * 0.03)):
        cap = rng.choice(LEVEL_CAPS)
        level = cap if rng.random() < 0.5 else rng.randint(1, cap)
        text = f"Level {level} / {cap}"
        add("CharLevel", r.line(text, 24, 40, x0=4, dim_from=text.index("/")), text)
    for _ in range(int(count * 0.03)):
        text = f"Lv. {rng.randint(1, 13)}"
        add("Talent", r.line(text, 15, 28, x0=40), text)
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--font", required=True, help="path to the game's zh-cn.ttf (read from the install, never committed)")
    ap.add_argument("--count", type=int, default=4000)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--data", default=str(ROOT / "data"))
    args = ap.parse_args()

    data = Path(args.data)
    lines_dir = data / "synth"
    lines_dir.mkdir(parents=True, exist_ok=True)
    manifest = data / "manifest.tsv"
    kept = [l for l in manifest.read_text(encoding="utf-8").splitlines() if l.strip() and not l.startswith("synth/")]
    rows = []
    for i, (img, font_class, text) in enumerate(generate(args.font, args.count, args.seed)):
        name = f"synth-{i:05d}.png"
        img.save(lines_dir / name)
        rows.append(f"synth/{name}\t{font_class}\t{text}")
    manifest.write_text("\n".join(kept + rows) + "\n", encoding="utf-8")
    print(f"wrote {len(rows)} synthetic lines; manifest now has {len(kept)} real + {len(rows)} synthetic")


if __name__ == "__main__":
    main()
