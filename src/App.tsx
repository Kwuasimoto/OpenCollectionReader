import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ArtifactCard } from "./ArtifactCard";
import { WeaponCard } from "./WeaponCard";
import { CharacterCard } from "./CharacterCard";
import { LogPane } from "./LogPane";
import { Review } from "./Review";
import { Collection } from "./Collection";
import {
  defaultOutputPath,
  logPath,
  logTest,
  pipelineRunning,
  pipelineStart,
  pipelineStop,
  rejectsDir,
  samplesDir,
} from "./lib/commands";
import { onPipelineEvent, type Artifact, type PipelineState } from "./lib/events";
import type { Character, Weapon } from "./lib/commands";

const OUTPUT_KEY = "outputPath";
const RECORD_KEY = "recordSamples";

type Tab = "scan" | "collection" | "review" | "log";
type Status = { state: PipelineState; detail: string };
type Last =
  | { kind: "artifact"; name: string; artifact: Artifact; note?: string }
  | { kind: "weapon"; name: string; weapon: Weapon; note?: string }
  | { kind: "character"; name: string; character: Character }
  | { kind: "character-progress"; name: string; progress: { key: string; attributes: boolean; constellation: boolean; talents: boolean } };

const DOT: Record<PipelineState, string> = {
  watching: "bg-emerald-400",
  searching: "bg-amber-400",
  stopped: "bg-neutral-500",
};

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

const button = "rounded border border-neutral-700 px-3 py-1 text-sm hover:bg-neutral-800 disabled:opacity-40";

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

  useEffect(() => {
    const stored = readStored(OUTPUT_KEY);
    if (stored) setOutputPath(stored);
    else void defaultOutputPath().then((r) => r.success && setOutputPath(r.data));
    void logPath().then((r) => setLogFile(r.success ? r.data : ""));
    void pipelineRunning().then((r) => r.success && setRunning(r.data));

    const unlisten = onPipelineEvent((e) => {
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
          setLast({ kind: "weapon", name: e.name, weapon: e.weapon });
          setWeaponCounts({ session: e.sessionCount, total: e.totalCount });
          break;
        case "weapon-duplicate":
          setLast({ kind: "weapon", name: e.name, weapon: e.weapon, note: "already in file" });
          break;
        case "character-progress":
          setLast({ kind: "character-progress", name: e.name, progress: { key: e.key, attributes: e.attributes, constellation: e.constellation, talents: e.talents } });
          break;
        case "character-logged":
          setLast({ kind: "character", name: e.name, character: e.character });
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
    });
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

  const tabButton = (t: Tab, label: string) => (
    <button
      onClick={() => setTab(t)}
      className={`rounded px-3 py-1 text-sm ${tab === t ? "bg-neutral-800 text-white" : "text-neutral-400 hover:text-neutral-200"}`}
    >
      {label}
    </button>
  );

  return (
    <div className="flex h-full flex-col gap-3 p-3">
      <header className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-lg font-semibold">OpenCollectionReader</h1>
          <p className="flex items-center gap-2 text-xs text-neutral-400">
            <span className={`inline-block h-2 w-2 rounded-full ${DOT[status.state]}`} />
            <span className="truncate">{status.detail}</span>
          </p>
        </div>
        <nav className="flex gap-1 rounded border border-neutral-800 p-1">
          {tabButton("scan", "Scan")}
          {tabButton("collection", "Collection")}
          {tabButton("review", "Review")}
          {tabButton("log", "Log")}
        </nav>
        <button onClick={() => void toggleOnTop()} className={button} title="Keep this window above the game">
          {onTop ? "On top ✓" : "On top"}
        </button>
      </header>

      {tab === "scan" && (
        <>
          <section className="flex items-center gap-2">
            <input
              value={outputPath}
              onChange={(e) => setOutputPath(e.target.value)}
              disabled={running}
              spellCheck={false}
              className="min-w-0 flex-1 rounded border border-neutral-800 bg-black/40 px-2 py-1 font-mono text-xs disabled:opacity-60"
              placeholder="Output GOOD file"
            />
            <button onClick={() => void choosePath()} disabled={running} className={button}>
              Browse…
            </button>
            {running ? (
              <button onClick={() => void stop()} className={`${button} border-red-900 text-red-300`}>
                Stop
              </button>
            ) : (
              <button onClick={() => void start()} disabled={!outputPath} className={`${button} border-emerald-900 text-emerald-300`}>
                Start
              </button>
            )}
          </section>

          <section className="flex flex-wrap items-center gap-x-6 gap-y-2 text-sm">
            <span>
              This session: <span className="font-semibold">{counts.session}</span>
            </span>
            <span>
              In file: <span className="font-semibold">{counts.total}</span>
            </span>
            <span className="text-neutral-400">
              Weapons: <span className="font-semibold text-neutral-200">{weaponCounts.session}</span>
              {weaponCounts.total !== null && (
                <>
                  {" "}
                  / <span className="font-semibold text-neutral-200">{weaponCounts.total}</span> in file
                </>
              )}
            </span>
            {characterCount !== null && (
              <span className="text-neutral-400">
                Characters in file: <span className="font-semibold text-neutral-200">{characterCount}</span>
              </span>
            )}
            <label className="flex items-center gap-2 text-neutral-300" title="Save every panel seen to the samples folder, for training a model">
              <input type="checkbox" checked={recordSamples} onChange={toggleRecord} disabled={running} />
              Record panels for training
              {samples > 0 && <span className="text-neutral-500">({samples} saved)</span>}
            </label>
            <span className="ml-auto flex gap-2">
              <button onClick={() => void reveal(rejectsDir)} className={button}>
                Rejects folder
              </button>
              <button onClick={() => void reveal(samplesDir)} className={button}>
                Samples folder
              </button>
            </span>
            {error && <span className="w-full truncate text-red-400">{error}</span>}
            {!error && lastRejected && <span className="w-full truncate text-amber-300">Last rejected: {lastRejected}</span>}
          </section>

          <section>
            {last ? (
              last.kind === "artifact" ? (
                <ArtifactCard name={last.name} artifact={last.artifact} note={last.note} />
              ) : last.kind === "weapon" ? (
                <WeaponCard name={last.name} weapon={last.weapon} note={last.note} />
              ) : last.kind === "character" ? (
                <CharacterCard name={last.name} character={last.character} />
              ) : (
                <CharacterCard name={last.name} progress={last.progress} />
              )
            ) : (
              <div className="rounded border border-dashed border-neutral-800 p-3 text-sm text-neutral-500">
                Nothing logged yet. Press Start, then click through Bag → Artifacts / Weapons, or a character's Attributes,
                Constellation and Talents tabs.
              </div>
            )}
          </section>

          <section className="min-h-0 flex-1">
            <LogPane />
          </section>
        </>
      )}

      {tab === "collection" && <Collection outputPath={outputPath} />}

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
            <span className="truncate text-[11px] text-neutral-600" title={logFile}>
              {logFile}
            </span>
          </section>
          <section className="min-h-0 flex-1">
            <LogPane />
          </section>
        </>
      )}
    </div>
  );
}
