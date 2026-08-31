import { useEffect, useRef } from "react";

/** Accent hues from the theme tokens (index.css), as rgb triplets. */
const A = "167, 139, 250";
const A2 = "34, 211, 238";

/** Deterministic RNG so the art is identical every launch. */
function mulberry(seed: number) {
  let s = seed | 0;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** The calibration-sheet line art: blueprint grid, ruler ticks, nested
 *  rotated squares, plus-marks, a hatched patch, an oscilloscope trace
 *  and scattered data bits — all at whisper alpha behind the panels. */
function draw(canvas: HTMLCanvasElement) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth;
  const h = canvas.clientHeight;
  if (w === 0 || h === 0) return;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const x = canvas.getContext("2d");
  if (!x) return;
  x.scale(dpr, dpr);
  x.clearRect(0, 0, w, h);
  const rnd = mulberry(7);

  // blueprint grid
  x.lineWidth = 1;
  for (let gx = 0; gx <= w; gx += 24) {
    x.strokeStyle = `rgba(${A}, ${gx % 120 ? 0.022 : 0.05})`;
    x.beginPath();
    x.moveTo(gx + 0.5, 0);
    x.lineTo(gx + 0.5, h);
    x.stroke();
  }
  for (let gy = 0; gy <= h; gy += 24) {
    x.strokeStyle = `rgba(${A}, ${gy % 120 ? 0.022 : 0.05})`;
    x.beginPath();
    x.moveTo(0, gy + 0.5);
    x.lineTo(w, gy + 0.5);
    x.stroke();
  }

  // ruler ticks along the left edge (the top sits under the titlebar)
  x.strokeStyle = `rgba(${A2}, 0.12)`;
  for (let gy = 0; gy <= h; gy += 12) {
    const t = gy % 120 ? (gy % 60 ? 3 : 5) : 8;
    x.beginPath();
    x.moveTo(0, gy + 0.5);
    x.lineTo(t, gy + 0.5);
    x.stroke();
  }

  // plus-marks on grid intersections
  const marks = Math.round((w * h) / 13000);
  for (let i = 0; i < marks; i++) {
    const px = 24 * Math.floor((rnd() * w) / 24);
    const py = 24 * Math.floor((rnd() * h) / 24);
    const r = rnd() < 0.2 ? 5 : 3;
    x.strokeStyle = `rgba(${rnd() < 0.3 ? A2 : A}, ${0.05 + rnd() * 0.06})`;
    x.beginPath();
    x.moveTo(px - r, py + 0.5);
    x.lineTo(px + r, py + 0.5);
    x.moveTo(px + 0.5, py - r);
    x.lineTo(px + 0.5, py + r);
    x.stroke();
  }

  // nested rotated square clusters
  const cluster = (cx: number, cy: number, base: number, n: number, rot: number, col: string) => {
    x.save();
    x.translate(cx, cy);
    x.rotate(rot);
    for (let i = 0; i < n; i++) {
      const half = base - i * (base / (n + 0.5));
      x.strokeStyle = `rgba(${col}, ${0.05 + i * 0.018})`;
      x.strokeRect(-half, -half, half * 2, half * 2);
    }
    x.restore();
  };
  cluster(w * 0.1, h * 0.82, 78, 4, Math.PI / 4, A);
  cluster(w * 0.87, h * 0.2, 56, 3, 0.32, A2);
  cluster(w * 0.5, h, 100, 5, Math.PI / 4, A);

  // hatched patch
  const hx = w * 0.72;
  const hy = h * 0.72;
  x.save();
  x.beginPath();
  x.rect(hx, hy, 132, 132);
  x.clip();
  x.strokeStyle = `rgba(${A}, 0.06)`;
  for (let d = -140; d < 280; d += 7) {
    x.beginPath();
    x.moveTo(hx + d, hy);
    x.lineTo(hx + d + 132, hy + 132);
    x.stroke();
  }
  x.restore();
  x.strokeStyle = `rgba(${A}, 0.1)`;
  x.strokeRect(hx + 0.5, hy + 0.5, 132, 132);

  // oscilloscope trace (stepped) across the lower third
  x.strokeStyle = `rgba(${A2}, 0.1)`;
  x.lineWidth = 1.5;
  x.beginPath();
  let ty = h * 0.67;
  x.moveTo(0, ty);
  for (let tx = 0; tx < w; tx += 16) {
    if (rnd() < 0.4) {
      ty = h * 0.62 + rnd() * h * 0.11;
      x.lineTo(tx, ty);
    }
    x.lineTo(tx + 16, ty);
  }
  x.stroke();
  x.lineWidth = 1;

  // scattered data bits
  const bits = Math.round((w * h) / 24000);
  for (let i = 0; i < bits; i++) {
    const s = 2 + rnd() * 4;
    x.fillStyle = `rgba(${rnd() < 0.35 ? A2 : A}, ${0.07 + rnd() * 0.07})`;
    x.fillRect(rnd() * w, rnd() * h, s, s);
  }
}

/** Ambient line art behind the whole window (panels paint over it). */
export function Backdrop() {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    draw(canvas);
    let timer: ReturnType<typeof setTimeout> | undefined;
    const onResize = () => {
      clearTimeout(timer);
      timer = setTimeout(() => draw(canvas), 150);
    };
    window.addEventListener("resize", onResize);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("resize", onResize);
    };
  }, []);

  return (
    <div className="pointer-events-none absolute inset-0 z-0 overflow-hidden" aria-hidden>
      <canvas ref={ref} className="absolute inset-0 h-full w-full" />
      <div className="orbit-square absolute top-40 -right-28 h-[340px] w-[340px]" />
      <div className="absolute inset-0 bg-[radial-gradient(120%_90%_at_50%_35%,transparent_55%,rgba(4,6,11,0.5))]" />
    </div>
  );
}
