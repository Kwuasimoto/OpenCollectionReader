import type { Character } from "./lib/commands";
import { spaced } from "./lib/labels";

/** Level cap per ascension phase. */
const LEVEL_CAPS = [20, 40, 50, 60, 70, 80, 90];

type Props =
  | { name: string; character: Character; progress?: undefined }
  | { name: string; character?: undefined; progress: { key: string; attributes: boolean; constellation: boolean; talents: boolean } };

/** A finished character entry, or the tabs still missing for one. */
export function CharacterCard(props: Props) {
  const tick = (ok: boolean, label: string) => (
    <span className={ok ? "text-emerald-300" : "text-neutral-500"}>
      {label} {ok ? "✓" : "…"}
    </span>
  );
  if (props.character) {
    const c = props.character;
    return (
      <div className="rounded border border-neutral-800 bg-neutral-900/60 p-3 text-sm">
        <div className="flex items-baseline justify-between gap-3">
          <div className="truncate">
            <span className="font-semibold">{props.name}</span>
            <span className="ml-2 text-neutral-500">
              character · Lv. {c.level}/{LEVEL_CAPS[c.ascension] ?? "?"} · C{c.constellation}
            </span>
          </div>
          <span className="shrink-0 text-xs text-neutral-500">{spaced(c.key)}</span>
        </div>
        <div className="mt-1 text-neutral-400">
          Talents {c.talent.auto} / {c.talent.skill} / {c.talent.burst}
        </div>
      </div>
    );
  }
  const p = props.progress;
  return (
    <div className="rounded border border-neutral-800 bg-neutral-900/60 p-3 text-sm">
      <div className="flex items-baseline justify-between gap-3">
        <div className="truncate">
          <span className="font-semibold">{props.name}</span>
          <span className="ml-2 text-neutral-500">character · reading tabs</span>
        </div>
        <span className="shrink-0 text-xs text-neutral-500">{spaced(p.key)}</span>
      </div>
      <div className="mt-1 flex gap-4">
        {tick(p.attributes, "Attributes")}
        {tick(p.constellation, "Constellation")}
        {tick(p.talents, "Talents")}
      </div>
    </div>
  );
}
