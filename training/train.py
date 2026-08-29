"""Train the per-game line reader and export it for the Rust recognizer.

    python train.py --split even        # train on even sample ids, validate on odd
    python train.py --split all         # train on everything, ship the model

Writes models/<game>.onnx and models/<game>.charset.txt at the repo root.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
import time
from pathlib import Path

import numpy as np
import torch
from torch import nn
from torch.utils.data import DataLoader

from dataset import BLANK, INPUT_H, INPUT_W, LineDataset, build_charset, collate, read_manifest, split
from model import LineReader, greedy_decode

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parent


def cer(pred: str, truth: str) -> float:
    """Character error rate via Levenshtein distance."""
    if not truth:
        return 0.0 if not pred else 1.0
    prev = list(range(len(truth) + 1))
    for i, pc in enumerate(pred, 1):
        cur = [i]
        for j, tc in enumerate(truth, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (pc != tc)))
        prev = cur
    return prev[-1] / len(truth)


def evaluate(model: nn.Module, loader: DataLoader, charset: list[str], device) -> tuple[float, float, list[tuple[str, str]]]:
    model.eval()
    exact, total, cer_sum = 0, 0, 0.0
    wrong: list[tuple[str, str]] = []
    with torch.no_grad():
        for images, _, _, texts in loader:
            preds = greedy_decode(model(images.to(device)).cpu(), charset)
            for p, t in zip(preds, texts):
                total += 1
                exact += p == t
                cer_sum += cer(p, t)
                if p != t:
                    wrong.append((p, t))
    return exact / max(total, 1), cer_sum / max(total, 1), wrong


def export(model: nn.Module, charset: list[str], game: str, device) -> None:
    models_dir = REPO / "models"
    models_dir.mkdir(exist_ok=True)
    onnx_path = models_dir / f"{game}.onnx"
    model.eval().cpu()
    dummy = torch.zeros(1, 1, INPUT_H, INPUT_W)
    torch.onnx.export(
        model,
        dummy,
        str(onnx_path),
        input_names=["image"],
        output_names=["logits"],
        opset_version=13,
        dynamo=False,
    )
    (models_dir / f"{game}.charset.txt").write_text("".join(c + "\n" for c in charset), encoding="utf-8")

    # Round-trip: onnxruntime must agree with torch on a real-looking input.
    import onnxruntime as ort

    sess = ort.InferenceSession(str(onnx_path), providers=["CPUExecutionProvider"])
    x = torch.rand(1, 1, INPUT_H, INPUT_W) * 2 - 1
    with torch.no_grad():
        ref = model(x).numpy()
    out = sess.run(None, {"image": x.numpy()})[0]
    diff = float(np.abs(ref - out).max())
    print(f"exported {onnx_path} ({onnx_path.stat().st_size / 1e6:.1f} MB); onnxruntime max |diff| = {diff:.2e}")
    model.to(device)


def main() -> None:
    # Windows consoles default to cp1252; keep progress lines printable anywhere.
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    ap = argparse.ArgumentParser()
    ap.add_argument("--split", choices=["even", "odd", "all"], default="even")
    ap.add_argument("--epochs", type=int, default=40)
    ap.add_argument("--batch", type=int, default=16)
    ap.add_argument("--lr", type=float, default=1e-3)
    ap.add_argument("--game", default="genshin")
    ap.add_argument("--data", default=str(ROOT / "data"))
    ap.add_argument("--run", default=time.strftime("run-%Y%m%d-%H%M"), help="name under training/runs/ for metrics.csv, config.json, summary.json, metrics.png")
    args = ap.parse_args()

    torch.manual_seed(0)
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    samples = read_manifest(Path(args.data))
    charset = build_charset(samples)  # the full vocabulary, whatever the split
    index = {c: i + 1 for i, c in enumerate(charset)}
    train_samples = split(samples, args.split)
    val_samples = split(samples, {"even": "odd", "odd": "even", "all": "all"}[args.split], validation=True)
    print(f"{len(samples)} lines, charset {len(charset)}, train {len(train_samples)}, val {len(val_samples)}, device {device}")
    run_dir = ROOT / "runs" / args.run
    run_dir.mkdir(parents=True, exist_ok=True)
    synthetic = sum(1 for s in samples if s.sample_id < 0)
    (run_dir / "config.json").write_text(
        json.dumps(
            {
                "run": args.run,
                "started": time.strftime("%Y-%m-%d %H:%M:%S"),
                "split": args.split,
                "epochs": args.epochs,
                "batch": args.batch,
                "lr": args.lr,
                "game": args.game,
                "lines": {"real": len(samples) - synthetic, "synthetic": synthetic, "train": len(train_samples), "val": len(val_samples)},
                "charset": len(charset),
                "device": str(device),
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    metrics = (run_dir / "metrics.csv").open("w", encoding="utf-8", newline="")
    metrics.write("epoch,loss,val_line_acc,val_cer,seconds\n")

    train_loader = DataLoader(LineDataset(train_samples, index, train=True), batch_size=args.batch, shuffle=True, collate_fn=collate)
    val_loader = DataLoader(LineDataset(val_samples, index, train=False), batch_size=args.batch, shuffle=False, collate_fn=collate)

    model = LineReader(len(charset) + 1).to(device)
    print(f"parameters: {sum(p.numel() for p in model.parameters()) / 1e6:.2f}M")
    ctc = nn.CTCLoss(blank=BLANK, zero_infinity=True)
    opt = torch.optim.AdamW(model.parameters(), lr=args.lr, weight_decay=1e-4)
    steps = args.epochs * max(1, len(train_loader))
    sched = torch.optim.lr_scheduler.LambdaLR(opt, lambda s: 0.5 * (1 + math.cos(math.pi * min(s, steps) / steps)))

    best = -1.0
    for epoch in range(1, args.epochs + 1):
        model.train()
        t0 = time.time()
        loss_sum = 0.0
        for images, targets, lengths, _ in train_loader:
            images = images.to(device)
            log_probs = model(images)  # [B, T, C]
            T = log_probs.shape[1]
            input_lengths = torch.full((images.shape[0],), T, dtype=torch.long)
            loss = ctc(log_probs.permute(1, 0, 2), targets, input_lengths, lengths)
            opt.zero_grad()
            loss.backward()
            nn.utils.clip_grad_norm_(model.parameters(), 5.0)
            opt.step()
            sched.step()
            loss_sum += loss.item()
        acc, char_err, wrong = evaluate(model, val_loader, charset, device)
        print(f"epoch {epoch:3d}  loss {loss_sum / max(1, len(train_loader)):.3f}  val line-acc {acc * 100:5.1f}%  CER {char_err * 100:4.2f}%  ({time.time() - t0:.0f}s)")
        metrics.write(f"{epoch},{loss_sum / max(1, len(train_loader)):.4f},{acc * 100:.2f},{char_err * 100:.3f},{time.time() - t0:.0f}\n")
        metrics.flush()
        if acc >= best:
            best = acc
            torch.save(model.state_dict(), ROOT / f"{args.game}-{args.split}.pt")
            if wrong:
                print("   sample errors: " + "; ".join(f"{p!r} != {t!r}" for p, t in wrong[:4]))

    model.load_state_dict(torch.load(ROOT / f"{args.game}-{args.split}.pt", map_location=device))
    metrics.close()
    acc, char_err, wrong = evaluate(model, val_loader, charset, device)
    print(f"best val line-acc {acc * 100:.1f}%  CER {char_err * 100:.2f}%  ({len(wrong)} wrong of {len(val_samples)})")
    (run_dir / "summary.json").write_text(
        json.dumps(
            {
                "run": args.run,
                "finished": time.strftime("%Y-%m-%d %H:%M:%S"),
                "best_val_line_acc": round(acc * 100, 2),
                "best_val_cer": round(char_err * 100, 3),
                "val_wrong": len(wrong),
                "val_total": len(val_samples),
                "parameters": sum(p.numel() for p in model.parameters()),
                "model": f"models/{args.game}.onnx",
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    try:
        import plot as plot_module

        rows = plot_module.rows_from_csv(run_dir / "metrics.csv")
        plot_module.plot(rows, run_dir / "metrics.png", f"{args.run}: {len(rows)} epochs")
        print(plot_module.markdown(rows, args.run))
    except Exception as e:  # a missing matplotlib must not lose the model
        print(f"(plot skipped: {e})")
    for p, t in wrong[:30]:
        print(f"   {p!r} != {t!r}")
    export(model, charset, args.game, device)


if __name__ == "__main__":
    main()
