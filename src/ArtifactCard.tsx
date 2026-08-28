import type { Artifact } from "./lib/events";
import { formatValue, slotLabel, spaced, statLabel } from "./lib/labels";

type Props = { name: string; artifact: Artifact; note?: string };

export function ArtifactCard({ name, artifact: a, note }: Props) {
  return (
    <div className="rounded border border-neutral-800 bg-neutral-900/60 p-3 text-sm">
      <div className="flex items-baseline justify-between gap-3">
        <div className="truncate">
          <span className="font-semibold">{name}</span>
          <span className="ml-2 text-neutral-500">
            {slotLabel(a.slotKey)} · +{a.level} · <span className="text-amber-300">{"★".repeat(a.rarity)}</span>
          </span>
        </div>
        <span className="shrink-0 text-xs text-neutral-500">
          {a.lock ? "locked" : "unlocked"}
          {note ? ` · ${note}` : ""}
        </span>
      </div>
      <div className="mt-1 text-neutral-400">
        {spaced(a.setKey)} · {statLabel(a.mainStatKey)}
        {a.location ? ` · on ${spaced(a.location)}` : " · unequipped"}
      </div>
      <ul className="mt-2 grid grid-cols-2 gap-x-4 text-neutral-300">
        {a.substats.map((s) => (
          <li key={s.key}>
            {statLabel(s.key)} +{formatValue(s.key, s.value)}
          </li>
        ))}
      </ul>
    </div>
  );
}
