//! The Collection tab: what the GOOD file holds right now.

use ocr_core::GENSHIN;
use ocr_core::model::{Artifact, Character, Weapon};
use ocr_core::store::Store;
use serde::Serialize;

/// A GOOD weapon plus the rarity the format itself doesn't carry.
#[derive(Serialize)]
struct RatedWeapon {
    #[serde(flatten)]
    weapon: Weapon,
    rarity: Option<u8>,
}

#[derive(Serialize)]
struct RatedCharacter {
    #[serde(flatten)]
    character: Character,
    rarity: Option<u8>,
}

#[derive(Serialize)]
pub struct Collection {
    artifacts: Vec<Artifact>,
    weapons: Vec<RatedWeapon>,
    characters: Vec<RatedCharacter>,
}

/// Reads the GOOD file at `path`; a missing file is an empty collection.
#[tauri::command]
pub fn collection_load(path: String) -> Result<Collection, String> {
    let store = Store::load(std::path::Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(Collection {
        artifacts: store.artifacts().to_vec(),
        weapons: store
            .weapons()
            .iter()
            .map(|w| RatedWeapon { rarity: (GENSHIN.weapon_rarity)(&w.key), weapon: w.clone() })
            .collect(),
        characters: store
            .characters()
            .iter()
            .map(|c| RatedCharacter { rarity: (GENSHIN.character_rarity)(&c.key), character: c.clone() })
            .collect(),
    })
}
