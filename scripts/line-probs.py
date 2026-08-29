"""Per-character probabilities of the embedded line model on prepared line
images (training/data/lines/*.png or any 32px-high black-on-white line).

    training/.venv/Scripts/python.exe scripts/line-probs.py training/data/lines/076-row3.png

Shows the decoded text and, for every character under 0.9 probability,
the runner-up class — the quickest way to see what the model hesitates on.
"""
import sys
sys.stdout.reconfigure(encoding="utf-8")
from pathlib import Path

import numpy as np
import onnxruntime as ort
from PIL import Image

REPO = Path(__file__).resolve().parent.parent
charset = (REPO / "models/genshin.charset.txt").read_text(encoding="utf-8").split("\n")
classes = [""] + charset  # 0 = CTC blank, then one class per line (a line may be a space)
sess = ort.InferenceSession(str(REPO / "models/genshin.onnx"))
name = sess.get_inputs()[0].name

for path in sys.argv[1:]:
    img = Image.open(path).convert("L")
    if img.height != 32:
        img = img.resize((max(1, round(img.width * 32 / img.height)), 32), Image.BILINEAR)
    canvas = Image.new("L", (512, 32), 255)
    canvas.paste(img.crop((0, 0, min(img.width, 512), 32)), (0, 0))
    x = ((np.asarray(canvas, dtype=np.float32) / 255.0 - 0.5) / 0.5)[None, None]  # as crnn.rs feeds it
    logp = sess.run(None, {name: x})[0][0]  # [T, C] log-probs
    p = np.exp(logp)
    best = p.argmax(axis=1)
    out, prev = [], 0
    for t, k in enumerate(best):
        if k != 0 and k != prev:
            order = np.argsort(-p[t])
            out.append((classes[k], float(p[t, k]), classes[order[1]], float(p[t, order[1]])))
        prev = k
    text = "".join(c for c, *_ in out)
    print(f"== {path}\n   {text!r}  min p = {min(pr for _, pr, *_ in out):.2f}")
    for c, pr, alt, pa in out:
        if pr < 0.9:
            print(f"   {c!r}: {pr:.2f}   runner-up {alt!r}: {pa:.2f}")
