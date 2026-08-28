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
export type Label = {
  id: string;
  name: string;
  mainValue: string;
  artifact: import("./events").Artifact | null;
  negative: boolean;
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
  text: PanelText;
  artifact: import("./events").Artifact | null;
  error: string | null;
  label: Label | null;
};
export type Vocab = { sets: string[]; characters: string[]; slots: [string, string][]; stats: [string, string][] };
export const samplesList = () => call<SampleSummary[]>("samples_list");
export const sampleDraft = (id: string) => call<SampleDraft>("sample_draft", { id });
export const sampleLabelSave = (label: Label) => call<number>("sample_label_save", { label });
export const reviewVocab = () => call<Vocab>("review_vocab");
