import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { ArtifactCard } from "./ArtifactCard";
import { LogPane } from "./LogPane";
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

const OUTPUT_KEY = "outputPath";
const RECORD_KEY = "recordSamples";

type Status = { state: PipelineState; detail: string };
type Last = { name: string; artifact: Artifact; note?: string };

const DOT: Record<PipelineState, string> = {
  watching: "bg-emerald-400",
  searching: "bg-amber-400",
  stopped: "bg-neutral-500",
};

function readStoredPath(): string | null {
  try {
    return localStorage.getItem(OUTPUT_KEY);
  } catch {
    return null;
  }
}

function storePath(path: string) {
  try {
    localStorage.setItem(OUTPUT_KEY, path);
  } catch {
    /* per-viewer convenience only */
  }
}

const button = "rounded border border-neutral-700 px-3 py-1 text-sm hover:bg-neutral-800 disabled:opacity-40";

export default function App() {
  const [outputPath, setOutputPath] = useState("");
  const [running, setRunning] = useState(false);
  const [status, setStatus] = useState<Status>({ state: "stopped", detail: "Idle" });
  const [counts, setCounts] = useState({ session: 0, total: 0 });
  const [last, setLast] = useState<Last | null>(null);
  const [lastRejected, setLastRejected] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [logFile, setLogFile] = useState("");
  const [onTop, setOnTop] = useState(false);
  const [recordSamples, setRecordSamples] = useState(() => {
    try {
      return localStorage.getItem(RECORD_KEY) === "1";
    } catch {
      return false;
    }
  });
  const [samples, setSamples] = useState(0);

  useEffect(() => {
    const stored = readStoredPath();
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
          setLast({ name: e.name, artifact: e.artifact });
          setCounts({ session: e.sessionCount, total: e.totalCount });
          break;
        case "duplicate":
          setLast({ name: e.name, artifact: e.artifact, note: "already in file" });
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
        storePath(chosen);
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
    storePath(outputPath);
    setRunning(true);
    setCounts({ session: 0, total: r.data });
    setStatus({ state: "searching", detail: "Looking for Genshin Impact…" });
  };

  const stop = async () => {
    const r = await pipelineStop();
    if (!r.success) return setError(r.error);
    setRunning(false);
  };

  const openRejects = async () => {
    const r = await rejectsDir();
    if (r.success) void revealItemInDir(r.data);
    else setError(r.error);
  };

  const openSamples = async () => {
    const r = await samplesDir();
    if (r.success) void revealItemInDir(r.data);
    else setError(r.error);
  };

  const toggleRecord = () => {
    const next = !recordSamples;
    setRecordSamples(next);
    try {
      localStorage.setItem(RECORD_KEY, next ? "1" : "0");
    } catch {
      /* per-viewer convenience only */
    }
  };

  const toggleOnTop = async () => {
    const next = !onTop;
    await getCurrentWindow().setAlwaysOnTop(next);
    setOnTop(next);
  };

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
        <div className="flex shrink-0 gap-2">
          <button onClick={() => void toggleOnTop()} className={button} title="Keep this window above the game">
            {onTop ? "On top ✓" : "On top"}
          </button>
          <button onClick={() => void logTest()} className={button}>
            Log test
          </button>
          <button onClick={() => logFile && void revealItemInDir(logFile)} className={button}>
            Log folder
          </button>
          <button onClick={() => void openRejects()} className={button}>
            Rejects folder
          </button>
          <button onClick={() => void openSamples()} className={button} title="Panels recorded for training">
            Samples folder
          </button>
        </div>
      </header>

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
          <button
            onClick={() => void start()}
            disabled={!outputPath}
            className={`${button} border-emerald-900 text-emerald-300`}
          >
            Start
          </button>
        )}
      </section>

      <section className="flex items-center gap-6 text-sm">
        <span>
          This session: <span className="font-semibold">{counts.session}</span>
        </span>
        <span>
          In file: <span className="font-semibold">{counts.total}</span>
        </span>
        <label className="flex items-center gap-2 text-neutral-300" title="Save every panel seen to the samples folder, for training a model">
          <input type="checkbox" checked={recordSamples} onChange={toggleRecord} disabled={running} />
          Record panels for training
          {samples > 0 && <span className="text-neutral-500">({samples} saved)</span>}
        </label>
        {error && <span className="truncate text-red-400">{error}</span>}
        {!error && lastRejected && <span className="truncate text-amber-300">Last rejected: {lastRejected}</span>}
      </section>

      <section>
        {last ? (
          <ArtifactCard name={last.name} artifact={last.artifact} note={last.note} />
        ) : (
          <div className="rounded border border-dashed border-neutral-800 p-3 text-sm text-neutral-500">
            No artifacts yet. Open Bag → Artifacts in game, press Start, then click through your pieces.
          </div>
        )}
      </section>

      <section className="min-h-0 flex-1">
        <LogPane />
      </section>

      <footer className="truncate text-[11px] text-neutral-600" title={logFile}>
        {logFile}
      </footer>
    </div>
  );
}
