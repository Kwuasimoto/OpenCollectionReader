import { useEffect, useRef, useState } from "react";
import { logTail } from "./lib/commands";

const POLL_MS = 1000;
const LINES = 200;

const LEVEL_TONE: Record<string, { tag: string; msg: string }> = {
  ERROR: { tag: "border-stop/40 text-stop", msg: "text-stop" },
  WARN: { tag: "border-warn/40 text-warn", msg: "text-warn" },
  DEBUG: { tag: "border-line text-ink-faint", msg: "text-ink-faint" },
  INFO: { tag: "border-line text-ink-dim", msg: "text-ink-dim" },
};

/** `[date][time][LEVEL][target] message` from tauri-plugin-log. */
const LINE = /^\[[\d-]+\]\[([\d:]+)\]\[(\w+)\]\[([^\]]*)\]\s?(.*)$/s;

/** The module path, without the crate noise. */
function shortTarget(target: string): string {
  return target.replace("opencollectionreader_lib", "app").replace("ocr_core::", "");
}

/** Groups this short stay on one line; longer ones expand. */
const INLINE_MAX = 44;

/** Matching close index per open delimiter, string-aware; null when the
 *  line's braces don't balance (then it renders as-is). */
function matchDelims(s: string): Map<number, number> | null {
  const match = new Map<number, number>();
  const stack: number[] = [];
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === '"') {
      i++;
      while (i < s.length && (s[i] !== '"' || s[i - 1] === "\\")) i++;
      continue;
    }
    if (c === "{" || c === "[") stack.push(i);
    else if (c === "}" || c === "]") {
      const open = stack.pop();
      if (open === undefined || (s[open] === "{" ? "}" : "]") !== c) return null;
      match.set(open, i);
    }
  }
  return stack.length === 0 ? match : null;
}

/** Rust-debug / JSON payloads in a log message, indented: a group short
 *  enough stays inline, a longer one breaks one field per line. */
function prettyMessage(msg: string): string {
  if (!/[{[]/.test(msg)) return msg;
  const match = matchDelims(msg);
  if (!match) return msg;
  let out = "";
  let depth = 0;
  const pad = () => "  ".repeat(depth);
  for (let i = 0; i < msg.length; i++) {
    const c = msg[i];
    if (c === '"') {
      let j = i + 1;
      while (j < msg.length && (msg[j] !== '"' || msg[j - 1] === "\\")) j++;
      out += msg.slice(i, j + 1);
      i = j;
      continue;
    }
    if (c === "{" || c === "[") {
      const close = match.get(i);
      if (close !== undefined && close - i <= INLINE_MAX) {
        out += msg.slice(i, close + 1); // small leaf: verbatim
        i = close;
      } else {
        depth++;
        out += c + "\n" + pad();
        if (msg[i + 1] === " ") i++;
      }
      continue;
    }
    if (c === "}" || c === "]") {
      depth = Math.max(0, depth - 1);
      out = out.replace(/ $/, "");
      out += "\n" + pad() + c;
      continue;
    }
    if (c === "," && depth > 0) {
      out += ",\n" + pad();
      if (msg[i + 1] === " ") i++;
      continue;
    }
    out += c;
  }
  return out;
}

function LogLine({ line }: { line: string }) {
  const m = line.match(LINE);
  if (!m) {
    return <div className="whitespace-pre-wrap break-words text-ink-dim">{line}</div>;
  }
  const [, time, level, target, msg] = m;
  const tone = LEVEL_TONE[level] ?? LEVEL_TONE.INFO;
  return (
    <div className="flex items-baseline gap-2 py-px">
      <span className="shrink-0 text-ink-faint">{time}</span>
      <span className={`w-12 shrink-0 border text-center text-[9px] font-semibold tracking-wider ${tone.tag}`}>{level}</span>
      <span className="w-20 shrink-0 truncate text-[10px] text-ink-faint/80" title={target}>
        {shortTarget(target)}
      </span>
      <span className={`min-w-0 flex-1 whitespace-pre-wrap break-words ${tone.msg}`}>{prettyMessage(msg)}</span>
    </div>
  );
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
    <div className="flex h-full flex-col border border-line bg-surface-1">
      <div className="flex items-center justify-between border-b border-line px-3 py-1.5 font-display text-[10px] font-semibold tracking-[0.18em] text-ink-faint uppercase">
        <span>Log · last {LINES} lines</span>
        {error && <span className="text-stop normal-case">{error}</span>}
      </div>
      <div
        ref={scrollRef}
        onScroll={onScroll}
        className="flex-1 overflow-x-hidden overflow-y-auto px-3 py-2 font-mono text-xs leading-5"
      >
        {lines.length === 0 ? (
          <span className="text-ink-faint">No log lines yet.</span>
        ) : (
          lines.map((line, i) => <LogLine key={i} line={line} />)
        )}
      </div>
    </div>
  );
}
