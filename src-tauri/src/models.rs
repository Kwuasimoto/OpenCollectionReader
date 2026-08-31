//! Installing line models on demand.
//!
//! Models are not compiled into the app: with a profile per game, bundling
//! would ship every game's weights to every user. The app instead fetches a
//! catalogue, downloads only what the user asks for into its data directory,
//! and verifies each file against the SHA-256 the catalogue publishes.

use futures_util::StreamExt;
use ocr_core::GENSHIN;
use ocr_core::profile::{GameProfile, ModelSpec};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use tauri::{AppHandle, Emitter, State};
use tokio::io::AsyncWriteExt;

/// Every game the build knows how to read. A model is only useful next to
/// the profile that describes its regions, so the catalogue is filtered to
/// these ids.
const PROFILES: &[&GameProfile] = &[&GENSHIN];

/// Where the catalogue lives. Pinned to the default branch rather than a
/// tag so a retrained model can be published without an app release.
const CATALOGUE_URL: &str =
    "https://raw.githubusercontent.com/Kwuasimoto/OpenCollectionReader-data/main/catalogue.json";

/// Progress while a model downloads.
pub const PROGRESS_EVENT: &str = "model-progress";

#[derive(Debug, Clone, Deserialize)]
struct Catalogue {
    models: Vec<CatalogueEntry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogueEntry {
    id: String,
    name: String,
    revision: u32,
    /// Base URL the files hang off; joined with each file name.
    url: String,
    files: Vec<CatalogueFile>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CatalogueFile {
    file: String,
    bytes: u64,
    sha256: String,
}

/// One row of the Models tab.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub id: String,
    pub name: String,
    /// Revision on offer; the built-in one when the catalogue is unreachable.
    pub revision: u32,
    pub bytes: u64,
    pub installed: bool,
    /// Installed, but a newer revision is on offer.
    pub update_available: bool,
    /// Set when the catalogue could not be fetched, so the UI can say why
    /// installing is unavailable rather than showing an empty list.
    pub offline_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    file: String,
    received: u64,
    total: u64,
}

fn spec_of(id: &str) -> Option<&'static ModelSpec> {
    PROFILES.iter().find(|p| p.model.id == id).map(|p| &p.model)
}

fn profile_of(id: &str) -> Option<&'static GameProfile> {
    PROFILES.iter().copied().find(|p| p.model.id == id)
}

async fn fetch_catalogue() -> Result<Catalogue, String> {
    let text = reqwest::get(CATALOGUE_URL)
        .await
        .map_err(|e| format!("could not reach the model catalogue: {e}"))?
        .error_for_status()
        .map_err(|e| format!("model catalogue returned {e}"))?
        .text()
        .await
        .map_err(|e| format!("could not read the model catalogue: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("model catalogue is malformed: {e}"))
}

/// What the Models tab shows: every game this build can read, whether its
/// model is installed, and what the catalogue offers. Works offline — the
/// built-in revision is reported with the reason installing is unavailable.
#[tauri::command]
pub async fn models_status(app: AppHandle) -> Result<Vec<ModelStatus>, String> {
    let dir = crate::pipeline::models_path(&app)?;
    let catalogue = fetch_catalogue().await;
    let offline_reason = catalogue.as_ref().err().cloned();
    let entries = catalogue.map(|c| c.models).unwrap_or_default();

    Ok(PROFILES
        .iter()
        .map(|profile| {
            let spec = &profile.model;
            let installed = spec.is_installed(&dir);
            let offered = entries.iter().find(|e| e.id == spec.id);
            ModelStatus {
                id: spec.id.to_string(),
                name: offered.map_or_else(|| profile.name.to_string(), |e| e.name.clone()),
                revision: offered.map_or(spec.revision, |e| e.revision),
                bytes: offered.map_or(spec.bytes, |e| e.files.iter().map(|f| f.bytes).sum()),
                update_available: installed && offered.is_some_and(|e| e.revision > spec.revision),
                installed,
                offline_reason: offline_reason.clone(),
            }
        })
        .collect())
}

/// Streams one file to `dir`, hashing as it goes, and only moves it into
/// place once the digest matches. A failed download leaves no partial file.
async fn install_file(
    app: &AppHandle,
    id: &str,
    base_url: &str,
    entry: &CatalogueFile,
    dir: &Path,
) -> Result<(), String> {
    let url = format!("{}{}", base_url.trim_end_matches('/'), format!("/{}", entry.file));
    let response = reqwest::get(&url)
        .await
        .map_err(|e| format!("download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("download failed: {e}"))?;
    let total = response.content_length().unwrap_or(entry.bytes);

    let part = dir.join(format!("{}.part", entry.file));
    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| format!("could not write {}: {e}", part.display()))?;
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    let mut stream = response.bytes_stream();

    let outcome = async {
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("download interrupted: {e}"))?;
            hasher.update(&chunk);
            received += chunk.len() as u64;
            file.write_all(&chunk).await.map_err(|e| format!("could not write {}: {e}", part.display()))?;
            let _ = app.emit(
                PROGRESS_EVENT,
                Progress { id: id.to_string(), file: entry.file.clone(), received, total },
            );
        }
        file.flush().await.map_err(|e| e.to_string())?;
        let digest = format!("{:x}", hasher.finalize());
        if digest != entry.sha256 {
            return Err(format!(
                "{} is corrupt: expected sha256 {}, got {digest}",
                entry.file, entry.sha256
            ));
        }
        Ok(())
    }
    .await;

    drop(file);
    match outcome {
        Ok(()) => tokio::fs::rename(&part, dir.join(&entry.file))
            .await
            .map_err(|e| format!("could not install {}: {e}", entry.file)),
        Err(e) => {
            let _ = tokio::fs::remove_file(&part).await;
            Err(e)
        }
    }
}

/// Downloads and verifies every file of one model.
#[tauri::command]
pub async fn model_install(app: AppHandle, review: State<'_, crate::review::ReviewState>, id: String) -> Result<(), String> {
    let dir = crate::pipeline::models_path(&app)?;
    spec_of(&id).ok_or_else(|| format!("this build has no profile for {id:?}"))?;
    let entry = fetch_catalogue()
        .await?
        .models
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("the catalogue does not offer {id:?}"))?;

    log::info!("installing model {id} revision {}", entry.revision);
    for file in &entry.files {
        install_file(&app, &id, &entry.url, file, &dir).await?;
    }
    // A cached recognizer would still hold the previous weights.
    review.reset();
    log::info!("installed model {id} into {}", dir.display());
    Ok(())
}

/// Games the installer's selection page asked for. The marker file is
/// consumed on read, so the answer — and the auto-install it triggers —
/// happens once per install.
#[tauri::command]
pub fn preselected_games(app: AppHandle) -> Result<Vec<String>, String> {
    use tauri::Manager;
    #[derive(Deserialize)]
    struct Preselect {
        games: Vec<String>,
    }
    let path = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("preselect.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let _ = std::fs::remove_file(&path);
    let parsed: Preselect = serde_json::from_str(&text)
        .map_err(|e| format!("preselect.json is malformed: {e}"))?;
    // Only games this build actually has a profile for.
    Ok(parsed
        .games
        .into_iter()
        .filter(|id| spec_of(id).is_some())
        .collect())
}

/// Deletes an installed model's files.
#[tauri::command]
pub fn model_remove(app: AppHandle, review: State<'_, crate::review::ReviewState>, id: String) -> Result<(), String> {
    let dir = crate::pipeline::models_path(&app)?;
    let profile = profile_of(&id).ok_or_else(|| format!("this build has no profile for {id:?}"))?;
    for path in [profile.model.onnx_path(&dir), profile.model.charset_path(&dir)] {
        if path.exists() {
            std::fs::remove_file(&path).map_err(|e| format!("could not remove {}: {e}", path.display()))?;
        }
    }
    review.reset();
    log::info!("removed model {id}");
    Ok(())
}
