import type { Weapon } from "./lib/commands";
import { spaced } from "./lib/labels";

/** Level cap per ascension phase, as the badge shows `Lv. level/cap`. */
const LEVEL_CAPS = [20, 40, 50, 60, 70, 80, 90];

type Props = { name: string; weapon: Weapon; note?: string };

export function WeaponCard({ name, weapon: w, note }: Props) {
  return (
    <div className="rounded border border-neutral-800 bg-neutral-900/60 p-3 text-sm">
      <div className="flex items-baseline justify-between gap-3">
        <div className="truncate">
          <span className="font-semibold">{name}</span>
          <span className="ml-2 text-neutral-500">
            weapon · Lv. {w.level}/{LEVEL_CAPS[w.ascension] ?? "?"} · R{w.refinement}
          </span>
        </div>
        <span className="shrink-0 text-xs text-neutral-500">
          {w.lock ? "locked" : "unlocked"}
          {note ? ` · ${note}` : ""}
        </span>
      </div>
      <div className="mt-1 text-neutral-400">
        {spaced(w.key)}
        {w.location ? ` · on ${spaced(w.location)}` : " · unequipped"}
      </div>
    </div>
  );
}
