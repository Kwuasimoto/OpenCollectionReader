"""CNN + CTC line reader. No recurrent layers: the game's text is short,
fixed-font and single-line, so a column-wise convolutional classifier is
enough, exports cleanly to ONNX, and runs in ~1 ms in tract.

Input  [B, 1, 32, 512]  (grayscale, dark text on light, normalized to [-1, 1])
Output [B, 128, C]      log-probabilities per time step; class 0 is the CTC blank.
"""

from __future__ import annotations

import torch
from torch import nn

TIME_STEPS = 128  # 512 / 4


def block(cin: int, cout: int, kernel=3, padding=1) -> nn.Sequential:
    return nn.Sequential(
        nn.Conv2d(cin, cout, kernel, padding=padding, bias=False),
        nn.BatchNorm2d(cout),
        nn.ReLU(inplace=True),
    )


class LineReader(nn.Module):
    def __init__(self, classes: int):
        super().__init__()
        self.features = nn.Sequential(
            block(1, 32),
            nn.MaxPool2d(2, 2),  # 16 x 256
            block(32, 64),
            nn.MaxPool2d(2, 2),  # 8 x 128
            block(64, 128),
            block(128, 128),
            nn.MaxPool2d((2, 1), (2, 1)),  # 4 x 128
            block(128, 256),
            nn.MaxPool2d((2, 1), (2, 1)),  # 2 x 128
            block(256, 256, kernel=(2, 1), padding=0),  # 1 x 128
        )
        self.classifier = nn.Conv2d(256, classes, 1)

    def forward(self, x: torch.Tensor) -> torch.Tensor:
        f = self.features(x)  # [B, 256, 1, T]
        logits = self.classifier(f)  # [B, C, 1, T]
        logits = logits.squeeze(2).permute(0, 2, 1)  # [B, T, C]
        return torch.log_softmax(logits, dim=2)


def greedy_decode(log_probs: torch.Tensor, charset: list[str]) -> list[str]:
    """`log_probs` is [B, T, C]. Collapse repeats, drop blanks."""
    best = log_probs.argmax(dim=2)  # [B, T]
    out = []
    for row in best.tolist():
        chars = []
        prev = 0
        for cls in row:
            if cls != 0 and cls != prev:
                chars.append(charset[cls - 1])
            prev = cls
        out.append("".join(chars))
    return out
