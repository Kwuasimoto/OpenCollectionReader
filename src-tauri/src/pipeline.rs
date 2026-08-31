//! Bridges `ocr_core::pipeline` into Tauri: managed state for the handle,
//! commands to drive it, and one event channel for everything it reports.

use ocr_core::pipeline::{self, Config, Event, Handle};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

/// Every core [`Event`] is emitted on this channel, serialized as-is.
pub const EVENT: &str = "pipeline-event";

#[derive(Default)]
pub struct PipelineState(Mutex<Option<Handle>>);

fn lock(state: &PipelineState) -> MutexGuard<'_, Option<Handle>> {
    state.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A writable subdirectory of the app's data dir, created on demand.
/// Shared with the review and models commands.
pub(crate) fn data_subdir(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join(name);
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    Ok(dir)
}

fn rejects_path(app: &AppHandle) -> Result<PathBuf, String> {
    data_subdir(app, "rejects")
}

pub(crate) fn samples_path(app: &AppHandle) -> Result<PathBuf, String> {
    data_subdir(app, "samples")
}

/// Where installed line models live. Models are downloaded here rather
/// than shipped in the binary, so a user only stores the games they scan.
pub(crate) fn models_path(app: &AppHandle) -> Result<PathBuf, String> {
    data_subdir(app, "models")
}

/// Starts watching. Returns how many artifacts the output file already holds.
#[tauri::command]
pub fn pipeline_start(
    app: AppHandle,
    state: State<'_, PipelineState>,
    output: String,
    input: Option<String>,
    record_samples: bool,
) -> Result<usize, String> {
    let mut slot = lock(&state);
    if slot.is_some() {
        return Err("pipeline is already running".into());
    }
    let cfg = Config {
        output: PathBuf::from(output),
        input: input.map(PathBuf::from),
        rejects_dir: rejects_path(&app)?,
        samples_dir: if record_samples { Some(samples_path(&app)?) } else { None },
        models_dir: models_path(&app)?,
    };
    log::info!("starting pipeline, output {}", cfg.output.display());
    let emitter = app.clone();
    let handle = pipeline::start(&ocr_core::GENSHIN, cfg, move |event: Event| {
        if let Err(e) = emitter.emit(EVENT, &event) {
            log::error!("emit failed: {e}");
        }
    })
    .map_err(|e| e.to_string())?;
    let total = handle.initial_count();
    *slot = Some(handle);
    Ok(total)
}

#[tauri::command]
pub fn pipeline_stop(state: State<'_, PipelineState>) -> Result<(), String> {
    let handle = lock(&state).take().ok_or("pipeline is not running")?;
    handle.stop();
    log::info!("pipeline stopped");
    Ok(())
}

#[tauri::command]
pub fn pipeline_running(state: State<'_, PipelineState>) -> bool {
    lock(&state).is_some()
}

#[tauri::command]
pub fn default_output_path(app: AppHandle) -> Result<String, String> {
    let docs = app.path().document_dir().map_err(|e| e.to_string())?;
    Ok(docs.join("OpenCollectionReader").join("artifacts.good.json").display().to_string())
}

#[tauri::command]
pub fn rejects_dir(app: AppHandle) -> Result<String, String> {
    Ok(rejects_path(&app)?.display().to_string())
}

#[tauri::command]
pub fn samples_dir(app: AppHandle) -> Result<String, String> {
    Ok(samples_path(&app)?.display().to_string())
}
