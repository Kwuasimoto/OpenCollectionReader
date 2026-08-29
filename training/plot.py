"""Graph a training run: loss, validation line accuracy and CER per epoch.

    python plot.py runs/<run>                 # from that run's metrics.csv
    python plot.py --log data/train-run4.log --run run4   # from a plain train.py log

Writes runs/<run>/metrics.png (and, from a log, runs/<run>/metrics.csv) and
prints a Markdown table of the run for the README.
"""

import argparse
import csv
import re
import sys
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

ROOT = Path(__file__).resolve().parent
EPOCH = re.compile(r"^epoch\s+(\d+)\s+loss\s+([\d.]+)\s+val line-acc\s+([\d.]+)%\s+CER\s+([\d.]+)%\s+\((\d+)s\)")
FIELDS = ["epoch", "loss", "val_line_acc", "val_cer", "seconds"]


def rows_from_log(path: Path) -> list[dict]:
    rows = []
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        m = EPOCH.match(line.strip())
        if m:
            e, loss, acc, cer, sec = m.groups()
            rows.append({"epoch": int(e), "loss": float(loss), "val_line_acc": float(acc), "val_cer": float(cer), "seconds": int(sec)})
    return rows


def rows_from_csv(path: Path) -> list[dict]:
    with path.open(encoding="utf-8") as f:
        return [{k: (int(v) if k in ("epoch", "seconds") else float(v)) for k, v in r.items()} for r in csv.DictReader(f)]


def write_csv(path: Path, rows: list[dict]) -> None:
    with path.open("w", encoding="utf-8", newline="") as f:
        w = csv.DictWriter(f, fieldnames=FIELDS)
        w.writeheader()
        w.writerows(rows)


def plot(rows: list[dict], out: Path, title: str) -> None:
    epochs = [r["epoch"] for r in rows]
    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(11, 4), dpi=110)
    ax1.plot(epochs, [r["loss"] for r in rows], color="#d97706", marker="o", ms=3)
    ax1.set_yscale("log")
    ax1.set_xlabel("epoch")
    ax1.set_ylabel("CTC loss (log)")
    ax1.set_title("training loss")
    ax1.grid(alpha=0.3)
    ax2.plot(epochs, [r["val_line_acc"] for r in rows], color="#059669", marker="o", ms=3, label="line accuracy %")
    ax2.set_ylim(min(90, min(r["val_line_acc"] for r in rows) - 1), 100.5)
    ax2.set_xlabel("epoch")
    ax2.set_ylabel("validation line accuracy %", color="#059669")
    ax2.grid(alpha=0.3)
    ax3 = ax2.twinx()
    ax3.plot(epochs, [r["val_cer"] for r in rows], color="#dc2626", marker="s", ms=3, label="CER %")
    ax3.set_ylabel("character error rate %", color="#dc2626")
    ax3.set_ylim(0, max(1.0, max(r["val_cer"] for r in rows) * 1.2))
    ax2.set_title("validation")
    fig.suptitle(title)
    fig.tight_layout()
    fig.savefig(out)


def markdown(rows: list[dict], name: str) -> str:
    best = max(rows, key=lambda r: (r["val_line_acc"], -r["val_cer"]))
    last = rows[-1]
    total_min = sum(r["seconds"] for r in rows) / 60
    return "\n".join(
        [
            f"| run | epochs | best line acc | best CER | final loss | time |",
            f"|---|---|---|---|---|---|",
            f"| {name} | {last['epoch']} | {best['val_line_acc']:.1f}% (epoch {best['epoch']}) | {best['val_cer']:.2f}% | {last['loss']:.3f} | {total_min:.0f} min |",
        ]
    )


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("run_dir", nargs="?", help="runs/<run> holding metrics.csv")
    ap.add_argument("--log", help="a plain train.py log to plot instead")
    ap.add_argument("--run", help="run name when plotting from a log")
    args = ap.parse_args()
    if args.log:
        if not args.run:
            sys.exit("--run <name> is required with --log")
        run_dir = ROOT / "runs" / args.run
        run_dir.mkdir(parents=True, exist_ok=True)
        rows = rows_from_log(Path(args.log))
        write_csv(run_dir / "metrics.csv", rows)
    else:
        run_dir = Path(args.run_dir or "")
        if not (run_dir / "metrics.csv").exists():
            sys.exit(f"no metrics.csv in {run_dir}")
        rows = rows_from_csv(run_dir / "metrics.csv")
    if not rows:
        sys.exit("no epochs found")
    plot(rows, run_dir / "metrics.png", f"{run_dir.name}: {len(rows)} epochs")
    print(f"wrote {run_dir / 'metrics.png'}")
    print(markdown(rows, run_dir.name))


if __name__ == "__main__":
    main()
