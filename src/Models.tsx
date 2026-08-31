import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { modelInstall, modelRemove, modelsStatus, type ModelStatus } from "./lib/commands";
import { btn } from "./lib/ui";

/** Bytes as the catalogue reports them. */
const mb = (bytes: number) => `${(bytes / 1_000_000).toFixed(1)} MB`;

type Progress = { id: string; file: string; received: number; total: number };

/** Models are downloaded per game rather than bundled, so a user only
 *  stores what they scan. */
export function Models({ onChange }: { onChange?: () => void }) {
  const [rows, setRows] = useState<ModelStatus[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    const r = await modelsStatus();
    if (r.success) setRows(r.data);
    else setError(r.error);
  }, []);

  useEffect(() => {
    void refresh();
    const unlisten = listen<Progress>("model-progress", (e) => setProgress(e.payload));
    return () => {
      void unlisten.then((f) => f());
    };
  }, [refresh]);

  const run = async (id: string, action: (id: string) => Promise<{ success: boolean; error?: string }>) => {
    setBusy(id);
    setError(null);
    setProgress(null);
    const r = (await action(id)) as { success: boolean; error?: string };
    setBusy(null);
    setProgress(null);
    if (!r.success) setError(r.error ?? "failed");
    await refresh();
    onChange?.();
  };

  const offline = rows?.find((r) => r.offlineReason)?.offlineReason ?? null;

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-3">
      <section className="border border-line bg-surface-1 px-3.5 py-3 text-sm">
        <span className="font-display text-[10px] font-semibold tracking-[0.18em] text-accent uppercase">
          Line models
        </span>
        <p className="mt-1 text-ink-dim">
          Each game is read by its own model, installed on demand — you only store the games you scan. Models live in the
          app's data folder and can be removed any time.
        </p>
      </section>

      {error && <p className="border border-stop/40 bg-stop/5 px-3 py-2 text-sm text-stop">{error}</p>}
      {offline && !error && (
        <p className="border border-warn/40 bg-warn/5 px-3 py-2 text-sm text-warn">
          Catalogue unreachable — {offline}. Installed models still work.
        </p>
      )}

      <section className="min-h-0 flex-1 overflow-y-auto">
        {rows === null ? (
          <p className="border border-dashed border-line p-3 text-sm text-ink-faint">Checking installed models…</p>
        ) : (
          <div className="flex flex-col gap-2">
            {rows.map((m) => {
              const active = busy === m.id;
              const pct = progress && progress.id === m.id && progress.total > 0
                ? Math.round((progress.received / progress.total) * 100)
                : null;
              return (
                <div key={m.id} className="border border-line bg-surface-1 px-3.5 py-3">
                  <div className="flex flex-wrap items-baseline gap-x-3">
                    <span className="font-display text-base font-bold tracking-wide">{m.name}</span>
                    <span className="font-mono text-xs text-ink-dim tabular-nums">
                      r{m.revision} · {mb(m.bytes)}
                    </span>
                    <span
                      className={`border px-2 py-0.5 font-display text-[10px] font-semibold tracking-[0.12em] uppercase ${
                        m.installed ? "border-go/40 text-go" : "border-line text-ink-faint"
                      }`}
                    >
                      {m.installed ? (m.updateAvailable ? "update available" : "installed") : "not installed"}
                    </span>
                    <span className="ml-auto flex gap-2">
                      {(!m.installed || m.updateAvailable) && (
                        <button
                          className={btn("go")}
                          disabled={active || !!offline}
                          onClick={() => void run(m.id, modelInstall)}
                        >
                          {active ? "Installing…" : m.updateAvailable ? "Update" : "Install"}
                        </button>
                      )}
                      {m.installed && (
                        <button className={btn("stop")} disabled={active} onClick={() => void run(m.id, modelRemove)}>
                          Remove
                        </button>
                      )}
                    </span>
                  </div>
                  {pct !== null && (
                    <div className="mt-2">
                      <div className="h-1 w-full bg-surface-2">
                        <div className="h-full bg-accent transition-[width]" style={{ width: `${pct}%` }} />
                      </div>
                      <div className="mt-1 font-mono text-[10px] text-ink-faint tabular-nums">
                        {progress?.file} — {pct}%
                      </div>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
