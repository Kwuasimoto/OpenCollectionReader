import type { Character } from "./lib/commands";
import { LEVEL_CAPS, RARITY_COLOR, spaced } from "./lib/labels";
import { Gauge, Pips } from "./Meter";

type Props =
  | { name: string; character: Character; rarity?: number | null; progress?: undefined }
  | { name: string; character?: undefined; rarity?: undefined; progress: { key: string; attributes: boolean; constellation: boolean; talents: boolean } };

/** A finished character entry, or the tabs still missing for one. */
export function CharacterCard(props: Props) {
  const tick = (ok: boolean, label: string) => (
    <span className={`font-mono text-xs ${ok ? "text-go" : "text-ink-faint"}`}>
      {label} {ok ? "✓" : "…"}
    </span>
  );
  if (props.character) {
    const c = props.character;
    const rarity = props.rarity;
    return (
      <div className="relative overflow-hidden border border-line bg-surface-1 px-3.5 py-3 text-sm">
        <div className="card-swap-in">
        <div className="flex items-baseline gap-3">
          <span className="font-display text-[10px] font-semibold tracking-[0.18em] text-accent uppercase">
            Target locked · character
          </span>
          <span className="ml-auto shrink-0 font-mono text-[10px] text-ink-faint">{spaced(c.key)}</span>
        </div>
        <div className="mt-0.5 flex flex-wrap items-baseline gap-x-3">
          <h3 className="name-outline truncate font-display text-lg font-bold tracking-wide">{props.name}</h3>
          {rarity != null && <span className={`text-xs ${RARITY_COLOR[rarity] ?? "text-ink-dim"}`}>{"★".repeat(rarity)}</span>}
          <span className="font-mono text-[13px] text-ink-dim tabular-nums">
            Lv. <span className="text-ink">{c.level}</span>/{LEVEL_CAPS[c.ascension] ?? "?"} · C<span className="text-ink">{c.constellation}</span>
          </span>
          <span className="self-center">
            <Pips filled={c.constellation} total={6} />
          </span>
        </div>
        <div className="mt-1.5 font-mono text-xs text-ink-dim tabular-nums">
          Talents <span className="text-ink">{c.talent.auto}</span> · <span className="text-ink">{c.talent.skill}</span> ·{" "}
          <span className="text-ink">{c.talent.burst}</span>
        </div>
        <div className="mt-1 flex gap-1.5">
          <Gauge value={c.talent.auto} max={10} />
          <Gauge value={c.talent.skill} max={10} />
          <Gauge value={c.talent.burst} max={10} />
        </div>
        </div>
      </div>
    );
  }
  const p = props.progress;
  return (
    <div className="relative overflow-hidden border border-line bg-surface-1 px-3.5 py-3 text-sm">
      <div className="card-swap-in">
      <div className="flex items-baseline gap-3">
        <span className="font-display text-[10px] font-semibold tracking-[0.18em] text-ink-dim uppercase">
          Reading character · tabs
        </span>
        <span className="ml-auto shrink-0 font-mono text-[10px] text-ink-faint">{spaced(p.key)}</span>
      </div>
      <h3 className="name-outline mt-0.5 truncate font-display text-lg font-bold tracking-wide">{props.name}</h3>
      <div className="mt-1.5 flex gap-4">
        {tick(p.attributes, "Attributes")}
        {tick(p.constellation, "Constellation")}
        {tick(p.talents, "Talents")}
      </div>
      </div>
    </div>
  );
}
