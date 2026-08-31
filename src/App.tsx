import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ArtifactCard } from "./ArtifactCard";
import { WeaponCard } from "./WeaponCard";
import { CharacterCard } from "./CharacterCard";
import { LogPane } from "./LogPane";
import { Review } from "./Review";
import { Collection } from "./Collection";
import { Models } from "./Models";
import { TitleBar } from "./TitleBar";
import { Backdrop } from "./Backdrop";
import {
  defaultOutputPath,
  logPath,
  modelInstall,
  modelsStatus,
  preselectedGames,
  logTest,
  pipelineRunning,
  pipelineStart,
  pipelineStop,
  rejectsDir,
  samplesDir,
} from "./lib/commands";
import { onPipelineEvent, type Artifact, type PipelineEvent, type PipelineState } from "./lib/events";
import type { Character, Weapon } from "./lib/commands";

const OUTPUT_KEY = "outputPath";
const RECORD_KEY = "recordSamples";

type Tab = "scan" | "collection" | "models" | "review" | "log";
type Status = { state: PipelineState; detail: string };
type Last =
  | { kind: "artifact"; name: string; artifact: Artifact; note?: string }
  | { kind: "weapon"; name: string; weapon: Weapon; rarity?: number | null; note?: string }
  | { kind: "character"; name: string; character: Character; rarity?: number | null }
  | { kind: "character-progress"; name: string; progress: { key: string; attributes: boolean; constellation: boolean; talents: boolean } };

function readStored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function store(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* per-viewer convenience only */
  }
}

import { btn, button } from "./lib/ui";

export default function App() {
  const [tab, setTab] = useState<Tab>("scan");
  const [outputPath, setOutputPath] = useState("");
  const [running, setRunning] = useState(false);
  const [status, setStatus] = useState<Status>({ state: "stopped", detail: "Idle" });
  const [counts, setCounts] = useState({ session: 0, total: 0 });
  const [weaponCounts, setWeaponCounts] = useState<{ session: number; total: number | null }>({ session: 0, total: null });
  const [characterCount, setCharacterCount] = useState<number | null>(null);
  const [last, setLast] = useState<Last | null>(null);
  const [lastRejected, setLastRejected] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [logFile, setLogFile] = useState("");
  const [onTop, setOnTop] = useState(false);
  const [recordSamples, setRecordSamples] = useState(() => readStored(RECORD_KEY) === "1");
  const [samples, setSamples] = useState(0);
  /** Bumped per logged/duplicate event so the live card remounts and its
   *  target-lock animation restarts. */
  const [eventSeq, setEventSeq] = useState(0);
  /** null while unknown; false means no line model is installed yet, so
   *  scanning cannot start. */
  const [modelReady, setModelReady] = useState<boolean | null>(null);
  /** Set while a model chosen in the installer is being downloaded. */
  const [autoInstall, setAutoInstall] = useState<{ name: string; pct: number | null; error?: string } | null>(null);

  const checkModels = async () => {
    const r = await modelsStatus();
    if (r.success) setModelReady(r.data.some((m) => m.installed));
  };

  /** The installer's game-selection page leaves a marker; install those
   *  models now so the first launch needs no Models-tab detour. */
  const runPreselected = async () => {
    const pre = await preselectedGames();
    if (!pre.success || pre.data.length === 0) return;
    const status = await modelsStatus();
    const nameOf = (id: string) =>
      (status.success && status.data.find((m) => m.id === id)?.name) || id;
    const unlisten = await listen<{ id: string; received: number; total: number }>(
      "model-progress",
      (e) => {
        const pct = e.payload.total > 0 ? Math.round((e.payload.received / e.payload.total) * 100) : null;
        setAutoInstall((cur) => (cur ? { ...cur, pct } : cur));
      },
    );
    try {
      for (const id of pre.data) {
        setAutoInstall({ name: nameOf(id), pct: null });
        const r = await modelInstall(id);
        if (!r.success) {
          setAutoInstall({ name: nameOf(id), pct: null, error: r.error });
          return;
        }
        await checkModels();
      }
      setAutoInstall(null);
    } finally {
      unlisten();
    }
  };

  useEffect(() => {
    const stored = readStored(OUTPUT_KEY);
    if (stored) setOutputPath(stored);
    else void defaultOutputPath().then((r) => r.success && setOutputPath(r.data));
    void logPath().then((r) => setLogFile(r.success ? r.data : ""));
    void pipelineRunning().then((r) => r.success && setRunning(r.data));
    void checkModels().then(runPreselected);

    const handle = (e: PipelineEvent) => {
      if (["artifact-logged", "duplicate", "weapon-logged", "weapon-duplicate", "character-logged"].includes(e.type)) {
        setEventSeq((n) => n + 1);
      }
      switch (e.type) {
        case "status":
          setStatus({ state: e.state, detail: e.detail });
          if (e.state === "stopped") setRunning(false);
          break;
        case "artifact-logged":
          setLast({ kind: "artifact", name: e.name, artifact: e.artifact });
          setCounts({ session: e.sessionCount, total: e.totalCount });
          break;
        case "duplicate":
          setLast({ kind: "artifact", name: e.name, artifact: e.artifact, note: "already in file" });
          break;
        case "weapon-logged":
          setLast({ kind: "weapon", name: e.name, weapon: e.weapon, rarity: e.rarity });
          setWeaponCounts({ session: e.sessionCount, total: e.totalCount });
          break;
        case "weapon-duplicate":
          setLast({ kind: "weapon", name: e.name, weapon: e.weapon, rarity: e.rarity, note: "already in file" });
          break;
        case "character-progress":
          setLast({ kind: "character-progress", name: e.name, progress: { key: e.key, attributes: e.attributes, constellation: e.constellation, talents: e.talents } });
          break;
        case "character-logged":
          setLast({ kind: "character", name: e.name, character: e.character, rarity: e.rarity });
          setCharacterCount(e.totalCount);
          break;
        case "character-unidentified":
          setLastRejected(`${e.tab} read before this character's Attributes tab — open Attributes and it will attach`);
          break;
        case "rejected":
          setLastRejected(e.reason);
          break;
        case "sample-saved":
          setSamples(e.count);
          break;
      }
    };
    if (import.meta.env.DEV) {
      // Deterministic scan-feedback testing: pipeline events cannot be
      // replayed from disk, so scripts/devtools.mjs fires synthetic ones.
      (window as unknown as { __injectPipelineEvent?: typeof handle }).__injectPipelineEvent = handle;
    }
    const unlisten = onPipelineEvent(handle);
    return () => {
      void unlisten.then((f) => f());
    };
  }, []);

  const choosePath = async () => {
    try {
      const chosen = await save({
        defaultPath: outputPath || undefined,
        filters: [{ name: "GOOD JSON", extensions: ["json"] }],
      });
      if (chosen) {
        setOutputPath(chosen);
        store(OUTPUT_KEY, chosen);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const start = async () => {
    setError(null);
    setLastRejected(null);
    const r = await pipelineStart(outputPath, recordSamples);
    if (!r.success) return setError(r.error);
    store(OUTPUT_KEY, outputPath);
    setRunning(true);
    setCounts({ session: 0, total: r.data });
    setWeaponCounts({ session: 0, total: null });
    setCharacterCount(null);
    setStatus({ state: "searching", detail: "Looking for Genshin Impact…" });
  };

  const stop = async () => {
    const r = await pipelineStop();
    if (!r.success) return setError(r.error);
    setRunning(false);
  };

  const reveal = async (dir: () => Promise<{ success: true; data: string } | { success: false; error: string }>) => {
    const r = await dir();
    if (r.success) void revealItemInDir(r.data);
    else setError(r.error);
  };

  const toggleRecord = () => {
    const next = !recordSamples;
    setRecordSamples(next);
    store(RECORD_KEY, next ? "1" : "0");
  };

  const toggleOnTop = async () => {
    const next = !onTop;
    await getCurrentWindow().setAlwaysOnTop(next);
    setOnTop(next);
  };

  // The previous card, kept one event back so it can slide out while
  // the new one slides in (character-progress updates swap in place).
  const prevRef = useRef<{ last: Last; seq: number } | null>(null);
  const outgoing = last && prevRef.current && prevRef.current.seq !== eventSeq ? prevRef.current : null;
  useEffect(() => {
    if (last) prevRef.current = { last, seq: eventSeq };
  }, [last, eventSeq]);

  const renderCard = (l: Last) =>
    l.kind === "artifact" ? (
      <ArtifactCard name={l.name} artifact={l.artifact} note={l.note} />
    ) : l.kind === "weapon" ? (
      <WeaponCard name={l.name} weapon={l.weapon} rarity={l.rarity} note={l.note} />
    ) : l.kind === "character" ? (
      <CharacterCard name={l.name} character={l.character} rarity={l.rarity} />
    ) : (
      <CharacterCard name={l.name} progress={l.progress} />
    );

  const tabButton = (t: Tab, label: string) => (
    <button
      onClick={() => setTab(t)}
      className={`border-b-2 px-3.5 pt-1.5 pb-2 font-display text-xs font-semibold tracking-[0.16em] uppercase transition-colors ${
        tab === t ? "border-accent text-accent" : "border-transparent text-ink-faint hover:text-ink-dim"
      }`}
    >
      {label}
    </button>
  );

  return (
    <div className="relative flex h-full flex-col">
      <Backdrop />
      <TitleBar status={status} onTop={onTop} onToggleOnTop={() => void toggleOnTop()} />
      <nav className="relative flex gap-0.5 border-b border-line px-3 pt-1.5">
        {tabButton("scan", "Scan")}
        {tabButton("collection", "Collection")}
        {tabButton("models", "Models")}
        {tabButton("review", "Review")}
        {tabButton("log", "Log")}
      </nav>
      <main className="relative flex min-h-0 flex-1 flex-col gap-3 p-3">

      {tab === "scan" && (
        <>
          <section className="flex items-center gap-2">
            <input
              value={outputPath}
              onChange={(e) => setOutputPath(e.target.value)}
              disabled={running}
              spellCheck={false}
              className="min-w-0 flex-1 rounded border border-line bg-surface-1 px-2 py-1 font-mono text-xs disabled:opacity-60"
              placeholder="Output GOOD file"
            />
            <button onClick={() => void choosePath()} disabled={running} className={button}>
              Browse…
            </button>
            {running ? (
              <button onClick={() => void stop()} className={btn("stop")}>
                Stop
              </button>
            ) : (
              <button
                onClick={() => void start()}
                disabled={!outputPath || modelReady === false}
                title={modelReady === false ? "Install a line model first (Models tab)" : undefined}
                className={`${btn("go")} shadow-glow-go`}
              >
                Start
              </button>
            )}
          </section>

          <section className="flex flex-wrap items-stretch gap-2">
            <Readout label="Session" value={counts.session} />
            <Readout label="In file" value={counts.total} />
            <Readout label="Weapons" value={weaponCounts.total ?? weaponCounts.session} sub={weaponCounts.total !== null ? `+${weaponCounts.session} now` : undefined} />
            <Readout label="Characters" value={characterCount ?? "—"} />
            <div className="flex min-w-52 flex-1 flex-col items-end justify-between gap-1.5">
              <span className="flex gap-2">
                <button onClick={() => void reveal(rejectsDir)} className={button}>
                  Rejects folder
                </button>
                <button onClick={() => void reveal(samplesDir)} className={button}>
                  Samples folder
                </button>
              </span>
              <label className="flex items-center gap-2 text-xs text-ink-dim" title="Save every panel seen to the samples folder, for training a model">
                <input type="checkbox" checked={recordSamples} onChange={toggleRecord} disabled={running} />
                Record panels for training
                {samples > 0 && <span className="text-ink-faint">({samples} saved)</span>}
              </label>
            </div>
            {error && <span className="w-full truncate text-sm text-stop">{error}</span>}
            {!error && lastRejected && <span className="w-full truncate text-sm text-warn">Last rejected: {lastRejected}</span>}
          </section>

          <section>
            {last ? (
              <div key={eventSeq} className="relative">
                {last.kind !== "character-progress" && !("note" in last && last.note) && (
                  <>
                    <span className="brk brk-tl" /><span className="brk brk-tr" />
                    <span className="brk brk-bl" /><span className="brk brk-br" />
                  </>
                )}
                <div className="relative overflow-hidden">
                  {outgoing && (
                    <div className="card-swap-out pointer-events-none absolute inset-0" aria-hidden>
                      {renderCard(outgoing.last)}
                    </div>
                  )}
                  {renderCard(last)}
                </div>
              </div>
            ) : (
              autoInstall ? (
                <div className="border border-accent/40 bg-accent/5 p-3 text-sm">
                  <span className="font-display text-[10px] font-semibold tracking-[0.18em] text-accent uppercase">
                    {autoInstall.error ? "Model install failed" : "Setting up"}
                  </span>
                  {autoInstall.error ? (
                    <p className="mt-1 text-ink-dim">
                      {autoInstall.error}{" "}
                      <button className="text-accent underline underline-offset-2" onClick={() => setTab("models")}>
                        Retry from the Models tab
                      </button>
                    </p>
                  ) : (
                    <p className="mt-1 text-ink-dim">
                      Downloading the {autoInstall.name} model{autoInstall.pct !== null ? ` — ${autoInstall.pct}%` : "…"}
                    </p>
                  )}
                </div>
              ) : modelReady === false ? (
                <div className="border border-accent/40 bg-accent/5 p-3 text-sm">
                  <span className="font-display text-[10px] font-semibold tracking-[0.18em] text-accent uppercase">
                    No line model installed
                  </span>
                  <p className="mt-1 text-ink-dim">
                    Models are downloaded per game so you only store what you scan.{" "}
                    <button className="text-accent underline underline-offset-2" onClick={() => setTab("models")}>
                      Open the Models tab
                    </button>{" "}
                    to install one.
                  </p>
                </div>
              ) : (
                <div className="border border-dashed border-line p-3 text-sm text-ink-faint">
                  Nothing logged yet. Press Start, then click through Bag → Artifacts / Weapons, or a character's
                  Attributes, Constellation and Talents tabs.
                </div>
              )
            )}
          </section>

          <section className="min-h-0 flex-1">
            <LogPane />
          </section>
        </>
      )}

      {tab === "collection" && <Collection outputPath={outputPath} />}

      {tab === "models" && <Models onChange={() => void checkModels()} />}

      {tab === "review" && <Review />}

      {tab === "log" && (
        <>
          <section className="flex items-center gap-2">
            <button onClick={() => void logTest()} className={button}>
              Log test
            </button>
            <button onClick={() => logFile && void revealItemInDir(logFile)} className={button}>
              Log folder
            </button>
            <span className="truncate text-[11px] text-ink-faint" title={logFile}>
              {logFile}
            </span>
          </section>
          <section className="min-h-0 flex-1">
            <LogPane />
          </section>
        </>
      )}
      </main>
    </div>
  );
}

/** One labeled mono counter on the Scan tab. */
function Readout({ label, value, sub }: { label: string; value: number | string; sub?: string }) {
  return (
    <div className="min-w-28 border border-line bg-surface-1 px-3 py-1.5">
      <span className="block font-display text-[10px] font-semibold tracking-[0.18em] text-ink-faint uppercase">{label}</span>
      <span className="font-mono text-xl text-ink tabular-nums">{value}</span>
      {sub && <span className="ml-2 font-mono text-[10px] text-ink-faint">{sub}</span>}
    </div>
  );
}
