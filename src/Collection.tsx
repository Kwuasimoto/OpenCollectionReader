import { useEffect, useMemo, useState, type ReactNode } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { collectionLoad, type Collection as Data } from "./lib/commands";
import { onPipelineEvent } from "./lib/events";
import { LEVEL_CAPS, RARITY_COLOR, SLOT_GLYPHS, formatValue, slotLabel, spaced, statLabel } from "./lib/labels";
import { Gauge, Pips } from "./Meter";

const SLOTS = ["flower", "plume", "sands", "goblet", "circlet"];

/** Compact substat labels for one-line rows. */
const SHORT_STAT: Record<string, string> = {
  hp: "HP",
  hp_: "HP%",
  atk: "ATK",
  atk_: "ATK%",
  def: "DEF",
  def_: "DEF%",
  eleMas: "EM",
  enerRech_: "ER",
  critRate_: "CR",
  critDMG_: "CD",
};

type View = "characters" | "weapons" | "artifacts";

const chip = (active: boolean) =>
  `border px-2.5 py-0.5 font-display text-xs font-medium tracking-wide ${
    active ? "border-accent/50 bg-accent/10 text-accent" : "border-line text-ink-dim hover:text-ink"
  }`;

function Tile({ value, label, sub }: { value: number; label: string; sub?: ReactNode }) {
  return (
    <div className="min-w-32 flex-1 border border-line bg-surface-1 px-3 py-2">
      <div className="font-display text-2xl font-bold tabular-nums">{value}</div>
      <div className="font-display text-[10px] font-semibold tracking-[0.18em] text-ink-faint uppercase">{label}</div>
      {sub && <div className="mt-0.5 font-mono text-[11px] text-ink-faint">{sub}</div>}
    </div>
  );
}

const rarityCounts = (items: { rarity?: number | null }[]) => {
  const counts = new Map<number, number>();
  for (const it of items) if (it.rarity != null) counts.set(it.rarity, (counts.get(it.rarity) ?? 0) + 1);
  return [...counts.entries()].sort((x, y) => y[0] - x[0]);
};

const raritySub = (counts: [number, number][]) =>
  counts.length > 0 && (
    <>
      {counts.map(([r, n], i) => (
        <span key={r}>
          {i > 0 && " · "}
          <span className={RARITY_COLOR[r] ?? ""}>{r}★</span> {n}
        </span>
      ))}
    </>
  );

/** Everything the GOOD file holds, browsable — the file Genshin Optimizer imports. */
export function Collection({ outputPath }: { outputPath: string }) {
  const [data, setData] = useState<Data | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loadedAt, setLoadedAt] = useState<string | null>(null);
  const [view, setView] = useState<View>("characters");
  const [query, setQuery] = useState("");
  const [slot, setSlot] = useState<string | null>(null);
  const [rarity, setRarity] = useState<number | null>(null);

  const load = async () => {
    if (!outputPath) return;
    const r = await collectionLoad(outputPath);
    if (r.success) {
      setData(r.data);
      setError(null);
      setLoadedAt(new Date().toLocaleTimeString());
    } else {
      setError(r.error);
    }
  };

  useEffect(() => {
    void load();
    // Reload (debounced) whenever the pipeline writes something new.
    let timer: ReturnType<typeof setTimeout> | undefined;
    const unlisten = onPipelineEvent((e) => {
      if (e.type === "artifact-logged" || e.type === "weapon-logged" || e.type === "character-logged") {
        clearTimeout(timer);
        timer = setTimeout(() => void load(), 500);
      }
    });
    return () => {
      clearTimeout(timer);
      void unlisten.then((f) => f());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [outputPath]);

  const artifacts = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data?.artifacts ?? [])
      .filter((a) => slot === null || a.slotKey === slot)
      .filter((a) => rarity === null || a.rarity === rarity)
      .filter(
        (a) =>
          !q ||
          [spaced(a.setKey), slotLabel(a.slotKey), statLabel(a.mainStatKey), spaced(a.location), ...a.substats.map((s) => statLabel(s.key))]
            .join(" ")
            .toLowerCase()
            .includes(q),
      )
      .sort((x, y) => spaced(x.setKey).localeCompare(spaced(y.setKey)) || SLOTS.indexOf(x.slotKey) - SLOTS.indexOf(y.slotKey) || y.level - x.level);
  }, [data, query, slot, rarity]);

  const characters = useMemo(
    () => [...(data?.characters ?? [])].sort((x, y) => y.level - x.level || x.key.localeCompare(y.key)),
    [data],
  );
  const weapons = useMemo(
    () => [...(data?.weapons ?? [])].sort((x, y) => y.level - x.level || y.refinement - x.refinement || x.key.localeCompare(y.key)),
    [data],
  );

  const viewButton = (v: View, label: string, count: number) => (
    <button
      onClick={() => setView(v)}
      className={`px-3 py-1 font-display text-xs font-semibold tracking-[0.14em] uppercase transition-colors ${view === v ? "bg-surface-2 text-accent" : "text-ink-faint hover:text-ink-dim"}`}
    >
      {label} <span className="text-ink-faint tabular-nums">{count}</span>
    </button>
  );

  const th = "px-2 py-1.5 text-left font-display text-[10px] font-semibold tracking-[0.14em] uppercase text-ink-faint";
  const td = "px-2 py-1.5 align-top";

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <section className="flex flex-wrap items-stretch gap-2">
        <Tile value={characters.length} label="characters" sub={raritySub(rarityCounts(characters))} />
        <Tile value={weapons.length} label="weapons" sub={raritySub(rarityCounts(weapons))} />
        <Tile value={data?.artifacts.length ?? 0} label="artifacts" sub={raritySub(rarityCounts(data?.artifacts ?? []))} />
        <div className="flex min-w-56 flex-[2] flex-col justify-center gap-1 rounded border border-line bg-surface-1 px-3 py-2 text-xs">
          <div className="flex items-center gap-2">
            <span className="truncate font-mono text-ink-dim" title={outputPath}>
              {outputPath || "no output file chosen"}
            </span>
            <button onClick={() => outputPath && void revealItemInDir(outputPath)} className="shrink-0 rounded border border-line px-2 py-0.5 hover:bg-surface-2">
              Reveal
            </button>
            <button onClick={() => void load()} className="shrink-0 rounded border border-line px-2 py-0.5 hover:bg-surface-2">
              Refresh
            </button>
          </div>
          <div className="text-ink-faint">
            Import it in Genshin Optimizer: Settings → Database → Import → GOOD.
            {loadedAt && <span className="ml-2 text-ink-faint">loaded {loadedAt}</span>}
          </div>
        </div>
      </section>

      {error && <p className="text-sm text-stop">{error}</p>}

      <nav className="flex gap-1 self-start rounded border border-line p-1">
        {viewButton("characters", "Characters", characters.length)}
        {viewButton("weapons", "Weapons", weapons.length)}
        {viewButton("artifacts", "Artifacts", data?.artifacts.length ?? 0)}
      </nav>

      {view === "characters" && (
        <section className="min-h-0 flex-1 overflow-y-auto">
          {characters.length === 0 ? (
            <p className="rounded border border-dashed border-line p-3 text-sm text-ink-faint">
              No characters yet — while scanning, open a character's Attributes, Constellation and Talents tabs.
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
              {characters.map((c) => (
                <div key={c.key} className="rounded border border-line bg-surface-1 p-3 text-sm">
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="flex min-w-0 items-baseline gap-1.5">
                      <span className="name-outline truncate font-display font-bold tracking-wide">{spaced(c.key)}</span>
                      {c.rarity != null && <span className={`text-[10px] ${RARITY_COLOR[c.rarity] ?? "text-ink-faint"}`}>{"★".repeat(c.rarity)}</span>}
                    </span>
                    <span className="flex shrink-0 items-center gap-1.5 text-ink-faint">C{c.constellation} <Pips filled={c.constellation} total={6} /></span>
                  </div>
                  <div className="mt-0.5 text-ink-dim">
                    Lv. {c.level}/{LEVEL_CAPS[c.ascension] ?? "?"}
                  </div>
                  <div className="mt-1 text-xs text-ink-faint">
                    Talents {c.talent.auto} · {c.talent.skill} · {c.talent.burst}
                  </div>
                  <div className="mt-1.5 flex gap-1.5">
                    <Gauge value={c.talent.auto} max={10} />
                    <Gauge value={c.talent.skill} max={10} />
                    <Gauge value={c.talent.burst} max={10} />
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {view === "weapons" && (
        <section className="min-h-0 flex-1 overflow-y-auto">
          {weapons.length === 0 ? (
            <p className="rounded border border-dashed border-line p-3 text-sm text-ink-faint">
              No weapons yet — while scanning, click through Bag → Weapons.
            </p>
          ) : (
            <table className="w-full border-separate border-spacing-0 text-sm">
              <thead className="sticky top-0 bg-surface-0">
                <tr>
                  <th className={th}>Weapon</th>
                  <th className={th}>Level</th>
                  <th className={th}>Refine</th>
                  <th className={th}>Equipped on</th>
                  <th className={th}></th>
                </tr>
              </thead>
              <tbody>
                {weapons.map((w, i) => (
                  <tr key={i} className="border-line odd:bg-surface-2/40">
                    <td className={`${td} font-medium`}>
                      {w.rarity != null && <span className={`mr-1.5 text-xs ${RARITY_COLOR[w.rarity] ?? "text-ink-faint"}`}>{"★".repeat(w.rarity)}</span>}
                      {spaced(w.key)}
                    </td>
                    <td className={`${td} font-mono tabular-nums text-ink`}>
                      {w.level}/{LEVEL_CAPS[w.ascension] ?? "?"}
                    </td>
                    <td className={`${td} font-mono tabular-nums text-ink`}>R{w.refinement} <Pips filled={w.refinement} total={5} tone="accent2" /></td>
                    <td className={`${td} text-ink-dim`}>{w.location ? spaced(w.location) : "—"}</td>
                    <td className={`${td} text-ink-faint`}>{w.lock ? <span className="inline-block opacity-60 [filter:grayscale(1)]">🔒</span> : ""}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
      )}

      {view === "artifacts" && (
        <>
          <section className="flex flex-wrap items-center gap-2">
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search set, stat, character…"
              spellCheck={false}
              className="w-56 rounded border border-line bg-surface-1 px-2 py-1 text-xs"
            />
            <button onClick={() => setSlot(null)} className={chip(slot === null)}>
              All slots
            </button>
            {SLOTS.map((s) => (
              <button key={s} onClick={() => setSlot(slot === s ? null : s)} className={chip(slot === s)}>
                {slotLabel(s)}
              </button>
            ))}
            <span className="mx-1 h-4 w-px bg-surface-2" />
            {[5, 4, 3].map((r) => (
              <button key={r} onClick={() => setRarity(rarity === r ? null : r)} className={chip(rarity === r)}>
                {r}★
              </button>
            ))}
            {(query || slot !== null || rarity !== null) && (
              <span className="text-xs text-ink-faint">
                {artifacts.length} of {data?.artifacts.length ?? 0}
              </span>
            )}
          </section>
          <section className="min-h-0 flex-1 overflow-y-auto">
            {artifacts.length === 0 ? (
              <p className="rounded border border-dashed border-line p-3 text-sm text-ink-faint">
                {data?.artifacts.length ? "Nothing matches the filters." : "No artifacts yet — while scanning, click through Bag → Artifacts."}
              </p>
            ) : (
              <table className="w-full border-separate border-spacing-0 text-sm">
                <thead className="sticky top-0 bg-surface-0">
                  <tr>
                    <th className={th}>Set</th>
                    <th className={th}>Slot</th>
                    <th className={th}>Main stat</th>
                    <th className={th}>Lv</th>
                    <th className={th}>Substats</th>
                    <th className={th}>Equipped on</th>
                    <th className={th}></th>
                  </tr>
                </thead>
                <tbody>
                  {artifacts.map((a, i) => (
                    <tr key={i} className="odd:bg-surface-2/40">
                      <td className={`${td} font-medium`}>
                        <span className={`mr-1.5 text-xs ${RARITY_COLOR[a.rarity] ?? "text-ink-faint"}`}>{a.rarity}★</span>
                        {spaced(a.setKey)}
                      </td>
                      <td className={`${td} text-ink-dim`}><span className="text-ink-faint">{SLOT_GLYPHS[a.slotKey] ?? ""}</span> {slotLabel(a.slotKey)}</td>
                      <td className={`${td} text-ink`}>{statLabel(a.mainStatKey)}</td>
                      <td className={`${td} font-mono tabular-nums text-ink`}>+{a.level}</td>
                      <td className={`${td} text-xs text-ink-dim`}>
                        {a.substats.map((s, j) => (
                          <span key={j} className={s.unactivated ? "text-ink-faint" : undefined}>
                            {j > 0 && " · "}
                            {SHORT_STAT[s.key] ?? statLabel(s.key)} {formatValue(s.key, s.value)}
                          </span>
                        ))}
                      </td>
                      <td className={`${td} text-ink-dim`}>{a.location ? spaced(a.location) : "—"}</td>
                      <td className={`${td} text-ink-faint`}>{a.lock ? <span className="inline-block opacity-60 [filter:grayscale(1)]">🔒</span> : ""}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
        </>
      )}
    </div>
  );
}
