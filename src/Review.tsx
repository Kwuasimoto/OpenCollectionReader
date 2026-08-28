import { useEffect, useMemo, useState } from "react";
import {
  type Label,
  type SampleDraft,
  type SampleSummary,
  type Vocab,
  reviewVocab,
  sampleDraft,
  sampleLabelSave,
  samplesList,
} from "./lib/commands";
import type { Artifact } from "./lib/events";
import { spaced, statLabel } from "./lib/labels";

type SubRow = { key: string; value: string; unactivated: boolean };

type Form = {
  name: string;
  setKey: string;
  slotKey: string;
  level: string;
  rarity: string;
  mainStatKey: string;
  mainValue: string;
  location: string;
  lock: boolean;
  subs: SubRow[];
};

const SUBSTAT_KEYS = ["hp", "hp_", "atk", "atk_", "def", "def_", "eleMas", "enerRech_", "critRate_", "critDMG_"];
const EMPTY_SUB: SubRow = { key: "", value: "", unactivated: false };

function emptyForm(): Form {
  return {
    name: "",
    setKey: "",
    slotKey: "",
    level: "0",
    rarity: "5",
    mainStatKey: "",
    mainValue: "",
    location: "",
    lock: false,
    subs: [EMPTY_SUB, EMPTY_SUB, EMPTY_SUB, EMPTY_SUB],
  };
}

function formFromArtifact(name: string, mainValue: string, a: Artifact): Form {
  const subs = a.substats.map((s) => ({ key: s.key, value: String(s.value), unactivated: s.unactivated ?? false }));
  while (subs.length < 4) subs.push(EMPTY_SUB);
  return {
    name,
    setKey: a.setKey,
    slotKey: a.slotKey,
    level: String(a.level),
    rarity: String(a.rarity),
    mainStatKey: a.mainStatKey,
    mainValue,
    location: a.location,
    lock: a.lock,
    subs,
  };
}

/** Best effort from a draft the parser refused: raw text where it exists. */
function formFromText(draft: SampleDraft): Form {
  const f = emptyForm();
  f.name = draft.text.name;
  f.mainValue = draft.text.mainValue;
  const level = draft.text.level.replace(/[^0-9]/g, "");
  if (level) f.level = level;
  return f;
}

function formToLabel(id: string, f: Form): Label {
  return {
    id,
    name: f.name.trim(),
    mainValue: f.mainValue.trim(),
    negative: false,
    artifact: {
      setKey: f.setKey,
      slotKey: f.slotKey,
      level: Number(f.level),
      rarity: Number(f.rarity),
      mainStatKey: f.mainStatKey,
      location: f.location,
      lock: f.lock,
      substats: f.subs
        .filter((s) => s.key && s.value.trim() !== "")
        .map((s) => ({ key: s.key, value: Number(s.value), unactivated: s.unactivated || undefined })),
    },
  };
}

function validate(f: Form): string | null {
  if (!f.setKey) return "set is required";
  if (!f.slotKey) return "slot is required";
  if (!f.mainStatKey) return "main stat is required";
  const level = Number(f.level);
  if (!Number.isInteger(level) || level < 0 || level > 20) return "level must be 0–20";
  for (const s of f.subs) {
    if (s.key && Number.isNaN(Number(s.value))) return `substat ${statLabel(s.key)} needs a number`;
  }
  return null;
}

const field = "rounded border border-neutral-700 bg-black/40 px-2 py-1 text-sm";
const button = "rounded border border-neutral-700 px-3 py-1 text-sm hover:bg-neutral-800 disabled:opacity-40";

export function Review() {
  const [vocab, setVocab] = useState<Vocab | null>(null);
  const [list, setList] = useState<SampleSummary[]>([]);
  const [index, setIndex] = useState(0);
  const [draft, setDraft] = useState<SampleDraft | null>(null);
  const [form, setForm] = useState<Form>(emptyForm());
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const current = list[index];
  const labeledCount = list.filter((s) => s.labeled).length;

  useEffect(() => {
    void reviewVocab().then((r) => (r.success ? setVocab(r.data) : setError(r.error)));
    void samplesList().then((r) => {
      if (!r.success) return setError(r.error);
      setList(r.data);
      const firstUnlabeled = r.data.findIndex((s) => !s.labeled);
      setIndex(firstUnlabeled >= 0 ? firstUnlabeled : 0);
    });
  }, []);

  useEffect(() => {
    if (!current) return;
    let cancelled = false;
    setBusy(true);
    setDraft(null);
    void sampleDraft(current.id).then((r) => {
      if (cancelled) return;
      setBusy(false);
      if (!r.success) return setError(r.error);
      setError(null);
      setDraft(r.data);
      const d = r.data;
      if (d.label?.artifact) setForm(formFromArtifact(d.label.name, d.label.mainValue, d.label.artifact));
      else if (d.artifact) setForm(formFromArtifact(d.text.name, d.text.mainValue, d.artifact));
      else setForm(formFromText(d));
    });
    return () => {
      cancelled = true;
    };
  }, [current?.id]);

  const mainStatOptions = useMemo(() => {
    if (!vocab) return [];
    const out: { key: string; label: string }[] = [];
    for (const [display, key] of vocab.stats) {
      if (key === "hp" || key === "atk" || key === "def") {
        out.push({ key, label: display }, { key: `${key}_`, label: `${display}%` });
      } else {
        out.push({ key, label: display });
      }
    }
    return out;
  }, [vocab]);

  const markLabeled = (id: string, negative: boolean) =>
    setList((l) => l.map((s) => (s.id === id ? { ...s, labeled: true, negative } : s)));

  const goto = (i: number) => setIndex(Math.max(0, Math.min(list.length - 1, i)));

  const save = async (negative: boolean) => {
    if (!current) return;
    const label: Label = negative
      ? { id: current.id, name: "", mainValue: "", negative: true, artifact: null }
      : formToLabel(current.id, form);
    if (!negative) {
      const problem = validate(form);
      if (problem) return setError(problem);
    }
    setBusy(true);
    const r = await sampleLabelSave(label);
    setBusy(false);
    if (!r.success) return setError(r.error);
    setError(null);
    markLabeled(current.id, negative);
    const next = list.findIndex((s, i) => i > index && !s.labeled);
    goto(next >= 0 ? next : index + 1);
  };

  const setSub = (i: number, patch: Partial<SubRow>) =>
    setForm((f) => ({ ...f, subs: f.subs.map((s, j) => (j === i ? { ...s, ...patch } : s)) }));

  if (list.length === 0) {
    return (
      <div className="rounded border border-dashed border-neutral-800 p-4 text-sm text-neutral-500">
        No recorded panels yet. On the Scan tab, tick "Record panels for training", press Start and click through your
        artifacts.
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <div className="flex items-center gap-3 text-sm">
        <button onClick={() => goto(index - 1)} disabled={index === 0 || busy} className={button}>
          ◀ Prev
        </button>
        <span>
          {index + 1} / {list.length}
          <span className="ml-2 text-neutral-500">({labeledCount} labeled)</span>
        </span>
        <button onClick={() => goto(index + 1)} disabled={index >= list.length - 1 || busy} className={button}>
          Next ▶
        </button>
        <span className="ml-auto text-xs text-neutral-500">
          {current?.labeled ? (current.negative ? "labeled: not an artifact" : "labeled") : "unlabeled"}
        </span>
      </div>

      <div className="flex min-h-0 flex-1 gap-4">
        <div className="flex min-h-0 w-[300px] shrink-0 items-start justify-center rounded border border-neutral-800 bg-black/40 p-2">
          {draft ? (
            <img src={draft.image} alt={draft.id} className="max-h-full w-auto object-contain" />
          ) : (
            <span className="p-4 text-neutral-500">{busy ? "Reading with the model…" : ""}</span>
          )}
        </div>

        <div className="flex min-w-0 flex-1 flex-col gap-2 overflow-auto pr-1">
          {draft?.error && (
            <div className="rounded border border-amber-900 bg-amber-950/30 px-2 py-1 text-xs text-amber-300">
              Model draft could not be parsed: {draft.error}
            </div>
          )}
          {error && <div className="text-xs text-red-400">{error}</div>}

          <label className="text-xs text-neutral-400">
            Name
            <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} className={`${field} mt-1 w-full`} />
          </label>

          <div className="grid grid-cols-2 gap-2">
            <label className="text-xs text-neutral-400">
              Set
              <select value={form.setKey} onChange={(e) => setForm({ ...form, setKey: e.target.value })} className={`${field} mt-1 w-full`}>
                <option value="">—</option>
                {vocab?.sets.map((k) => (
                  <option key={k} value={k}>
                    {spaced(k)}
                  </option>
                ))}
              </select>
            </label>
            <label className="text-xs text-neutral-400">
              Slot
              <select value={form.slotKey} onChange={(e) => setForm({ ...form, slotKey: e.target.value })} className={`${field} mt-1 w-full`}>
                <option value="">—</option>
                {vocab?.slots.map(([display, key]) => (
                  <option key={key} value={key}>
                    {display}
                  </option>
                ))}
              </select>
            </label>
            <label className="text-xs text-neutral-400">
              Main stat
              <select value={form.mainStatKey} onChange={(e) => setForm({ ...form, mainStatKey: e.target.value })} className={`${field} mt-1 w-full`}>
                <option value="">—</option>
                {mainStatOptions.map((o) => (
                  <option key={o.key} value={o.key}>
                    {o.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="text-xs text-neutral-400">
              Main value (as shown)
              <input value={form.mainValue} onChange={(e) => setForm({ ...form, mainValue: e.target.value })} className={`${field} mt-1 w-full font-mono`} />
            </label>
            <label className="text-xs text-neutral-400">
              Level
              <input type="number" min={0} max={20} value={form.level} onChange={(e) => setForm({ ...form, level: e.target.value })} className={`${field} mt-1 w-full`} />
            </label>
            <label className="text-xs text-neutral-400">
              Rarity
              <select value={form.rarity} onChange={(e) => setForm({ ...form, rarity: e.target.value })} className={`${field} mt-1 w-full`}>
                {[5, 4, 3, 2, 1].map((r) => (
                  <option key={r} value={r}>
                    {"★".repeat(r)}
                  </option>
                ))}
              </select>
            </label>
            <label className="text-xs text-neutral-400">
              Equipped on
              <select value={form.location} onChange={(e) => setForm({ ...form, location: e.target.value })} className={`${field} mt-1 w-full`}>
                <option value="">— (unequipped)</option>
                <option value="Traveler">Traveler</option>
                {vocab?.characters.map((k) => (
                  <option key={k} value={k}>
                    {spaced(k)}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex items-end gap-2 pb-1 text-sm text-neutral-300">
              <input type="checkbox" checked={form.lock} onChange={(e) => setForm({ ...form, lock: e.target.checked })} />
              Locked
            </label>
          </div>

          <div className="text-xs text-neutral-400">Substats</div>
          {form.subs.map((s, i) => (
            <div key={i} className="flex items-center gap-2">
              <select value={s.key} onChange={(e) => setSub(i, { key: e.target.value })} className={`${field} w-44`}>
                <option value="">—</option>
                {SUBSTAT_KEYS.map((k) => (
                  <option key={k} value={k}>
                    {statLabel(k)}
                    {k.endsWith("_") && (k.startsWith("hp") || k.startsWith("atk") || k.startsWith("def")) ? "%" : ""}
                  </option>
                ))}
              </select>
              <input value={s.value} onChange={(e) => setSub(i, { value: e.target.value })} className={`${field} w-24 font-mono`} placeholder="value" />
              <label className="flex items-center gap-1 text-xs text-neutral-400">
                <input type="checkbox" checked={s.unactivated} onChange={(e) => setSub(i, { unactivated: e.target.checked })} />
                unactivated
              </label>
            </div>
          ))}

          {draft && (
            <details className="text-xs text-neutral-500">
              <summary className="cursor-pointer">What the model read</summary>
              <pre className="mt-1 whitespace-pre-wrap font-mono">
                {[draft.text.name, draft.text.slot, `${draft.text.mainLabel} ${draft.text.mainValue}`, draft.text.level, ...draft.text.rows, draft.text.equipped]
                  .filter((l) => l)
                  .join("\n")}
              </pre>
            </details>
          )}

        </div>
      </div>

      <div className="flex gap-2">
        <button onClick={() => void save(false)} disabled={busy || !draft} className={`${button} border-emerald-900 text-emerald-300`}>
          Save & next
        </button>
        <button onClick={() => void save(true)} disabled={busy || !draft} className={`${button} border-amber-900 text-amber-300`}>
          Not an artifact
        </button>
      </div>
    </div>
  );
}
