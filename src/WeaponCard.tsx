import type { Weapon } from "./lib/commands";
import { LEVEL_CAPS, RARITY_COLOR, spaced } from "./lib/labels";
import { Pips } from "./Meter";

type Props = { name: string; weapon: Weapon; rarity?: number | null; note?: string };

export function WeaponCard({ name, weapon: w, rarity, note }: Props) {
  return (
    <div className={`relative overflow-hidden border bg-surface-1 px-3.5 py-3 text-sm ${note ? "border-warn/40" : "border-line"}`}>
      <div className="card-swap-in">
      <div className="flex items-baseline gap-3">
        <span className={`font-display text-[10px] font-semibold tracking-[0.18em] uppercase ${note ? "text-warn" : "text-accent"}`}>
          {note ? "Duplicate · weapon" : "Target locked · weapon"}
        </span>
        <span className="ml-auto shrink-0 font-mono text-[10px] text-ink-faint">{w.lock ? "locked" : "unlocked"}</span>
      </div>
      <div className="mt-0.5 flex flex-wrap items-baseline gap-x-3">
        <h3 className="truncate font-display text-lg font-bold tracking-wide">{name}</h3>
        {rarity != null && <span className={`text-xs ${RARITY_COLOR[rarity] ?? "text-ink-dim"}`}>{"★".repeat(rarity)}</span>}
        <span className="font-mono text-[13px] text-ink-dim tabular-nums">
          Lv. <span className="text-ink">{w.level}</span>/{LEVEL_CAPS[w.ascension] ?? "?"} · R<span className="text-ink">{w.refinement}</span>
        </span>
        <span className="self-center">
          <Pips filled={w.refinement} total={5} tone="accent2" />
        </span>
      </div>
      <div className="mt-1.5 text-xs text-ink-dim">
        {spaced(w.key)} {w.location ? `· on ${spaced(w.location)}` : "· unequipped"}
      </div>
      </div>
    </div>
  );
}
