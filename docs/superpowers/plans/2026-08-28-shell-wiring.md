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

Steps: add deps + capability → write module → register → `cargo check -p opencollectionreader` → commit `feat(shell): pipeline commands and event bridge`.

---

### Task 2: Frontend — events, labels, card, controls

**Files:**
- Create: `src/lib/events.ts`, `src/lib/labels.ts`, `src/ArtifactCard.tsx`
- Modify: `src/lib/commands.ts`, `src/App.tsx`, `package.json`

**Interfaces:**
- Consumes Task 1 commands and the `pipeline-event` channel.
- Produces `PipelineEvent` union (`status` | `artifact-logged` | `duplicate` | `rejected`), `onPipelineEvent(handler): Promise<UnlistenFn>`, `statLabel(key)`, `setLabel(key)`, `slotLabel(key)`, `formatValue(key, value)`.

Tests: `npx tsc --noEmit` clean; behaviour verified live in Task 3.

Steps: install `@tauri-apps/plugin-dialog` → write files → `npx tsc --noEmit` → commit `feat(ui): start/stop, status, counters, last-artifact card`.

---

### Task 3: Live verification

Run `npm run tauri dev` (already running; the Rust change restarts it). With Bag → Artifacts open in game: click **Start**; expect status `Watching Genshin Impact (1920x1080)`, the Storm Cage card, counters `1 / N`, the GOOD file at the chosen path, and the pipeline's log lines in the pane. Click **Stop**; expect status `Stopped`. Screenshot with `scripts/screenshot-window.ps1` for the record. Commit any fixes.
