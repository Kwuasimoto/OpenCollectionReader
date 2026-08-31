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
export const pipelineStart = (output: string, recordSamples: boolean, input?: string) =>
  call<number>("pipeline_start", { output, input: input ?? null, recordSamples });
export const pipelineStop = () => call<void>("pipeline_stop");
export const pipelineRunning = () => call<boolean>("pipeline_running");
export const defaultOutputPath = () => call<string>("default_output_path");
export const rejectsDir = () => call<string>("rejects_dir");
export const samplesDir = () => call<string>("samples_dir");

// Review tab
export type SampleSummary = { id: string; labeled: boolean; negative: boolean };
export type Kind = "artifact" | "weapon" | "character";
export type Tab = "attributes" | "constellation" | "talents";
/** GOOD character entry, as `ocr_core::model::Character` serializes. */
export type Character = {
  key: string;
  level: number;
  constellation: number;
  ascension: number;
  talent: { auto: number; skill: number; burst: number };
  /** From the rarity table, not the GOOD entry (collection/events only). */
  rarity?: number | null;
};
export type Rect = { x: number; y: number; w: number; h: number };
export type CharacterText = { name: string; level: string; talents: [string, string, string]; talentBoxes: [Rect, Rect, Rect] };
export type Reading = {
  /** Known on the Attributes tab only. */
  who: { key: string; display: string; element: string } | null;
  data:
    | { tab: "attributes"; level: number; ascension: number }
    | { tab: "constellation"; count: number }
    | { tab: "talents"; auto: number; skill: number; burst: number; boosted: [boolean, boolean, boolean] };
};
/** GOOD weapon entry, as `ocr_core::model::Weapon` serializes. */
export type Weapon = { key: string; level: number; ascension: number; refinement: number; location: string; lock: boolean; rarity?: number | null };
export type Label = {
  id: string;
  kind: Kind;
  name: string;
  mainValue?: string;
  artifact: import("./events").Artifact | null;
  weapon?: Weapon | null;
  rarity?: number;
  baseAtk?: string;
  secondaryLabel?: string;
  secondaryValue?: string;
  tab?: Tab | null;
  characterKey?: string;
  element?: string;
  levelShown?: string;
  constellation?: number | null;
  talentsShown?: [string, string, string];
  boosted?: [boolean, boolean, boolean];
  /** Where the three level lines were read from, [x, y, w, h] each. */
  talentBoxes?: number[][];
  negative: boolean;
};
export type WeaponText = {
  name: string;
  kind: string;
  secondaryLabel: string;
  secondaryValue: string;
  baseAtk: string;
  level: string;
  refinement: string;
  equipped: string;
};
export type PanelText = {
  name: string;
  slot: string;
  mainLabel: string;
  mainValue: string;
  level: string;
  rows: string[];
  equipped: string;
  confidence: { name: number; slot: number; mainLabel: number; mainValue: number; level: number; rows: number[]; equipped: number };
};
export type SampleDraft = {
  id: string;
  image: string;
  kind: Kind | null;
  rarity: number;
  tab: Tab | null;
  characterText: CharacterText | null;
  reading: Reading | null;
  /** Ring count of the six nodes, whatever tab is open. */
  constellation: number | null;
  /** Element from the badge colour. */
  element: string | null;
  /** Column name snapped to a key, or Traveler<Element>; Attributes only. */
  identity: { key: string; display: string; element: string } | null;
  text: PanelText;
  artifact: import("./events").Artifact | null;
  weaponText: WeaponText | null;
  weapon: Weapon | null;
  /** Best-effort pieces when the weapon parser refused. */
  weaponGuess: Weapon | null;
  error: string | null;
  label: Label | null;
};
export type Vocab = {
  sets: string[];
  characters: string[];
  slots: [string, string][];
  stats: [string, string][];
  /** [type key, weapon key] */
  weapons: [string, string][];
  weaponTypes: [string, string][];
  elements: string[];
};
// Models tab
export type ModelStatus = {
  id: string;
  name: string;
  revision: number;
  bytes: number;
  installed: boolean;
  updateAvailable: boolean;
  /** Set when the catalogue could not be fetched. */
  offlineReason: string | null;
};
export const modelsStatus = () => call<ModelStatus[]>("models_status");
export const modelInstall = (id: string) => call<null>("model_install", { id });
export const modelRemove = (id: string) => call<null>("model_remove", { id });
/** Games the installer's selection page chose; consumed on first read. */
export const preselectedGames = () => call<string[]>("preselected_games");

// Collection tab
export type Collection = {
  artifacts: import("./events").Artifact[];
  weapons: Weapon[];
  characters: Character[];
};
export const collectionLoad = (path: string) => call<Collection>("collection_load", { path });

export const samplesList = () => call<SampleSummary[]>("samples_list");
export const sampleDraft = (id: string) => call<SampleDraft>("sample_draft", { id });
export const sampleLabelSave = (label: Label) => call<number>("sample_label_save", { label });
export const sampleDelete = (id: string) => call<null>("sample_delete", { id });
export const reviewVocab = () => call<Vocab>("review_vocab");
