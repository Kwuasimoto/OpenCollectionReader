/** Shared control classes for the scanner/HUD system (tokens in index.css). */

export type Tone = "neutral" | "go" | "warn" | "stop";

const tones: Record<Tone, string> = {
  neutral: "border-line text-ink-dim hover:bg-surface-2 hover:text-ink",
  go: "border-go/40 text-go hover:bg-go/10",
  warn: "border-warn/40 text-warn hover:bg-warn/10",
  stop: "border-stop/40 text-stop hover:bg-stop/10",
};

/** A HUD button; tone is a parameter, never an appended class. */
export const btn = (tone: Tone = "neutral") =>
  `border bg-surface-1 px-3 py-1 font-display text-sm font-medium tracking-wide transition-colors disabled:opacity-40 focus-visible:outline-2 focus-visible:outline-accent ${tones[tone]}`;

/** Drop-in for the old shared `button` string. */
export const button = btn();

export const field =
  "border border-line bg-surface-1 px-2 py-1 text-sm focus-visible:outline-2 focus-visible:outline-accent";

export const labelCls = "text-xs text-ink-dim";
