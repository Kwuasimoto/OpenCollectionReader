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
