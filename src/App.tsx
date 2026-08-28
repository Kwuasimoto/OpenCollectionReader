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
