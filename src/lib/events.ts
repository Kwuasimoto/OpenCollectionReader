import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { Character, Tab, Weapon } from "./commands";

/** GOOD artifact, exactly as `ocr_core::model::Artifact` serializes. */
export type Artifact = {
  setKey: string;
  slotKey: string;
  level: number;
  rarity: number;
  mainStatKey: string;
  location: string;
  lock: boolean;
  substats: { key: string; value: number; unactivated?: boolean }[];
};

export type PipelineState = "searching" | "watching" | "stopped";

/** `ocr_core::pipeline::Event`: serde `type` tag, kebab-case variants, camelCase fields. */
export type PipelineEvent =
  | { type: "status"; state: PipelineState; detail: string }
  | { type: "artifact-logged"; name: string; artifact: Artifact; sessionCount: number; totalCount: number }
  | { type: "duplicate"; name: string; artifact: Artifact }
  | { type: "weapon-logged"; name: string; weapon: Weapon; rarity: number | null; sessionCount: number; totalCount: number }
  | { type: "weapon-duplicate"; name: string; weapon: Weapon; rarity: number | null }
  | { type: "character-progress"; key: string; name: string; attributes: boolean; constellation: boolean; talents: boolean }
  | { type: "character-logged"; name: string; character: Character; rarity: number | null; totalCount: number }
  | { type: "character-unidentified"; tab: Tab }
  | { type: "rejected"; reason: string; rejectPath: string | null }
  | { type: "sample-saved"; path: string; count: number };

export const PIPELINE_EVENT = "pipeline-event";

export function onPipelineEvent(handler: (event: PipelineEvent) => void): Promise<UnlistenFn> {
  return listen<PipelineEvent>(PIPELINE_EVENT, (e) => handler(e.payload));
}
