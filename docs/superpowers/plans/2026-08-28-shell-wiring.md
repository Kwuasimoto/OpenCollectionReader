# Shell Wiring Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development (recommended) or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Tauri window drives `ocr-core`: pick an output file, Start/Stop, live status, counters, a last-artifact card, rejects folder — with every pipeline log line already landing in the log pane.

**Architecture:** `src-tauri` gains a `pipeline` module holding `Option<ocr_core::pipeline::Handle>` in Tauri managed state. `pipeline_start` builds a `Config` and passes a sink that re-emits each `ocr_core::pipeline::Event` on one Tauri event channel, `pipeline-event`, as the serde-tagged JSON the core already produces. The frontend listens on that channel and reduces it into UI state. No core changes.

**Tech Stack:** Tauri 2 (`Emitter`, managed state), tauri-plugin-dialog 2 (save dialog), React 19, TypeScript strict, Tailwind v4.

## Global Constraints

- One event channel, `pipeline-event`; payload is `ocr_core::pipeline::Event` serialized as-is (`type` tag, kebab-case variants, camelCase fields).
- Fallible frontend calls return `Result<T, E>` via `src/lib/commands.ts`; never throw.
- Default output: `<Documents>\OpenCollectionReader\artifacts.good.json`. The chosen path is remembered in `localStorage` (`outputPath`).
- Rejects go to `<app data dir>\rejects`; log file location unchanged.
- Core log lines at DEBUG and above reach the pane (`level_for("ocr_core", Debug)`).
- No input to the game. Always-on-top is a user toggle, off by default.

## File Structure

```
src-tauri/Cargo.toml              + ocr-core, tauri-plugin-dialog
src-tauri/capabilities/default.json + dialog:default, core:window:allow-set-always-on-top
src-tauri/src/lib.rs              register plugin, state, commands; level_for ocr_core
src-tauri/src/pipeline.rs         PipelineState; pipeline_start/stop/running, default_output_path, rejects_dir
src/lib/events.ts                 PipelineEvent type + onPipelineEvent()
src/lib/commands.ts               + pipeline*/path commands
src/lib/labels.ts                 GOOD key → display label helpers
src/ArtifactCard.tsx              last artifact
src/App.tsx                       status, counters, controls, card, log pane
package.json                      + @tauri-apps/plugin-dialog
```

---

### Task 1: Pipeline commands in the shell

**Files:**
- Create: `src-tauri/src/pipeline.rs`
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`

**Interfaces:**
- Consumes `ocr_core::pipeline::{start, Config, Event, Handle}`.
- Produces commands: `pipeline_start(output: String, input: Option<String>) -> Result<(), String>`, `pipeline_stop() -> Result<(), String>`, `pipeline_running() -> bool`, `default_output_path() -> Result<String, String>`, `rejects_dir() -> Result<String, String>` (creates it).
- Produces Tauri event `pipeline-event` with the core `Event` JSON.

Tests: `pipeline::tests::start_twice_is_an_error` is not unit-testable without the game; the shell logic is thin. Verified by `cargo test -p opencollectionreader` (existing), `cargo check`, and the live run in Task 3.

Steps (done): add deps + capability → write module → register → `cargo check -p opencollectionreader` → commit `feat(shell): pipeline commands and event bridge`.

---

- [x] **Done** — commit `cf8de1c`. Final code:

`src-tauri/src/pipeline.rs`:

```rust
//! Bridges `ocr_core::pipeline` into Tauri: managed state for the handle,
//! commands to drive it, and one event channel for everything it reports.

use ocr_core::pipeline::{self, Config, Event, Handle};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

/// Every core [`Event`] is emitted on this channel, serialized as-is.
pub const EVENT: &str = "pipeline-event";

#[derive(Default)]
pub struct PipelineState(Mutex<Option<Handle>>);

fn lock(state: &PipelineState) -> MutexGuard<'_, Option<Handle>> {
    state.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn rejects_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("rejects");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Starts watching. Returns how many artifacts the output file already holds.
#[tauri::command]
pub fn pipeline_start(
    app: AppHandle,
    state: State<'_, PipelineState>,
    output: String,
    input: Option<String>,
) -> Result<usize, String> {
    let mut slot = lock(&state);
    if slot.is_some() {
        return Err("pipeline is already running".into());
    }
    let cfg = Config {
        output: PathBuf::from(output),
        input: input.map(PathBuf::from),
        rejects_dir: rejects_path(&app)?,
    };
    log::info!("starting pipeline, output {}", cfg.output.display());
    let emitter = app.clone();
    let handle = pipeline::start(cfg, move |event: Event| {
        if let Err(e) = emitter.emit(EVENT, &event) {
            log::error!("emit failed: {e}");
        }
    })
    .map_err(|e| e.to_string())?;
    let total = handle.initial_count();
    *slot = Some(handle);
    Ok(total)
}

#[tauri::command]
pub fn pipeline_stop(state: State<'_, PipelineState>) -> Result<(), String> {
    let handle = lock(&state).take().ok_or("pipeline is not running")?;
    handle.stop();
    log::info!("pipeline stopped");
    Ok(())
}

#[tauri::command]
pub fn pipeline_running(state: State<'_, PipelineState>) -> bool {
    lock(&state).is_some()
}

#[tauri::command]
pub fn default_output_path(app: AppHandle) -> Result<String, String> {
    let docs = app.path().document_dir().map_err(|e| e.to_string())?;
    Ok(docs.join("OpenCollectionReader").join("artifacts.good.json").display().to_string())
}

#[tauri::command]
pub fn rejects_dir(app: AppHandle) -> Result<String, String> {
    Ok(rejects_path(&app)?.display().to_string())
}
```

`src-tauri/src/lib.rs`:

```rust
mod logs;
mod pipeline;

use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("opencollectionreader_lib", log::LevelFilter::Debug)
                .level_for("ocr_core", log::LevelFilter::Debug)
                .timezone_strategy(TimezoneStrategy::UseLocal)
                .max_file_size(5_000_000)
                .rotation_strategy(RotationStrategy::KeepOne)
                // `.targets()` replaces the plugin's defaults; `.target()` would
                // append to them and log every line twice.
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::LogDir {
                        file_name: Some(logs::FILE_STEM.into()),
                    }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(pipeline::PipelineState::default())
        .invoke_handler(tauri::generate_handler![
            logs::log_tail,
            logs::log_path,
            logs::log_test,
            pipeline::pipeline_start,
            pipeline::pipeline_stop,
            pipeline::pipeline_running,
            pipeline::default_output_path,
            pipeline::rejects_dir,
        ])
        .setup(|_app| {
            log::info!("OpenCollectionReader started");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```


---

### Task 2: Frontend — events, labels, card, controls

**Files:**
- Create: `src/lib/events.ts`, `src/lib/labels.ts`, `src/ArtifactCard.tsx`
- Modify: `src/lib/commands.ts`, `src/App.tsx`, `package.json`

**Interfaces:**
- Consumes Task 1 commands and the `pipeline-event` channel.
- Produces `PipelineEvent` union (`status` | `artifact-logged` | `duplicate` | `rejected`), `onPipelineEvent(handler): Promise<UnlistenFn>`, `statLabel(key)`, `setLabel(key)`, `slotLabel(key)`, `formatValue(key, value)`.

Tests: `npx tsc --noEmit` clean; behaviour verified live in Task 3.

Steps (done): install `@tauri-apps/plugin-dialog` → write files → `npx tsc --noEmit` → commit `feat(ui): start/stop, status, counters, last-artifact card`.

---

- [x] **Done** — commit `cf8de1c`. Final code:

`src/lib/events.ts`:

```ts
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

/** GOOD artifact, exactly as `ocr_core::model::Artifact` serializes. */
export type Artifact = {
  setKey: string;
  slotKey: string;
  level: number;
  rarity: number;
  mainStatKey: string;
  location: string;
  lock: boolean;
  substats: { key: string; value: number }[];
};

export type PipelineState = "searching" | "watching" | "stopped";

/** `ocr_core::pipeline::Event`: serde `type` tag, kebab-case variants, camelCase fields. */
export type PipelineEvent =
  | { type: "status"; state: PipelineState; detail: string }
  | { type: "artifact-logged"; name: string; artifact: Artifact; sessionCount: number; totalCount: number }
  | { type: "duplicate"; name: string; artifact: Artifact }
  | { type: "rejected"; reason: string; rejectPath: string | null };

export const PIPELINE_EVENT = "pipeline-event";

export function onPipelineEvent(handler: (event: PipelineEvent) => void): Promise<UnlistenFn> {
  return listen<PipelineEvent>(PIPELINE_EVENT, (e) => handler(e.payload));
}
```

`src/lib/labels.ts`:

```ts
/** GOOD keys → what the game shows. */

const STAT_LABELS: Record<string, string> = {
  hp: "HP",
  hp_: "HP",
  atk: "ATK",
  atk_: "ATK",
  def: "DEF",
  def_: "DEF",
  eleMas: "Elemental Mastery",
  enerRech_: "Energy Recharge",
  heal_: "Healing Bonus",
  critRate_: "CRIT Rate",
  critDMG_: "CRIT DMG",
  physical_dmg_: "Physical DMG Bonus",
  anemo_dmg_: "Anemo DMG Bonus",
  geo_dmg_: "Geo DMG Bonus",
  electro_dmg_: "Electro DMG Bonus",
  hydro_dmg_: "Hydro DMG Bonus",
  pyro_dmg_: "Pyro DMG Bonus",
  cryo_dmg_: "Cryo DMG Bonus",
  dendro_dmg_: "Dendro DMG Bonus",
};

const SLOT_LABELS: Record<string, string> = {
  flower: "Flower",
  plume: "Plume",
  sands: "Sands",
  goblet: "Goblet",
  circlet: "Circlet",
};

export const statLabel = (key: string): string => STAT_LABELS[key] ?? key;
export const slotLabel = (key: string): string => SLOT_LABELS[key] ?? key;

/** Percent stats carry a trailing underscore in GOOD. */
export const formatValue = (key: string, value: number): string =>
  key.endsWith("_") ? `${value.toFixed(1)}%` : `${Math.round(value)}`;

/** `"EmblemOfSeveredFate"` → `"Emblem Of Severed Fate"`, `"HuTao"` → `"Hu Tao"`. */
export const spaced = (key: string): string => key.replace(/([a-z])([A-Z])/g, "$1 $2");
```

`src/lib/commands.ts`:

```ts
import { invoke } from "@tauri-apps/api/core";
import { type Result, ok, err } from "./result";

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<Result<T>> {
  try {
    return ok(await invoke<T>(cmd, args));
  } catch (e) {
    return err(typeof e === "string" ? e : String(e));
  }
}

export const logTail = (lines: number) => call<string[]>("log_tail", { lines });
export const logPath = () => call<string>("log_path");
export const logTest = () => call<void>("log_test");

/** Resolves to the number of artifacts already in the output file. */
export const pipelineStart = (output: string, input?: string) =>
  call<number>("pipeline_start", { output, input: input ?? null });
export const pipelineStop = () => call<void>("pipeline_stop");
export const pipelineRunning = () => call<boolean>("pipeline_running");
export const defaultOutputPath = () => call<string>("default_output_path");
export const rejectsDir = () => call<string>("rejects_dir");
```

`src/ArtifactCard.tsx`:

```tsx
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
```

`src/App.tsx`:

```tsx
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
} from "./lib/commands";
import { onPipelineEvent, type Artifact, type PipelineState } from "./lib/events";

const OUTPUT_KEY = "outputPath";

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
    const r = await pipelineStart(outputPath);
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
```


---

### Task 3: Live verification

Run `npm run tauri dev` (already running; the Rust change restarts it). With Bag → Artifacts open in game: click **Start**; expect status `Watching Genshin Impact (1920x1080)`, the Storm Cage card, counters `1 / N`, the GOOD file at the chosen path, and the pipeline's log lines in the pane. Click **Stop**; expect status `Stopped`. Screenshot with `scripts/screenshot-window.ps1` for the record. Commit any fixes.

- [x] **Done** — verified live 2026-08-28 11:48 — Storm Cage and Ornate Kabuto logged from the app, 113ms/110ms.
