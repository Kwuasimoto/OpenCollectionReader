import { useEffect, useMemo, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { collectionLoad, type Collection as Data } from "./lib/commands";
import { onPipelineEvent } from "./lib/events";
import { formatValue, slotLabel, spaced, statLabel } from "./lib/labels";

/** Level cap per ascension phase. */
const LEVEL_CAPS = [20, 40, 50, 60, 70, 80, 90];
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
  `rounded-full border px-2.5 py-0.5 text-xs ${
    active ? "border-neutral-500 bg-neutral-800 text-white" : "border-neutral-800 text-neutral-400 hover:text-neutral-200"
  }`;

function Tile({ value, label, sub }: { value: number; label: string; sub?: string }) {
  return (
    <div className="min-w-32 flex-1 rounded border border-neutral-800 bg-neutral-900/60 px-3 py-2">
      <div className="text-2xl font-semibold tabular-nums">{value}</div>
      <div className="text-xs text-neutral-400">{label}</div>
      {sub && <div className="mt-0.5 text-[11px] text-neutral-500">{sub}</div>}
    </div>
  );
}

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

  const byRarity = useMemo(() => {
    const counts = new Map<number, number>();
    for (const a of data?.artifacts ?? []) counts.set(a.rarity, (counts.get(a.rarity) ?? 0) + 1);
    return [...counts.entries()].sort((x, y) => y[0] - x[0]);
  }, [data]);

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
      className={`rounded px-3 py-1 text-sm ${view === v ? "bg-neutral-800 text-white" : "text-neutral-400 hover:text-neutral-200"}`}
    >
      {label} <span className="text-neutral-500 tabular-nums">{count}</span>
    </button>
  );

  const th = "px-2 py-1.5 text-left text-[11px] font-medium uppercase tracking-wide text-neutral-500";
  const td = "px-2 py-1.5 align-top";

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <section className="flex flex-wrap items-stretch gap-2">
        <Tile value={characters.length} label="characters" />
        <Tile value={weapons.length} label="weapons" />
        <Tile
          value={data?.artifacts.length ?? 0}
          label="artifacts"
          sub={byRarity.map(([r, n]) => `${r}★ ${n}`).join(" · ") || undefined}
        />
        <div className="flex min-w-56 flex-[2] flex-col justify-center gap-1 rounded border border-neutral-800 bg-neutral-900/60 px-3 py-2 text-xs">
          <div className="flex items-center gap-2">
            <span className="truncate font-mono text-neutral-400" title={outputPath}>
              {outputPath || "no output file chosen"}
            </span>
            <button onClick={() => outputPath && void revealItemInDir(outputPath)} className="shrink-0 rounded border border-neutral-700 px-2 py-0.5 hover:bg-neutral-800">
              Reveal
            </button>
            <button onClick={() => void load()} className="shrink-0 rounded border border-neutral-700 px-2 py-0.5 hover:bg-neutral-800">
              Refresh
            </button>
          </div>
          <div className="text-neutral-500">
            Import it in Genshin Optimizer: Settings → Database → Import → GOOD.
            {loadedAt && <span className="ml-2 text-neutral-600">loaded {loadedAt}</span>}
          </div>
        </div>
      </section>

      {error && <p className="text-sm text-red-400">{error}</p>}

      <nav className="flex gap-1 self-start rounded border border-neutral-800 p-1">
        {viewButton("characters", "Characters", characters.length)}
        {viewButton("weapons", "Weapons", weapons.length)}
        {viewButton("artifacts", "Artifacts", data?.artifacts.length ?? 0)}
      </nav>

      {view === "characters" && (
        <section className="min-h-0 flex-1 overflow-y-auto">
          {characters.length === 0 ? (
            <p className="rounded border border-dashed border-neutral-800 p-3 text-sm text-neutral-500">
              No characters yet — while scanning, open a character's Attributes, Constellation and Talents tabs.
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-3">
              {characters.map((c) => (
                <div key={c.key} className="rounded border border-neutral-800 bg-neutral-900/60 p-3 text-sm">
                  <div className="flex items-baseline justify-between gap-2">
                    <span className="truncate font-semibold">{spaced(c.key)}</span>
                    <span className="shrink-0 text-neutral-500">C{c.constellation}</span>
                  </div>
                  <div className="mt-0.5 text-neutral-400">
                    Lv. {c.level}/{LEVEL_CAPS[c.ascension] ?? "?"}
                  </div>
                  <div className="mt-1 text-xs text-neutral-500">
                    Talents {c.talent.auto} · {c.talent.skill} · {c.talent.burst}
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
            <p className="rounded border border-dashed border-neutral-800 p-3 text-sm text-neutral-500">
              No weapons yet — while scanning, click through Bag → Weapons.
            </p>
          ) : (
            <table className="w-full border-separate border-spacing-0 text-sm">
              <thead className="sticky top-0 bg-[#0f1115]">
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
                  <tr key={i} className="border-neutral-800 odd:bg-neutral-900/40">
                    <td className={`${td} font-medium`}>{spaced(w.key)}</td>
                    <td className={`${td} tabular-nums text-neutral-300`}>
                      {w.level}/{LEVEL_CAPS[w.ascension] ?? "?"}
                    </td>
                    <td className={`${td} tabular-nums text-neutral-300`}>R{w.refinement}</td>
                    <td className={`${td} text-neutral-400`}>{w.location ? spaced(w.location) : "—"}</td>
                    <td className={`${td} text-neutral-500`}>{w.lock ? "🔒" : ""}</td>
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
              className="w-56 rounded border border-neutral-800 bg-black/40 px-2 py-1 text-xs"
            />
            <button onClick={() => setSlot(null)} className={chip(slot === null)}>
              All slots
            </button>
            {SLOTS.map((s) => (
              <button key={s} onClick={() => setSlot(slot === s ? null : s)} className={chip(slot === s)}>
                {slotLabel(s)}
              </button>
            ))}
            <span className="mx-1 h-4 w-px bg-neutral-800" />
            {[5, 4, 3].map((r) => (
              <button key={r} onClick={() => setRarity(rarity === r ? null : r)} className={chip(rarity === r)}>
                {r}★
              </button>
            ))}
            {(query || slot !== null || rarity !== null) && (
              <span className="text-xs text-neutral-500">
                {artifacts.length} of {data?.artifacts.length ?? 0}
              </span>
            )}
          </section>
          <section className="min-h-0 flex-1 overflow-y-auto">
            {artifacts.length === 0 ? (
              <p className="rounded border border-dashed border-neutral-800 p-3 text-sm text-neutral-500">
                {data?.artifacts.length ? "Nothing matches the filters." : "No artifacts yet — while scanning, click through Bag → Artifacts."}
              </p>
            ) : (
              <table className="w-full border-separate border-spacing-0 text-sm">
                <thead className="sticky top-0 bg-[#0f1115]">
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
                    <tr key={i} className="odd:bg-neutral-900/40">
                      <td className={`${td} font-medium`}>
                        <span className="mr-1.5 text-xs text-amber-300">{a.rarity}★</span>
                        {spaced(a.setKey)}
                      </td>
                      <td className={`${td} text-neutral-400`}>{slotLabel(a.slotKey)}</td>
                      <td className={`${td} text-neutral-300`}>{statLabel(a.mainStatKey)}</td>
                      <td className={`${td} tabular-nums text-neutral-300`}>+{a.level}</td>
                      <td className={`${td} text-xs text-neutral-400`}>
                        {a.substats.map((s, j) => (
                          <span key={j} className={s.unactivated ? "text-neutral-600" : undefined}>
                            {j > 0 && " · "}
                            {SHORT_STAT[s.key] ?? statLabel(s.key)} {formatValue(s.key, s.value)}
                          </span>
                        ))}
                      </td>
                      <td className={`${td} text-neutral-400`}>{a.location ? spaced(a.location) : "—"}</td>
                      <td className={`${td} text-neutral-500`}>{a.lock ? "🔒" : ""}</td>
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
