"""Training lines for the per-game line model.

The images in `data/lines/` are already preprocessed by the Rust side
(`crnn::prepare`: grayscale, dark-on-light, 32 px tall, padded to 512), so
the recognizer and the trainer never disagree about preprocessing. This
module only adds augmentation and turns text into class indices.
"""

from __future__ import annotations

import random
from dataclasses import dataclass
from pathlib import Path

import numpy as np
import torch
from PIL import Image, ImageFilter
from torch.utils.data import Dataset

INPUT_H = 32
INPUT_W = 512
BLANK = 0  # CTC blank; charset[i] is class i + 1


@dataclass
class Sample:
    path: Path
    font: str
    text: str
    sample_id: int


def read_manifest(data_dir: Path) -> list[Sample]:
    samples = []
    for line in (data_dir / "manifest.tsv").read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        rel, font, text = line.split("\t", 2)
        stem = Path(rel).name.split("-")[0]
        # Synthetic lines have no sample id; they train but never validate.
        sample_id = int(stem) if stem.isdigit() else -1
        samples.append(Sample(data_dir / rel, font, text, sample_id))
    return samples


def split(samples: list[Sample], which: str, *, validation: bool = False) -> list[Sample]:
    """Real samples by id parity; synthetic ones join every training split."""
    real = [s for s in samples if s.sample_id >= 0]
    synth = [] if validation else [s for s in samples if s.sample_id < 0]
    if which == "even":
        return [s for s in real if s.sample_id % 2 == 0] + synth
    if which == "odd":
        return [s for s in real if s.sample_id % 2 == 1] + synth
    return real + synth


def build_charset(samples: list[Sample]) -> list[str]:
    return sorted({c for s in samples for c in s.text})


def encode(text: str, index: dict[str, int]) -> list[int]:
    return [index[c] for c in text]


def augment(img: Image.Image, rng: random.Random) -> Image.Image:
    """Small geometric and photometric jitter; keeps the canvas 32x512."""
    background = img.getpixel((0, 0))
    canvas = Image.new("L", (INPUT_W, INPUT_H), background)
    scale = rng.uniform(0.95, 1.05)
    new_h = max(8, min(INPUT_H, round(INPUT_H * scale)))
    resized = img.resize((round(INPUT_W * scale), new_h), Image.BILINEAR)
    dx = rng.randint(-2, 2)
    dy = rng.randint(-2, 2) + (INPUT_H - new_h) // 2
    canvas.paste(resized, (dx, dy))
    if rng.random() < 0.3:
        canvas = canvas.filter(ImageFilter.GaussianBlur(radius=rng.uniform(0.3, 0.8)))
    if rng.random() < 0.3:
        # Sparkles: the character screen scatters bright particles behind
        # its text; after normalization they are small dark specks.
        from PIL import ImageDraw
        d = ImageDraw.Draw(canvas)
        for _ in range(rng.randint(1, 8)):
            x, y, r = rng.randint(0, INPUT_W - 1), rng.randint(0, INPUT_H - 1), rng.randint(0, 1)
            d.ellipse((x - r, y - r, x + r, y + r), fill=rng.randint(0, 90))
    arr = np.asarray(canvas, dtype=np.float32)
    contrast = rng.uniform(0.85, 1.15)
    brightness = rng.uniform(-15, 15)
    arr = (arr - 128.0) * contrast + 128.0 + brightness
    if rng.random() < 0.5:
        arr = arr + np.random.default_rng(rng.randrange(1 << 30)).normal(0.0, 4.0, arr.shape)
    return Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), "L")


def to_tensor(img: Image.Image) -> torch.Tensor:
    arr = np.asarray(img, dtype=np.float32) / 255.0
    arr = (arr - 0.5) / 0.5
    return torch.from_numpy(arr)[None, :, :]  # [1, H, W]


class LineDataset(Dataset):
    def __init__(self, samples: list[Sample], index: dict[str, int], train: bool, seed: int = 0):
        self.samples = samples
        self.index = index
        self.train = train
        self.rng = random.Random(seed)
        self.images = [Image.open(s.path).convert("L") for s in samples]
        for img in self.images:
            assert img.size == (INPUT_W, INPUT_H), f"expected {INPUT_W}x{INPUT_H}, got {img.size}"

    def __len__(self) -> int:
        return len(self.samples)

    def __getitem__(self, i: int):
        img = self.images[i]
        if self.train:
            img = augment(img, self.rng)
        target = torch.tensor(encode(self.samples[i].text, self.index), dtype=torch.long)
        return to_tensor(img), target, self.samples[i].text


def collate(batch):
    images, targets, texts = zip(*batch)
    lengths = torch.tensor([len(t) for t in targets], dtype=torch.long)
    return torch.stack(images), torch.cat(targets), lengths, list(texts)
