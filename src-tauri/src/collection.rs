//! The Collection tab: what the GOOD file holds right now.

use ocr_core::model::{Artifact, Character, Weapon};
use ocr_core::store::Store;
use serde::Serialize;

#[derive(Serialize)]
pub struct Collection {
    artifacts: Vec<Artifact>,
    weapons: Vec<Weapon>,
    characters: Vec<Character>,
}

/// Reads the GOOD file at `path`; a missing file is an empty collection.
#[tauri::command]
pub fn collection_load(path: String) -> Result<Collection, String> {
    let store = Store::load(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(Collection {
        artifacts: store.artifacts().to_vec(),
        weapons: store.weapons().to_vec(),
        characters: store.characters().to_vec(),
    })
}
