"""Render app-icon.png (1024x1024) — the scanner mark.

Surface-dark rounded square, faint blueprint grid, violet corner
brackets, and the brand's quadrant mark in the two accent hues, with a
soft glow. Then: npm run tauri icon -- ./app-icon.png

Colours mirror the theme tokens in src/index.css.
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

S = 1024
SURFACE = (10, 14, 22, 255)  # --color-surface-0
LINE = (43, 48, 82, 255)  # --color-line
ACCENT = (167, 139, 250, 255)  # --color-accent
ACCENT2 = (34, 211, 238, 255)  # --color-accent-2
FAINT = (92, 104, 128, 170)  # --color-ink-faint

img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rounded_rectangle([64, 64, S - 64, S - 64], radius=176, fill=SURFACE, outline=LINE, width=10)

# faint blueprint grid, kept inside the corner curves. Drawn on its own
# layer and alpha-composited — ImageDraw replaces pixels, so drawing
# low-alpha lines directly would punch holes through the surface.
grid = Image.new("RGBA", (S, S), (0, 0, 0, 0))
gd = ImageDraw.Draw(grid)
for g in range(288, 801, 128):
    gd.line([(g, 176), (g, S - 176)], fill=(*ACCENT[:3], 26), width=2)
    gd.line([(176, g), (S - 176, g)], fill=(*ACCENT[:3], 26), width=2)
img.alpha_composite(grid)

# accents on their own layer so they can glow
art = Image.new("RGBA", (S, S), (0, 0, 0, 0))
a = ImageDraw.Draw(art)

# corner brackets (the target-lock signature)
t, arm, inset = 46, 190, 150
for cx, cy, sx, sy in [(inset, inset, 1, 1), (S - inset, inset, -1, 1), (inset, S - inset, 1, -1), (S - inset, S - inset, -1, -1)]:
    a.rectangle([min(cx, cx + sx * arm), min(cy, cy + sy * t), max(cx, cx + sx * arm), max(cy, cy + sy * t)], fill=ACCENT)
    a.rectangle([min(cx, cx + sx * t), min(cy, cy + sy * arm), max(cx, cx + sx * t), max(cy, cy + sy * arm)], fill=ACCENT)

# the ▞ quadrant mark: upper-right cyan, lower-left violet, others traced
cell, gap = 165, 26
x0 = y0 = S // 2 - cell - gap // 2
cells = {
    (0, 0): ("outline", FAINT),
    (1, 0): ("fill", ACCENT2),
    (0, 1): ("fill", ACCENT),
    (1, 1): ("outline", FAINT),
}
for (cx, cy), (mode, colour) in cells.items():
    box = [x0 + cx * (cell + gap), y0 + cy * (cell + gap)]
    box += [box[0] + cell, box[1] + cell]
    if mode == "fill":
        a.rectangle(box, fill=colour)
    else:
        a.rectangle(box, outline=colour, width=8)

img.alpha_composite(art.filter(ImageFilter.GaussianBlur(20)))  # glow
img.alpha_composite(art)

out = Path(__file__).resolve().parent.parent / "app-icon.png"
img.save(out)
print(f"wrote {out}")
