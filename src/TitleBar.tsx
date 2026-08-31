import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { PipelineState } from "./lib/events";

type Props = {
  status: { state: PipelineState; detail: string };
  onTop: boolean;
  onToggleOnTop: () => void;
};

const DOT: Record<PipelineState, string> = {
  watching: "bg-go shadow-[0_0_8px_var(--color-go)] motion-safe:animate-pulse-dot",
  searching: "bg-warn shadow-[0_0_8px_var(--color-warn)]",
  stopped: "bg-ink-faint",
};

/** Custom titlebar: brand, pipeline status, On-top, window controls.
 *  The window is undecorated; `data-tauri-drag-region` provides dragging
 *  (and double-click maximize) — it does not cascade, so every
 *  non-interactive child carries it too. */
export function TitleBar({ status, onTop, onToggleOnTop }: Props) {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    const w = getCurrentWindow();
    void w.isMaximized().then(setMaximized);
    const unlisten = w.onResized(() => {
      void w.isMaximized().then(setMaximized);
    });
    return () => {
      void unlisten.then((f) => f());
    };
  }, []);

  const winBtn = "h-[26px] w-[30px] text-xs leading-none text-ink-dim hover:bg-surface-2 hover:text-ink focus-visible:outline-2 focus-visible:outline-accent";
  const w = () => getCurrentWindow();

  return (
    <div data-tauri-drag-region className="relative flex h-9 flex-none items-center gap-3.5 border-b border-line bg-surface-1 pl-3.5 pr-2">
      <span data-tauri-drag-region className="flex items-center gap-2 font-display text-[13px] font-bold tracking-[0.22em] text-ink select-none">
        <img data-tauri-drag-region src="/icon.png" alt="" className="h-[18px] w-[18px]" draggable={false} />
        OPENCOLLECTIONREADER
      </span>
      <span data-tauri-drag-region className="flex min-w-0 items-center gap-2 font-mono text-[11px] text-ink-dim select-none">
        <span className={`h-[7px] w-[7px] flex-none ${DOT[status.state]}`} />
        <span data-tauri-drag-region className="truncate">{status.detail}</span>
      </span>
      <span data-tauri-drag-region className="flex-1 self-stretch" />
      <button
        onClick={onToggleOnTop}
        aria-pressed={onTop}
        title="Keep this window above the game"
        className={`h-[26px] px-2.5 font-display text-[10px] font-semibold tracking-[0.12em] uppercase focus-visible:outline-2 focus-visible:outline-accent ${
          onTop ? "border border-line-bright text-accent" : "border border-transparent text-ink-dim hover:bg-surface-2 hover:text-ink"
        }`}
      >
        ⌖ On top
      </button>
      <div className="flex gap-0.5">
        <button className={winBtn} title="Minimize" onClick={() => void w().minimize()}>
          –
        </button>
        <button className={winBtn} title={maximized ? "Restore" : "Maximize"} onClick={() => void w().toggleMaximize()}>
          {maximized ? "❐" : "▢"}
        </button>
        <button
          className={`${winBtn} hover:bg-stop/25 hover:text-white`}
          title="Close"
          onClick={() => void w().close()}
        >
          ✕
        </button>
      </div>
    </div>
  );
}
