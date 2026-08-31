/** Tiny glanceable meters: values stay textual, these are aria-hidden. */

export function Pips({ filled, total, tone = "accent" }: { filled: number; total: number; tone?: "accent" | "accent2" }) {
  const on = tone === "accent" ? "bg-accent" : "bg-accent-2";
  return (
    <span className="inline-flex items-center gap-[3px]" aria-hidden>
      {Array.from({ length: total }, (_, i) => (
        <span key={i} className={`h-[8px] w-[5px] ${i < filled ? on : "bg-surface-2"}`} />
      ))}
    </span>
  );
}

export function Gauge({ value, max }: { value: number; max: number }) {
  return (
    <span className="inline-block h-[3px] w-10 bg-surface-2 align-middle" aria-hidden>
      <span className="block h-full bg-accent" style={{ width: `${Math.min(100, (value / max) * 100)}%` }} />
    </span>
  );
}
