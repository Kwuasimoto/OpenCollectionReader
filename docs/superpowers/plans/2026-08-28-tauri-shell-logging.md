# Tauri Shell + Logging Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use subagent-driven-development (recommended) or executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A runnable Tauri 2 desktop shell that writes a debug log file and shows the tail of that file in a pane, so every later module lands with visible diagnostics.

**Architecture:** `src-tauri` joins the existing Cargo workspace as a thin shell. `tauri-plugin-log` writes to stdout and `%LOCALAPPDATA%\com.opencollectionreader.app\logs\opencollectionreader.log`. The React UI polls a `log_tail` command once a second and renders the last 200 lines; what the pane shows is exactly what is on disk.

**Tech Stack:** Rust 1.97, Tauri 2.x, tauri-plugin-log 2, React 19, TypeScript 5.8, Vite 7, Tailwind CSS v4.

## Global Constraints

- Windows 10/11 only; WebView2 present (151.x verified).
- Bundle identifier `com.opencollectionreader.app`; product name `OpenCollectionReader`.
- Workspace edition 2024, resolver 3. `src-tauri` is a workspace member; `target/` stays at the repo root.
- No input to the game, no process hooking. The shell in this phase does not touch the game at all.
- TypeScript strict; fallible frontend calls return `Result<T, E>`, never throw.
- No `@tauri-apps/plugin-log` on the frontend — the pane reads the file through `log_tail`, one mechanism.

---

### Task 1: Move the scaffold into the workspace

**Files:**
- Create (moved from scaffold): `index.html`, `package.json`, `vite.config.ts`, `tsconfig.json`, `tsconfig.node.json`, `public/`, `src/`, `src-tauri/`
- Modify: `Cargo.toml` (workspace members), `.gitignore`
- Modify: `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/src/main.rs`, `package.json`

**Interfaces:**
- Produces: crate `opencollectionreader` with lib `opencollectionreader_lib` exposing `pub fn run()`.

- [x] **Step 1: Move scaffold files** (scaffold was generated with `npm create tauri-app@latest scaffold -- --template react-ts --manager npm --identifier com.opencollectionreader.app --yes`)

```bash
S=<scratchpad>/scaffold
cp -r $S/index.html $S/package.json $S/vite.config.ts $S/tsconfig.json $S/tsconfig.node.json $S/public $S/src $S/src-tauri .
rm src/App.css src/assets/react.svg
```

- [x] **Step 2: Add `src-tauri` to the workspace**

`Cargo.toml` members line becomes:

```toml
members = ["crates/*", "src-tauri"]
```

- [x] **Step 3: Rename the crate and use the workspace edition**

`src-tauri/Cargo.toml`:

```toml
[package]
name = "opencollectionreader"
version = "0.1.0"
description = "Passive Genshin Impact artifact logger"
edition.workspace = true
publish = false

[lib]
name = "opencollectionreader_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
tauri = { version = "2", features = [] }
tauri-plugin-opener = "2"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

`src-tauri/src/main.rs` last line becomes `opencollectionreader_lib::run()`.

- [x] **Step 4: Product name and window**

`src-tauri/tauri.conf.json`: `productName` → `"OpenCollectionReader"`; window → `{ "title": "OpenCollectionReader", "width": 960, "height": 640, "minWidth": 720, "minHeight": 480 }`.

`package.json`: `"name": "opencollectionreader"`.

- [x] **Step 5: Ignore generated files**

Append to `.gitignore`:

```
src-tauri/gen/schemas/
*.local
```

- [x] **Step 6: Verify it compiles**

Run: `cargo check -p opencollectionreader`
Expected: `Finished` with no errors.

- [x] **Step 7: Commit**

```bash
git add -A && git commit -m "feat: tauri shell scaffold in workspace"
```

---

### Task 2: Log file + `log_tail` command

**Files:**
- Create: `src-tauri/src/logs.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src-tauri/capabilities/default.json`
- Test: unit tests inside `src-tauri/src/logs.rs`

**Interfaces:**
- Produces commands: `log_tail(lines: usize) -> Result<Vec<String>, String>`, `log_path() -> Result<String, String>`, `log_test()`.
- Produces `logs::FILE_STEM = "opencollectionreader"`; the file is `<app_log_dir>/opencollectionreader.log`.

- [x] **Step 1: Add dependencies**

`src-tauri/Cargo.toml` `[dependencies]` gains:

```toml
tauri-plugin-log = "2"
log = "0.4"
```

- [x] **Step 2: Write the failing tests**

`src-tauri/src/logs.rs`:

```rust
//! Log file access for the UI. The pane shows the tail of the same file
//! tauri-plugin-log writes, so what you see is what is on disk.

use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub const FILE_STEM: &str = "opencollectionreader";
const TAIL_BYTES: u64 = 64 * 1024;

fn file_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_log_dir().map_err(|e| e.to_string())?;
    Ok(dir.join(format!("{FILE_STEM}.log")))
}

/// Last `n` lines of `text`, in file order.
pub fn tail_lines(text: &str, n: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].iter().map(|s| s.to_string()).collect()
}

/// Reads at most the last `max_bytes` of the file. Drops the first line when
/// the read started mid-file, since it is almost certainly partial.
fn read_tail(path: &PathBuf, max_bytes: u64) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(match (start > 0, text.find('\n')) {
        (true, Some(i)) => text[i + 1..].to_string(),
        _ => text.into_owned(),
    })
}

#[tauri::command]
pub fn log_tail(app: AppHandle, lines: usize) -> Result<Vec<String>, String> {
    let path = file_path(&app)?;
    match read_tail(&path, TAIL_BYTES) {
        Ok(text) => Ok(tail_lines(&text, lines)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("read {}: {e}", path.display())),
    }
}

#[tauri::command]
pub fn log_path(app: AppHandle) -> Result<String, String> {
    Ok(file_path(&app)?.display().to_string())
}

/// One line per level, so the file → pane path can be checked by hand.
#[tauri::command]
pub fn log_test() {
    log::debug!("debug: test line");
    log::info!("info: test line");
    log::warn!("warn: test line");
    log::error!("error: test line");
}

#[cfg(test)]
mod tests {
    use super::tail_lines;

    #[test]
    fn returns_last_n_lines_in_order() {
        assert_eq!(tail_lines("a\nb\nc\nd\n", 2), vec!["c", "d"]);
    }

    #[test]
    fn returns_everything_when_fewer_than_n() {
        assert_eq!(tail_lines("a\nb", 5), vec!["a", "b"]);
    }

    #[test]
    fn empty_input_gives_empty_vec() {
        assert!(tail_lines("", 3).is_empty());
    }
}
```

- [x] **Step 3: Run tests to verify they fail**

Run: `cargo test -p opencollectionreader`
Expected: compile error — `logs` module not declared in `lib.rs`.

- [x] **Step 4: Register the plugin and commands**

`src-tauri/src/lib.rs`:

```rust
mod logs;

use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("opencollectionreader_lib", log::LevelFilter::Debug)
                .timezone_strategy(TimezoneStrategy::UseLocal)
                .max_file_size(5_000_000)
                .rotation_strategy(RotationStrategy::KeepOne)
                .target(Target::new(TargetKind::Stdout))
                .target(Target::new(TargetKind::LogDir {
                    file_name: Some(logs::FILE_STEM.into()),
                }))
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            logs::log_tail,
            logs::log_path,
            logs::log_test
        ])
        .setup(|_app| {
            log::info!("OpenCollectionReader started");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

`src-tauri/capabilities/default.json` permissions gain `"log:default"`.

- [x] **Step 5: Run tests to verify they pass**

Run: `cargo test -p opencollectionreader`
Expected: `test result: ok. 3 passed`.

- [x] **Step 6: Commit**

```bash
git add -A && git commit -m "feat: log file via tauri-plugin-log and log_tail command"
```

---

### Task 3: Frontend log pane

**Files:**
- Create: `src/index.css`, `src/lib/result.ts`, `src/lib/commands.ts`, `src/LogPane.tsx`
- Modify: `src/App.tsx` (replace), `src/main.tsx`, `vite.config.ts`, `package.json`

**Interfaces:**
- Consumes: commands `log_tail`, `log_path`, `log_test` from Task 2.
- Produces: `Result<T, E>` helpers in `src/lib/result.ts` used by every later frontend module.

- [x] **Step 1: Install Tailwind v4**

Run: `npm install && npm install -D tailwindcss @tailwindcss/vite`

`vite.config.ts`: add `import tailwindcss from "@tailwindcss/vite";` and `plugins: [react(), tailwindcss()]`.

`src/index.css`:

```css
@import "tailwindcss";

html, body, #root { height: 100%; }
body { margin: 0; background: #0f1115; color: #e6e6e6; }
```

`src/main.tsx`: add `import "./index.css";` after the React imports.

- [x] **Step 2: Result helpers**

`src/lib/result.ts`:

```ts
export type Result<T, E = string> =
  | { success: true; data: T }
  | { success: false; error: E };

export const ok = <T>(data: T): Result<T, never> => ({ success: true, data });
export const err = <E>(error: E): Result<never, E> => ({ success: false, error });
```

- [x] **Step 3: Typed command wrappers**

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
```

- [x] **Step 4: Log pane**

`src/LogPane.tsx`:

```tsx
import { useEffect, useRef, useState } from "react";
import { logTail } from "./lib/commands";

const POLL_MS = 1000;
const LINES = 200;

function lineClass(line: string): string {
  if (line.includes("[ERROR]")) return "text-red-400";
  if (line.includes("[WARN]")) return "text-amber-300";
  if (line.includes("[DEBUG]")) return "text-neutral-500";
  return "text-neutral-300";
}

export function LogPane() {
  const [lines, setLines] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const stickToBottom = useRef(true);

  useEffect(() => {
    let cancelled = false;
    const tick = async () => {
      const result = await logTail(LINES);
      if (cancelled) return;
      if (result.success) {
        setLines(result.data);
        setError(null);
      } else {
        setError(result.error);
      }
    };
    void tick();
    const id = setInterval(tick, POLL_MS);
    return () => {
      cancelled = true;
      clearInterval(id);
    };
  }, []);

  useEffect(() => {
    const el = scrollRef.current;
    if (el && stickToBottom.current) el.scrollTop = el.scrollHeight;
  }, [lines]);

  const onScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    stickToBottom.current = el.scrollHeight - el.scrollTop - el.clientHeight < 8;
  };

  return (
    <div className="flex h-full flex-col rounded border border-neutral-800 bg-black/40">
      <div className="flex items-center justify-between border-b border-neutral-800 px-3 py-1.5 text-xs uppercase tracking-wide text-neutral-500">
        <span>Log · last {LINES} lines</span>
        {error && <span className="text-red-400 normal-case">{error}</span>}
      </div>
      <div
        ref={scrollRef}
        onScroll={onScroll}
        className="flex-1 overflow-auto px-3 py-2 font-mono text-xs leading-5 whitespace-pre"
      >
        {lines.length === 0 ? (
          <span className="text-neutral-600">No log lines yet.</span>
        ) : (
          lines.map((line, i) => (
            <div key={i} className={lineClass(line)}>
              {line}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
```

- [x] **Step 5: App shell**

`src/App.tsx`:

```tsx
import { useEffect, useState } from "react";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { LogPane } from "./LogPane";
import { logPath, logTest } from "./lib/commands";

export default function App() {
  const [path, setPath] = useState<string>("");

  useEffect(() => {
    void logPath().then((r) => setPath(r.success ? r.data : `(${r.error})`));
  }, []);

  const openLogFolder = () => {
    if (path) void revealItemInDir(path);
  };

  return (
    <div className="flex h-full flex-col gap-3 p-3">
      <header className="flex items-center justify-between">
        <div>
          <h1 className="text-lg font-semibold">OpenCollectionReader</h1>
          <p className="text-xs text-neutral-500">Idle — pipeline not wired yet</p>
        </div>
        <div className="flex gap-2">
          <button
            onClick={() => void logTest()}
            className="rounded border border-neutral-700 px-3 py-1 text-sm hover:bg-neutral-800"
          >
            Log test
          </button>
          <button
            onClick={openLogFolder}
            className="rounded border border-neutral-700 px-3 py-1 text-sm hover:bg-neutral-800"
          >
            Open log folder
          </button>
        </div>
      </header>

      <section className="rounded border border-dashed border-neutral-800 p-3 text-sm text-neutral-500">
        No artifacts yet.
      </section>

      <section className="min-h-0 flex-1">
        <LogPane />
      </section>

      <footer className="truncate text-[11px] text-neutral-600" title={path}>
        {path}
      </footer>
    </div>
  );
}
```

- [x] **Step 6: Typecheck**

Run: `npx tsc --noEmit`
Expected: no output (clean).

- [x] **Step 7: Run the dev server and verify end to end**

Run: `npm run tauri dev` (in background, output to a file).
Expected:
- Stdout contains `[INFO] OpenCollectionReader started` (Stdout target).
- `%LOCALAPPDATA%\com.opencollectionreader.app\logs\opencollectionreader.log` exists and contains the same line.
- The window's log pane shows that line within 1s of opening.
- Clicking **Log test** appends four lines (debug dim, info, warn amber, error red) to both the file and the pane.

- [x] **Step 8: Commit**

```bash
git add -A && git commit -m "feat: log pane polling the log file"
```
