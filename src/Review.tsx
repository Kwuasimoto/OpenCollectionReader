import { useEffect, useMemo, useState } from "react";
import {
  type Kind,
  type Label,
  type Tab,
  type SampleDraft,
  type SampleSummary,
  type Vocab,
  type Weapon,
  reviewVocab,
  sampleDelete,
  sampleDraft,
  sampleLabelSave,
  samplesList,
} from "./lib/commands";
import type { Artifact } from "./lib/events";
import { spaced, statLabel } from "./lib/labels";

type SubRow = { key: string; value: string; unactivated: boolean };

type ArtifactForm = {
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

type CharacterForm = {
  /** Column name as shown on the Attributes tab; empty on the other tabs. */
  name: string;
  element: string;
  tab: Tab;
  key: string;
  levelShown: string;
  constellation: string;
  talentsShown: [string, string, string];
  boosted: [boolean, boolean, boolean];
};

type WeaponForm = {
  name: string;
  key: string;
  /** As the badge shows it: `60/60`. Level and ascension derive from it. */
  levelShown: string;
  refinement: string;
  location: string;
  lock: boolean;
  rarity: string;
  baseAtk: string;
  secondaryLabel: string;
  secondaryValue: string;
};

const SUBSTAT_KEYS = ["hp", "hp_", "atk", "atk_", "def", "def_", "eleMas", "enerRech_", "critRate_", "critDMG_"];
const EMPTY_SUB: SubRow = { key: "", value: "", unactivated: false };
/** Level cap per ascension phase, as the badge shows `Lv. level/cap`. */
const LEVEL_CAPS = [20, 40, 50, 60, 70, 80, 90];

function emptyArtifactForm(): ArtifactForm {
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

function emptyCharacterForm(): CharacterForm {
  return { name: "", element: "", tab: "attributes", key: "", levelShown: "", constellation: "0", talentsShown: ["", "", ""], boosted: [false, false, false] };
}

function characterFormFrom(draft: SampleDraft, label: Label | null): CharacterForm {
  const f = emptyCharacterForm();
  const t = draft.characterText;
  const r = draft.reading;
  f.tab = label?.tab ?? draft.tab ?? "attributes";
  f.name = label?.name ?? (f.tab === "attributes" ? (t?.name ?? "") : "");
  f.element = label?.element ?? draft.element ?? "";
  f.key = label?.characterKey ?? r?.who?.key ?? draft.identity?.key ?? "";
  if (label) {
    f.levelShown = label.levelShown ?? "";
    f.constellation = String(label.constellation ?? 0);
    f.talentsShown = label.talentsShown ?? ["", "", ""];
    f.boosted = label.boosted ?? [false, false, false];
    return f;
  }
  // Every tab's fields are pre-filled from the model, so the reviewer can
  // correct a misjudged tab and still start from a draft.
  if (r?.data.tab === "attributes") f.levelShown = `${r.data.level} / ${LEVEL_CAPS[r.data.ascension]}`;
  else if (t) {
    // The dim "/" is the one thing the model drops; two numbers are enough.
    const m = t.level.match(/(\d+)\D+(\d+)/);
    f.levelShown = m ? `${m[1]} / ${m[2]}` : "";
  }
  if (r?.data.tab === "constellation") f.constellation = String(r.data.count);
  else if (draft.constellation !== null) f.constellation = String(draft.constellation);
  if (r?.data.tab === "talents") {
    const d = r.data;
    f.boosted = d.boosted;
    f.talentsShown = [d.auto + (d.boosted[0] ? 3 : 0), d.skill + (d.boosted[1] ? 3 : 0), d.burst + (d.boosted[2] ? 3 : 0)].map(String) as [string, string, string];
  } else if (t) {
    f.talentsShown = t.talents.map((s) => s.match(/(\d+)\s*$/)?.[1] ?? "") as [string, string, string];
  }
  return f;
}

function characterLabel(id: string, f: CharacterForm, draft: SampleDraft | null): Label {
  const boxes = draft?.characterText?.talentBoxes.map((r) => [r.x, r.y, r.w, r.h]) ?? [];
  return {
    id,
    kind: "character",
    tab: f.tab,
    name: f.tab === "attributes" ? f.name.trim() : "",
    characterKey: f.tab === "attributes" ? f.key : "",
    element: f.element,
    negative: false,
    artifact: null,
    levelShown: f.tab === "attributes" ? f.levelShown.trim() : "",
    constellation: f.tab === "constellation" ? Number(f.constellation) : null,
    talentsShown: f.tab === "talents" ? (f.talentsShown.map((s) => s.trim()) as [string, string, string]) : ["", "", ""],
    boosted: f.tab === "talents" ? f.boosted : [false, false, false],
    talentBoxes: f.tab === "talents" ? boxes : [],
  };
}

function validateCharacter(f: CharacterForm): string | null {
  if (!f.element) return "element is required";
  if (f.tab === "attributes" && !f.name.trim()) return "name (as shown in the column) is required";
  if (f.tab === "attributes" && !f.key) return "character is required";
  if (f.tab === "attributes" && !parseLevelShown(f.levelShown)) return "level must look like 70 / 70 with a cap of 20, 40, 50, 60, 70, 80 or 90";
  if (f.tab === "constellation" && !(Number(f.constellation) >= 0 && Number(f.constellation) <= 6)) return "constellation must be 0–6";
  if (f.tab === "talents") {
    for (let i = 0; i < 3; i++) {
      const shown = Number(f.talentsShown[i]);
      if (!Number.isInteger(shown) || shown < 1 || shown > 13) return "talent levels must be 1–13 as shown";
      const base = shown - (f.boosted[i] ? 3 : 0);
      if (base < 1 || base > 10) return `talent ${i + 1}: ${shown}${f.boosted[i] ? " boosted" : ""} gives a base level outside 1–10`;
    }
  }
  return null;
}

function emptyWeaponForm(): WeaponForm {
  return {
    name: "",
    key: "",
    levelShown: "",
    refinement: "1",
    location: "",
    lock: false,
    rarity: "4",
    baseAtk: "",
    secondaryLabel: "",
    secondaryValue: "",
  };
}

function artifactFormFrom(name: string, mainValue: string, a: Artifact): ArtifactForm {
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

function weaponFormFrom(draft: SampleDraft, label: Label | null): WeaponForm {
  const f = emptyWeaponForm();
  const t = draft.weaponText;
  const w: Weapon | null = label?.weapon ?? draft.weapon ?? draft.weaponGuess;
  f.name = label?.name ?? t?.name ?? "";
  f.rarity = String(label?.rarity || draft.rarity || 4);
  f.baseAtk = label?.baseAtk ?? t?.baseAtk ?? "";
  f.secondaryLabel = label?.secondaryLabel ?? t?.secondaryLabel ?? "";
  f.secondaryValue = label?.secondaryValue ?? t?.secondaryValue ?? "";
  if (w) {
    f.key = w.key;
    f.refinement = String(w.refinement);
    f.location = w.location;
    f.lock = w.lock;
  }
  // The badge is the one line the model may still garble; show what it
  // read only when it looks like `level/cap`, else leave it for the reviewer.
  const shown = (label?.weapon ?? draft.weapon) ? `${w!.level}/${LEVEL_CAPS[w!.ascension]}` : (t?.level.match(/(\d+)\s*\/\s*(\d+)/)?.slice(1, 3).join("/") ?? "");
  f.levelShown = shown;
  return f;
}

/** The column name → GOOD key: exact or fuzzy match on the vocabulary, else the elemental Traveler. */
function snapCharacter(name: string, element: string, characters: string[]): string {
  const norm = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, "");
  const n = norm(name);
  if (!n) return "";
  const exact = characters.find((k) => norm(k) === n);
  if (exact) return exact;
  const close = characters.find((k) => norm(k).startsWith(n) || n.startsWith(norm(k)) || (n.length >= 4 && norm(k).includes(n)));
  if (close) return close;
  return element ? `Traveler${element}` : "";
}

/** `60/60` → { level, ascension } or null when it is not a valid badge. */
function parseLevelShown(s: string): { level: number; ascension: number } | null {
  const m = s.match(/^\s*(\d+)\s*\/\s*(\d+)\s*$/);
  if (!m) return null;
  const level = Number(m[1]);
  const ascension = LEVEL_CAPS.indexOf(Number(m[2]));
  if (ascension < 0 || level < 1 || level > Number(m[2])) return null;
  return { level, ascension };
}

/** Best effort from a draft the artifact parser refused: raw text where it exists. */
function artifactFormFromText(draft: SampleDraft): ArtifactForm {
  const f = emptyArtifactForm();
  f.name = draft.text.name;
  f.mainValue = draft.text.mainValue;
  const level = draft.text.level.replace(/[^0-9]/g, "");
  if (level) f.level = level;
  return f;
}

function artifactLabel(id: string, f: ArtifactForm): Label {
  return {
    id,
    kind: "artifact",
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

function weaponLabel(id: string, f: WeaponForm): Label {
  return {
    id,
    kind: "weapon",
    name: f.name.trim(),
    negative: false,
    artifact: null,
    weapon: {
      key: f.key,
      level: parseLevelShown(f.levelShown)?.level ?? 0,
      ascension: parseLevelShown(f.levelShown)?.ascension ?? 0,
      refinement: Number(f.refinement),
      location: f.location,
      lock: f.lock,
    },
    rarity: Number(f.rarity),
    baseAtk: f.baseAtk.trim(),
    secondaryLabel: f.secondaryLabel.trim(),
    secondaryValue: f.secondaryValue.trim(),
  };
}

function validateArtifact(f: ArtifactForm): string | null {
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

function validateWeapon(f: WeaponForm): string | null {
  if (!f.key) return "weapon is required";
  if (!parseLevelShown(f.levelShown)) return "level must look like 60/60 with a cap of 20, 40, 50, 60, 70, 80 or 90";
  if (!f.baseAtk.trim() || Number.isNaN(Number(f.baseAtk.replace(/,/g, "")))) return "base ATK (as shown) needs a number";
  if (Number(f.rarity) >= 3 && !(Number(f.refinement) >= 1 && Number(f.refinement) <= 5)) return "refinement must be 1–5";
  return null;
}

const field = "rounded border border-neutral-700 bg-black/40 px-2 py-1 text-sm";
const button = "rounded border border-neutral-700 px-3 py-1 text-sm hover:bg-neutral-800 disabled:opacity-40";
const labelCls = "text-xs text-neutral-400";

export function Review() {
  const [vocab, setVocab] = useState<Vocab | null>(null);
  const [list, setList] = useState<SampleSummary[]>([]);
  const [index, setIndex] = useState(0);
  const [draft, setDraft] = useState<SampleDraft | null>(null);
  const [kind, setKind] = useState<Kind>("artifact");
  const [artifactForm, setArtifactForm] = useState<ArtifactForm>(emptyArtifactForm());
  const [weaponForm, setWeaponForm] = useState<WeaponForm>(emptyWeaponForm());
  const [characterForm, setCharacterForm] = useState<CharacterForm>(emptyCharacterForm());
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
      const d = r.data;
      setDraft(d);
      const label = d.label && !d.label.negative ? d.label : null;
      const k: Kind = label?.kind ?? d.kind ?? "artifact";
      setKind(k);
      if (label?.artifact) setArtifactForm(artifactFormFrom(label.name, label.mainValue ?? "", label.artifact));
      else if (d.artifact) setArtifactForm(artifactFormFrom(d.text.name, d.text.mainValue, d.artifact));
      else setArtifactForm(artifactFormFromText(d));
      setWeaponForm(weaponFormFrom(d, label));
      setCharacterForm(characterFormFrom(d, label));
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

  const weaponsByType = useMemo(() => {
    const groups = new Map<string, string[]>();
    for (const [type, key] of vocab?.weapons ?? []) {
      groups.set(type, [...(groups.get(type) ?? []), key]);
    }
    return [...groups.entries()];
  }, [vocab]);

  const markLabeled = (id: string, negative: boolean) =>
    setList((l) => l.map((s) => (s.id === id ? { ...s, labeled: true, negative } : s)));

  const goto = (i: number) => setIndex(Math.max(0, Math.min(list.length - 1, i)));

  const save = async (negative: boolean) => {
    if (!current) return;
    let label: Label;
    if (negative) {
      label = { id: current.id, kind: "artifact", name: "", negative: true, artifact: null };
    } else if (kind === "weapon") {
      const problem = validateWeapon(weaponForm);
      if (problem) return setError(problem);
      label = weaponLabel(current.id, weaponForm);
    } else if (kind === "character") {
      const problem = validateCharacter(characterForm);
      if (problem) return setError(problem);
      label = characterLabel(current.id, characterForm, draft);
    } else {
      const problem = validateArtifact(artifactForm);
      if (problem) return setError(problem);
      label = artifactLabel(current.id, artifactForm);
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

  const remove = async () => {
    if (!current) return;
    setBusy(true);
    const r = await sampleDelete(current.id);
    setBusy(false);
    if (!r.success) return setError(r.error);
    setError(null);
    // Dropping the entry keeps the index on what was the next sample.
    setList((l) => l.filter((s) => s.id !== current.id));
    setIndex((i) => Math.min(i, list.length - 2));
  };

  const setSub = (i: number, patch: Partial<SubRow>) =>
    setArtifactForm((f) => ({ ...f, subs: f.subs.map((s, j) => (j === i ? { ...s, ...patch } : s)) }));

  if (list.length === 0) {
    return (
      <div className="rounded border border-dashed border-neutral-800 p-4 text-sm text-neutral-500">
        No recorded panels yet. On the Scan tab, tick "Record panels for training", press Start and click through your
        artifacts, weapons or character tabs.
      </div>
    );
  }

  const modelRead = draft
    ? kind === "character" && draft.characterText
      ? [draft.characterText.name, draft.characterText.level, ...draft.characterText.talents]
      : kind === "weapon" && draft.weaponText
      ? [
          draft.weaponText.name,
          draft.weaponText.kind,
          `${draft.weaponText.secondaryLabel} ${draft.weaponText.secondaryValue}`,
          `Base ATK ${draft.weaponText.baseAtk}`,
          draft.weaponText.level,
          draft.weaponText.refinement,
          draft.weaponText.equipped,
        ]
      : [draft.text.name, draft.text.slot, `${draft.text.mainLabel} ${draft.text.mainValue}`, draft.text.level, ...draft.text.rows, draft.text.equipped]
    : [];

  const characterOptions = (
    <>
      <option value="">— (unequipped)</option>
      <option value="Traveler">Traveler</option>
      {vocab?.characters.map((k) => (
        <option key={k} value={k}>
          {spaced(k)}
        </option>
      ))}
    </>
  );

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
        <label className="ml-auto flex items-center gap-1 text-xs text-neutral-500">
          go to #
          <input
            className={`${field} w-16 font-mono`}
            placeholder={current?.id ?? ""}
            onKeyDown={(e) => {
              if (e.key !== "Enter") return;
              const i = list.findIndex((s) => s.id === (e.target as HTMLInputElement).value.trim().padStart(3, "0"));
              if (i >= 0) goto(i);
            }}
          />
        </label>
        <span className="text-xs text-neutral-500">
          {current?.labeled ? (current.negative ? "labeled: not an item" : "labeled") : "unlabeled"}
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
          <div className="flex items-center gap-3">
            <span className={labelCls}>Kind</span>
            {(["artifact", "weapon", "character"] as Kind[]).map((k) => (
              <label key={k} className="flex items-center gap-1 text-sm text-neutral-300">
                <input type="radio" name="kind" checked={kind === k} onChange={() => setKind(k)} />
                {k}
              </label>
            ))}
            <span className="text-xs text-neutral-500">
              {draft ? (draft.kind ? `detected: ${draft.kind}${draft.tab ? ` · ${draft.tab}` : draft.kind === "character" ? " · no tab glow" : ""}` : "detected: unknown") : ""}
            </span>
          </div>

          {draft?.error && (
            <div className="rounded border border-amber-900 bg-amber-950/30 px-2 py-1 text-xs text-amber-300">
              Model draft could not be parsed: {draft.error}
            </div>
          )}
          {error && <div className="text-xs text-red-400">{error}</div>}

          {kind === "character" ? (
            <>
              <div className="grid grid-cols-2 gap-2">
                <label className={labelCls}>
                  Element (from the badge)
                  <select value={characterForm.element} onChange={(e) => setCharacterForm({ ...characterForm, element: e.target.value })} className={`${field} mt-1 w-full`}>
                    <option value="">—</option>
                    {vocab?.elements.map((el) => (
                      <option key={el} value={el}>
                        {el}
                      </option>
                    ))}
                  </select>
                </label>
                {characterForm.tab === "attributes" ? (
                  <label className={labelCls}>
                    Name (as shown in the column)
                    <input
                      value={characterForm.name}
                      onChange={(e) =>
                        setCharacterForm({ ...characterForm, name: e.target.value, key: snapCharacter(e.target.value, characterForm.element, vocab?.characters ?? []) })
                      }
                      className={`${field} mt-1 w-full`}
                    />
                  </label>
                ) : (
                  <div className={`${labelCls} self-end pb-2`}>name only on Attributes</div>
                )}
                <label className={labelCls}>
                  Tab
                  <select value={characterForm.tab} onChange={(e) => setCharacterForm({ ...characterForm, tab: e.target.value as Tab })} className={`${field} mt-1 w-full`}>
                    <option value="attributes">Attributes</option>
                    <option value="constellation">Constellation</option>
                    <option value="talents">Talents</option>
                  </select>
                </label>
                {characterForm.tab === "attributes" && (
                  <label className={labelCls}>
                    Character
                    <select value={characterForm.key} onChange={(e) => setCharacterForm({ ...characterForm, key: e.target.value })} className={`${field} mt-1 w-full`}>
                      <option value="">—</option>
                      {vocab?.elements.map((el) => (
                        <option key={el} value={`Traveler${el}`}>
                          Traveler ({el})
                        </option>
                      ))}
                      {vocab?.characters.map((k) => (
                        <option key={k} value={k}>
                          {spaced(k)}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                {characterForm.tab === "attributes" && (
                  <>
                    <label className={labelCls}>
                      Level (as shown, e.g. 70 / 70)
                      <input value={characterForm.levelShown} onChange={(e) => setCharacterForm({ ...characterForm, levelShown: e.target.value })} className={`${field} mt-1 w-full font-mono`} placeholder="level / cap" />
                    </label>
                    <div className={`${labelCls} self-end pb-2`}>
                      {parseLevelShown(characterForm.levelShown) ? `ascension ${parseLevelShown(characterForm.levelShown)!.ascension}` : "ascension —"}
                    </div>
                  </>
                )}
                {characterForm.tab === "constellation" && (
                  <label className={labelCls}>
                    Constellations unlocked
                    <select value={characterForm.constellation} onChange={(e) => setCharacterForm({ ...characterForm, constellation: e.target.value })} className={`${field} mt-1 w-full`}>
                      {[0, 1, 2, 3, 4, 5, 6].map((c) => (
                        <option key={c} value={c}>
                          C{c}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
              </div>
              {characterForm.tab === "talents" &&
                (["Normal Attack", "Elemental Skill", "Elemental Burst"] as const).map((name, i) => (
                  <div key={name} className="flex items-center gap-2">
                    <span className="w-36 text-xs text-neutral-400">{name}</span>
                    <input
                      value={characterForm.talentsShown[i]}
                      onChange={(e) => {
                        const talentsShown = [...characterForm.talentsShown] as [string, string, string];
                        talentsShown[i] = e.target.value;
                        setCharacterForm({ ...characterForm, talentsShown });
                      }}
                      className={`${field} w-20 font-mono`}
                      placeholder="Lv."
                    />
                    <label className="flex items-center gap-1 text-xs text-neutral-400">
                      <input
                        type="checkbox"
                        checked={characterForm.boosted[i]}
                        onChange={(e) => {
                          const boosted = [...characterForm.boosted] as [boolean, boolean, boolean];
                          boosted[i] = e.target.checked;
                          setCharacterForm({ ...characterForm, boosted });
                        }}
                      />
                      cyan (boosted +3)
                    </label>
                  </div>
                ))}
            </>
          ) : kind === "artifact" ? (
            <>
              <label className={labelCls}>
                Name
                <input value={artifactForm.name} onChange={(e) => setArtifactForm({ ...artifactForm, name: e.target.value })} className={`${field} mt-1 w-full`} />
              </label>
              <div className="grid grid-cols-2 gap-2">
                <label className={labelCls}>
                  Set
                  <select value={artifactForm.setKey} onChange={(e) => setArtifactForm({ ...artifactForm, setKey: e.target.value })} className={`${field} mt-1 w-full`}>
                    <option value="">—</option>
                    {vocab?.sets.map((k) => (
                      <option key={k} value={k}>
                        {spaced(k)}
                      </option>
                    ))}
                  </select>
                </label>
                <label className={labelCls}>
                  Slot
                  <select value={artifactForm.slotKey} onChange={(e) => setArtifactForm({ ...artifactForm, slotKey: e.target.value })} className={`${field} mt-1 w-full`}>
                    <option value="">—</option>
                    {vocab?.slots.map(([display, key]) => (
                      <option key={key} value={key}>
                        {display}
                      </option>
                    ))}
                  </select>
                </label>
                <label className={labelCls}>
                  Main stat
                  <select value={artifactForm.mainStatKey} onChange={(e) => setArtifactForm({ ...artifactForm, mainStatKey: e.target.value })} className={`${field} mt-1 w-full`}>
                    <option value="">—</option>
                    {mainStatOptions.map((o) => (
                      <option key={o.key} value={o.key}>
                        {o.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label className={labelCls}>
                  Main value (as shown)
                  <input value={artifactForm.mainValue} onChange={(e) => setArtifactForm({ ...artifactForm, mainValue: e.target.value })} className={`${field} mt-1 w-full font-mono`} />
                </label>
                <label className={labelCls}>
                  Level
                  <input type="number" min={0} max={20} value={artifactForm.level} onChange={(e) => setArtifactForm({ ...artifactForm, level: e.target.value })} className={`${field} mt-1 w-full`} />
                </label>
                <label className={labelCls}>
                  Rarity
                  <select value={artifactForm.rarity} onChange={(e) => setArtifactForm({ ...artifactForm, rarity: e.target.value })} className={`${field} mt-1 w-full`}>
                    {[5, 4, 3, 2, 1].map((r) => (
                      <option key={r} value={r}>
                        {"★".repeat(r)}
                      </option>
                    ))}
                  </select>
                </label>
                <label className={labelCls}>
                  Equipped on
                  <select value={artifactForm.location} onChange={(e) => setArtifactForm({ ...artifactForm, location: e.target.value })} className={`${field} mt-1 w-full`}>
                    {characterOptions}
                  </select>
                </label>
                <label className="flex items-end gap-2 pb-1 text-sm text-neutral-300">
                  <input type="checkbox" checked={artifactForm.lock} onChange={(e) => setArtifactForm({ ...artifactForm, lock: e.target.checked })} />
                  Locked
                </label>
              </div>

              <div className={labelCls}>Substats</div>
              {artifactForm.subs.map((s, i) => (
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
            </>
          ) : (
            <>
              <label className={labelCls}>
                Name (as shown)
                <input value={weaponForm.name} onChange={(e) => setWeaponForm({ ...weaponForm, name: e.target.value })} className={`${field} mt-1 w-full`} />
              </label>
              <div className="grid grid-cols-2 gap-2">
                <label className={`${labelCls} col-span-2`}>
                  Weapon
                  <select value={weaponForm.key} onChange={(e) => setWeaponForm({ ...weaponForm, key: e.target.value })} className={`${field} mt-1 w-full`}>
                    <option value="">—</option>
                    {weaponsByType.map(([type, keys]) => (
                      <optgroup key={type} label={type}>
                        {keys.map((k) => (
                          <option key={k} value={k}>
                            {spaced(k)}
                          </option>
                        ))}
                      </optgroup>
                    ))}
                  </select>
                </label>
                <label className={labelCls}>
                  Level (as shown, e.g. 60/60)
                  <input value={weaponForm.levelShown} onChange={(e) => setWeaponForm({ ...weaponForm, levelShown: e.target.value })} className={`${field} mt-1 w-full font-mono`} placeholder="level/cap" />
                </label>
                <div className={`${labelCls} self-end pb-2`}>
                  {parseLevelShown(weaponForm.levelShown) ? `ascension ${parseLevelShown(weaponForm.levelShown)!.ascension}` : "ascension —"}
                </div>
                <label className={labelCls}>
                  Refinement
                  <select value={weaponForm.refinement} onChange={(e) => setWeaponForm({ ...weaponForm, refinement: e.target.value })} className={`${field} mt-1 w-full`}>
                    {[1, 2, 3, 4, 5].map((r) => (
                      <option key={r} value={r}>
                        R{r}
                      </option>
                    ))}
                  </select>
                </label>
                <label className={labelCls}>
                  Rarity
                  <select value={weaponForm.rarity} onChange={(e) => setWeaponForm({ ...weaponForm, rarity: e.target.value })} className={`${field} mt-1 w-full`}>
                    {[5, 4, 3, 2, 1].map((r) => (
                      <option key={r} value={r}>
                        {"★".repeat(r)}
                      </option>
                    ))}
                  </select>
                </label>
                <label className={labelCls}>
                  Base ATK (as shown)
                  <input value={weaponForm.baseAtk} onChange={(e) => setWeaponForm({ ...weaponForm, baseAtk: e.target.value })} className={`${field} mt-1 w-full font-mono`} />
                </label>
                <label className={labelCls}>
                  Equipped on
                  <select value={weaponForm.location} onChange={(e) => setWeaponForm({ ...weaponForm, location: e.target.value })} className={`${field} mt-1 w-full`}>
                    {characterOptions}
                  </select>
                </label>
                <label className={labelCls}>
                  Secondary stat label (as shown)
                  <input value={weaponForm.secondaryLabel} onChange={(e) => setWeaponForm({ ...weaponForm, secondaryLabel: e.target.value })} className={`${field} mt-1 w-full`} placeholder="empty on 1★/2★" />
                </label>
                <label className={labelCls}>
                  Secondary stat value (as shown)
                  <input value={weaponForm.secondaryValue} onChange={(e) => setWeaponForm({ ...weaponForm, secondaryValue: e.target.value })} className={`${field} mt-1 w-full font-mono`} />
                </label>
                <label className="flex items-end gap-2 pb-1 text-sm text-neutral-300">
                  <input type="checkbox" checked={weaponForm.lock} onChange={(e) => setWeaponForm({ ...weaponForm, lock: e.target.checked })} />
                  Locked
                </label>
              </div>
            </>
          )}

          {draft && (
            <details className="text-xs text-neutral-500">
              <summary className="cursor-pointer">What the model read</summary>
              <pre className="mt-1 whitespace-pre-wrap font-mono">{modelRead.filter((l) => l && l.trim()).join("\n")}</pre>
            </details>
          )}
        </div>
      </div>

      <div className="flex gap-2">
        <button onClick={() => void save(false)} disabled={busy || !draft} className={`${button} border-emerald-900 text-emerald-300`}>
          Save & next
        </button>
        <button onClick={() => void save(true)} disabled={busy || !draft} className={`${button} border-amber-900 text-amber-300`}>
          Not an item
        </button>
        <button
          onClick={() => void remove()}
          disabled={busy || !current}
          className={`${button} ml-auto border-red-900 text-red-300`}
          title="Remove this sample and its label from the samples folder"
        >
          Delete sample
        </button>
      </div>
    </div>
  );
}
