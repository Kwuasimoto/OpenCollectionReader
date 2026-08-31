import type { Artifact } from "./lib/events";
import { SLOT_GLYPHS, formatValue, slotLabel, spaced, statLabel } from "./lib/labels";

const RARITY_COLOR: Record<number, string> = { 5: "text-rarity-5", 4: "text-rarity-4", 3: "text-rarity-3" };

type Props = { name: string; artifact: Artifact; note?: string };

export function ArtifactCard({ name, artifact: a, note }: Props) {
  return (
    <div className={`relative overflow-hidden border bg-surface-1 px-3.5 py-3 text-sm ${note ? "border-warn/40" : "border-line"}`}>
      <div className="flex items-baseline gap-3">
        <span className={`font-display text-[10px] font-semibold tracking-[0.18em] uppercase ${note ? "text-warn" : "text-accent"}`}>
          {note ? "Duplicate · artifact" : "Target locked · artifact"}
        </span>
        <span className="ml-auto shrink-0 font-mono text-[10px] text-ink-faint">{a.lock ? "locked" : "unlocked"}</span>
      </div>
      <div className="mt-0.5 flex flex-wrap items-baseline gap-x-3">
        <h3 className="truncate font-display text-lg font-bold tracking-wide">{name}</h3>
        <span className="text-ink-dim">
          <span className={RARITY_COLOR[a.rarity] ?? "text-ink-dim"}>{"★".repeat(a.rarity)}</span> ·{" "}
          <span className="text-ink-faint">{SLOT_GLYPHS[a.slotKey] ?? ""}</span> {slotLabel(a.slotKey)} · +{a.level}
        </span>
      </div>
      <div className="mt-1.5 font-mono text-[13px] text-ink">
        {statLabel(a.mainStatKey)} <span className="text-ink-faint">·</span> <span className="text-ink-dim">{spaced(a.setKey)}</span>
      </div>
      <ul className="mt-2 grid grid-cols-2 gap-x-5 gap-y-0.5 font-mono text-xs text-ink-dim tabular-nums">
        {a.substats.map((s) => (
          <li key={s.key} className={s.unactivated ? "text-ink-faint" : undefined}>
            {statLabel(s.key)} <span className={s.unactivated ? undefined : "text-ink"}>+{formatValue(s.key, s.value)}</span>
          </li>
        ))}
      </ul>
      <div className="mt-2 text-xs text-ink-dim">{a.location ? `on ${spaced(a.location)}` : "unequipped"}</div>
    </div>
  );
}
