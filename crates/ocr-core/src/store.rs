//! The GOOD file on disk, with exact-match dedup.

use crate::model::{Artifact, Character, GoodFile, Weapon};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("read {path}: {source}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("parse {path}: {source}")]
    Parse {
        path: String,
        #[source]
        source: serde_json::Error,
    },
    #[error("write {path}: {source}")]
    Write {
        path: String,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upsert {
    Inserted,
    /// An entry with the same key existed and was replaced (characters).
    Updated,
    Duplicate,
}

#[derive(Debug, Clone, Default)]
pub struct Store {
    file: GoodFile,
}

impl Default for GoodFile {
    fn default() -> Self {
        Self::empty()
    }
}

impl Store {
    pub fn new() -> Self {
        Self::default()
    }

    /// A missing file is an empty store. Unknown top-level fields of an
    /// existing file (a Genshin Optimizer export, say) are kept.
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        let display = path.display().to_string();
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::new()),
            Err(source) => return Err(StoreError::Read { path: display, source }),
        };
        let file = serde_json::from_str(&text).map_err(|source| StoreError::Parse { path: display, source })?;
        Ok(Self { file })
    }

    /// Exact match on every field, `location` included, is a duplicate.
    pub fn upsert(&mut self, artifact: Artifact) -> Upsert {
        if self.file.artifacts.contains(&artifact) {
            Upsert::Duplicate
        } else {
            self.file.artifacts.push(artifact);
            Upsert::Inserted
        }
    }

    /// Same rule for weapons: identical key, level, ascension, refinement,
    /// location and lock is the same weapon seen again.
    pub fn upsert_weapon(&mut self, weapon: Weapon) -> Upsert {
        if self.file.weapons.contains(&weapon) {
            Upsert::Duplicate
        } else {
            self.file.weapons.push(weapon);
            Upsert::Inserted
        }
    }

    /// One entry per character key: a re-scan replaces the old entry.
    pub fn upsert_character(&mut self, character: Character) -> Upsert {
        match self.file.characters.iter_mut().find(|c| c.key == character.key) {
            Some(existing) if *existing == character => Upsert::Duplicate,
            Some(existing) => {
                *existing = character;
                Upsert::Updated
            }
            None => {
                self.file.characters.push(character);
                Upsert::Inserted
            }
        }
    }

    /// Writes via a temp file + rename so a crash mid-write cannot truncate
    /// the user's collection.
    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let display = path.display().to_string();
        let write_err = |source| StoreError::Write { path: display.clone(), source };
        let mut file = self.file.clone();
        file.source = GoodFile::SOURCE.into();
        file.version = file.version.max(GoodFile::VERSION);
        let json = serde_json::to_string_pretty(&file).expect("GoodFile always serializes");
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(write_err)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(write_err)?;
        std::fs::rename(&tmp, path).map_err(write_err)
    }

    pub fn len(&self) -> usize {
        self.file.artifacts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.file.artifacts.is_empty()
    }

    pub fn artifacts(&self) -> &[Artifact] {
        &self.file.artifacts
    }

    pub fn weapon_count(&self) -> usize {
        self.file.weapons.len()
    }

    pub fn weapons(&self) -> &[Weapon] {
        &self.file.weapons
    }

    pub fn character_count(&self) -> usize {
        self.file.characters.len()
    }

    pub fn characters(&self) -> &[Character] {
        &self.file.characters
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Substat;
    use std::path::PathBuf;

    fn piece(location: &str) -> Artifact {
        Artifact {
            set_key: "EmblemOfSeveredFate".into(),
            slot_key: "sands".into(),
            level: 20,
            rarity: 5,
            main_stat_key: "enerRech_".into(),
            location: location.into(),
            lock: true,
            substats: vec![Substat { key: "critRate_".into(), value: 6.6, unactivated: false }],
        }
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ocr-core-store-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("out.good.json")
    }

    #[test]
    fn insert_then_duplicate() {
        let mut store = Store::new();
        assert_eq!(store.upsert(piece("Xiangling")), Upsert::Inserted);
        assert_eq!(store.upsert(piece("Xiangling")), Upsert::Duplicate);
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn characters_replace_by_key() {
        use crate::model::Talent;
        let c = |level: u8| Character { key: "Bennett".into(), level, constellation: 2, ascension: 4, talent: Talent { auto: 2, skill: 6, burst: 6 } };
        let mut store = Store::new();
        assert_eq!(store.upsert_character(c(70)), Upsert::Inserted);
        assert_eq!(store.upsert_character(c(70)), Upsert::Duplicate);
        assert_eq!(store.upsert_character(c(80)), Upsert::Updated);
        assert_eq!(store.character_count(), 1);
        assert_eq!(store.characters()[0].level, 80);
    }

    #[test]
    fn weapons_dedup_and_survive_a_save() {
        let w = Weapon { key: "SkywardHarp".into(), level: 90, ascension: 6, refinement: 1, location: "Ganyu".into(), lock: true };
        let mut store = Store::new();
        assert_eq!(store.upsert_weapon(w.clone()), Upsert::Inserted);
        assert_eq!(store.upsert_weapon(w.clone()), Upsert::Duplicate);
        let path = temp_path("weapons");
        store.save(&path).unwrap();
        let reloaded = Store::load(&path).unwrap();
        assert_eq!(reloaded.weapons(), &[w]);
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["weapons"][0]["key"], "SkywardHarp");
        assert!(json["artifacts"].as_array().unwrap().is_empty());
    }

    #[test]
    fn same_stats_different_location_are_distinct() {
        let mut store = Store::new();
        store.upsert(piece("Xiangling"));
        assert_eq!(store.upsert(piece("")), Upsert::Inserted);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn load_missing_file_is_empty() {
        let store = Store::load(Path::new("Z:/definitely/not/here.json")).unwrap();
        assert!(store.is_empty());
    }

    #[test]
    fn save_writes_good_header_and_reloads() {
        let path = temp_path("roundtrip");
        let mut store = Store::new();
        store.upsert(piece("Xiangling"));
        store.save(&path).unwrap();

        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["format"], "GOOD");
        assert_eq!(json["version"], 3);
        assert_eq!(json["source"], "OpenCollectionReader");

        let reloaded = Store::load(&path).unwrap();
        assert_eq!(reloaded.artifacts(), store.artifacts());
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[test]
    fn extra_fields_survive_load_save() {
        let path = temp_path("extra");
        std::fs::write(
            &path,
            r#"{"format":"GOOD","version":2,"source":"Genshin Optimizer",
                "materials":{"MoraKey":5},"artifacts":[]}"#,
        )
        .unwrap();
        let mut store = Store::load(&path).unwrap();
        store.upsert(piece("Xiangling"));
        store.save(&path).unwrap();
        let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(json["materials"]["MoraKey"], 5);
        assert_eq!(json["artifacts"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn load_rejects_bad_json() {
        let path = temp_path("bad");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(matches!(Store::load(&path), Err(StoreError::Parse { .. })));
    }
}
