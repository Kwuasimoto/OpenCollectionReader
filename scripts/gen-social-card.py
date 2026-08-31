"""Render docs/media/social-card.png (1280x640) — the repo's Open Graph card.

The image GitHub shows when the repo link is posted to Discord, Slack, X, etc.
GitHub exposes no API for it, so upload the result manually:
Settings -> General -> Social preview.

    python scripts/gen-social-card.py

Colours mirror the theme tokens in src/index.css; type uses Windows system
faces (Bahnschrift is the closest match to the app's Chakra Petch) because
the bundled .woff2 files cannot be read without fontTools.
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

W, H = 1280, 640
SURFACE = (10, 14, 22, 255)  # --color-surface-0
LINE = (43, 48, 82, 255)  # --color-line
ACCENT = (167, 139, 250, 255)  # --color-accent
ACCENT2 = (34, 211, 238, 255)  # --color-accent-2
INK = (232, 237, 246, 255)  # --color-ink
DIM = (147, 160, 184, 255)  # --color-ink-dim
FAINT = (92, 104, 128, 255)  # --color-ink-faint
GOLD = (255, 177, 63, 255)  # --color-rarity-5

ROOT = Path(__file__).resolve().parent.parent
FONTS = Path("C:/Windows/Fonts")


def font(names: list[str], size: int) -> ImageFont.FreeTypeFont:
    for n in names:
        try:
            return ImageFont.truetype(str(FONTS / n), size)
        except OSError:
            continue
    return ImageFont.load_default()


display = font(["bahnschrift.ttf", "segoeuib.ttf"], 62)
body = font(["segoeui.ttf"], 27)
mono = font(["consola.ttf"], 21)
mono_b = font(["consolab.ttf"], 21)


def tracked(d: ImageDraw.ImageDraw, xy, text, f, fill, spacing):
    """Letter-spaced text — PIL has no tracking, so step glyph by glyph."""
    x, y = xy
    for ch in text:
        d.text((x, y), ch, font=f, fill=fill)
        x += d.textlength(ch, font=f) + spacing
    return x


img = Image.new("RGBA", (W, H), SURFACE)

# blueprint grid + a few plus-marks, on their own layer so the low alpha
# composites instead of punching through the ground
grid = Image.new("RGBA", (W, H), (0, 0, 0, 0))
g = ImageDraw.Draw(grid)
for x in range(0, W + 1, 40):
    g.line([(x, 0), (x, H)], fill=(*ACCENT[:3], 14), width=1)
for y in range(0, H + 1, 40):
    g.line([(0, y), (W, y)], fill=(*ACCENT[:3], 14), width=1)
for gx, gy in [(200, 120), (1080, 160), (960, 520), (240, 500), (640, 80)]:
    g.line([(gx - 7, gy), (gx + 7, gy)], fill=(*ACCENT2[:3], 60), width=2)
    g.line([(gx, gy - 7), (gx, gy + 7)], fill=(*ACCENT2[:3], 60), width=2)
img.alpha_composite(grid)

d = ImageDraw.Draw(img)

# target-lock corner brackets, inset from the edge
m, arm, t = 56, 78, 5
for cx, cy, sx, sy in [(m, m, 1, 1), (W - m, m, -1, 1), (m, H - m, 1, -1), (W - m, H - m, -1, -1)]:
    d.rectangle([min(cx, cx + sx * arm), min(cy, cy + sy * t), max(cx, cx + sx * arm), max(cy, cy + sy * t)], fill=ACCENT)
    d.rectangle([min(cx, cx + sx * t), min(cy, cy + sy * arm), max(cx, cx + sx * t), max(cy, cy + sy * arm)], fill=ACCENT)

# app icon
icon = Image.open(ROOT / "app-icon.png").convert("RGBA").resize((208, 208), Image.LANCZOS)
img.alpha_composite(icon, (128, (H - 208) // 2 - 14))

TEXT_X = 380

# eyebrow
tracked(d, (TEXT_X + 2, 196), "PASSIVE SCREEN READER", mono_b, ACCENT2, 3.2)

# wordmark, split so the two halves read at a glance
x = tracked(d, (TEXT_X, 236), "OPEN", display, INK, 3.0)
x = tracked(d, (x, 236), "COLLECTION", display, ACCENT, 3.0)
tracked(d, (x, 236), "READER", display, INK, 3.0)

d.text((TEXT_X + 2, 324), "Reads your Genshin Impact artifacts, weapons and", font=body, fill=DIM)
d.text((TEXT_X + 2, 358), "characters — exports GOOD for Genshin Optimizer.", font=body, fill=DIM)

# stat readout
y = 428
d.line([(TEXT_X + 2, y), (TEXT_X + 2, y + 40)], fill=ACCENT, width=3)
d.text((TEXT_X + 22, y - 2), "495/495", font=mono_b, fill=GOLD)
d.text((TEXT_X + 122, y - 2), "panels perfect", font=mono, fill=FAINT)
d.text((TEXT_X + 22, y + 22), "99.81%", font=mono_b, fill=INK)
d.text((TEXT_X + 122, y + 22), "line accuracy", font=mono, fill=FAINT)

d.text((TEXT_X + 2, 508), "Rust · Tauri · CNN+CTC in-process · Windows", font=mono, fill=FAINT)

out = ROOT / "docs" / "media" / "social-card.png"
img.convert("RGB").save(out)
print(f"wrote {out.relative_to(ROOT)} ({out.stat().st_size // 1024} KB)")
