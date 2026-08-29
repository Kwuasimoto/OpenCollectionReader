//! GOOD (Genshin Open Object Description) shapes, as Genshin Optimizer
//! imports them. Field names are GOOD's, so serde renames are explicit.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Substat {
    pub key: String,
    pub value: f64,
    /// Shown greyed with "(unactivated)" in game; omitted from JSON when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unactivated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artifact {
    #[serde(rename = "setKey")]
    pub set_key: String,
    #[serde(rename = "slotKey")]
    pub slot_key: String,
    pub level: u8,
    pub rarity: u8,
    #[serde(rename = "mainStatKey")]
    pub main_stat_key: String,
    /// Character key, or `""` when unequipped.
    pub location: String,
    pub lock: bool,
    pub substats: Vec<Substat>,
}

/// GOOD weapon entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weapon {
    pub key: String,
    /// 1–90.
    pub level: u8,
    /// 0–6, from the level cap on the badge.
    pub ascension: u8,
    /// 1–5.
    pub refinement: u8,
    /// Character key, or `""` when unequipped.
    pub location: String,
    pub lock: bool,
}

/// GOOD talent levels, without constellation boosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Talent {
    pub auto: u8,
    pub skill: u8,
    pub burst: u8,
}

/// GOOD character entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Character {
    pub key: String,
    /// 1–90.
    pub level: u8,
    /// 0–6.
    pub constellation: u8,
    /// 0–6, from the level cap.
    pub ascension: u8,
    pub talent: Talent,
}

/// A GOOD file. Unknown top-level fields (`characters`, `weapons`, …) are kept
/// in `extra` so an export from Genshin Optimizer survives a load/save cycle.
/// Artifacts cross the file boundary in GOOD v3 shape (see [`wire`]).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoodFile {
    pub format: String,
    pub version: u32,
    pub source: String,
    #[serde(default, with = "wire")]
    pub artifacts: Vec<Artifact>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weapons: Vec<Weapon>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<Character>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl GoodFile {
    pub const SOURCE: &'static str = "OpenCollectionReader";
    /// The GOOD version we write: v3 introduced `unactivatedSubstats`.
    pub const VERSION: u32 = 3;

    pub fn empty() -> Self {
        Self {
            format: "GOOD".into(),
            version: Self::VERSION,
            source: Self::SOURCE.into(),
            artifacts: Vec::new(),
            weapons: Vec::new(),
            characters: Vec::new(),
            extra: serde_json::Map::new(),
        }
    }
}

/// GOOD v3 keeps unactivated substats in a separate `unactivatedSubstats`
/// array; internally (parser, labels, UI events) they stay inline with a
/// flag. This module converts at the file boundary and also reads the
/// older inline-flag files this app wrote before v3.
mod wire {
    use super::{Artifact, Substat};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct WireSubstat {
        key: String,
        value: f64,
        #[serde(default, skip_serializing)]
        unactivated: bool,
    }

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct WireArtifact {
        set_key: String,
        slot_key: String,
        level: u8,
        rarity: u8,
        main_stat_key: String,
        location: String,
        lock: bool,
        substats: Vec<WireSubstat>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unactivated_substats: Vec<WireSubstat>,
    }

    fn to_wire(s: &Substat) -> WireSubstat {
        WireSubstat { key: s.key.clone(), value: s.value, unactivated: s.unactivated }
    }

    fn from_wire(s: WireSubstat, unactivated: bool) -> Substat {
        Substat { key: s.key, value: s.value, unactivated: unactivated || s.unactivated }
    }

    impl From<&Artifact> for WireArtifact {
        fn from(a: &Artifact) -> Self {
            let (inactive, active): (Vec<_>, Vec<_>) = a.substats.iter().partition(|s| s.unactivated);
            WireArtifact {
                set_key: a.set_key.clone(),
                slot_key: a.slot_key.clone(),
                level: a.level,
                rarity: a.rarity,
                main_stat_key: a.main_stat_key.clone(),
                location: a.location.clone(),
                lock: a.lock,
                substats: active.into_iter().map(to_wire).collect(),
                unactivated_substats: inactive.into_iter().map(to_wire).collect(),
            }
        }
    }

    impl From<WireArtifact> for Artifact {
        fn from(w: WireArtifact) -> Self {
            let mut substats: Vec<Substat> = w.substats.into_iter().map(|s| from_wire(s, false)).collect();
            substats.extend(w.unactivated_substats.into_iter().map(|s| from_wire(s, true)));
            Artifact {
                set_key: w.set_key,
                slot_key: w.slot_key,
                level: w.level,
                rarity: w.rarity,
                main_stat_key: w.main_stat_key,
                location: w.location,
                lock: w.lock,
                substats,
            }
        }
    }

    pub fn serialize<S: Serializer>(artifacts: &[Artifact], s: S) -> Result<S::Ok, S::Error> {
        artifacts.iter().map(WireArtifact::from).collect::<Vec<_>>().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Artifact>, D::Error> {
        Ok(Vec::<WireArtifact>::deserialize(d)?.into_iter().map(Artifact::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn storm_cage() -> Artifact {
        Artifact {
            set_key: "EmblemOfSeveredFate".into(),
            slot_key: "sands".into(),
            level: 20,
            rarity: 5,
            main_stat_key: "enerRech_".into(),
            location: "Xiangling".into(),
            lock: true,
            substats: vec![
                Substat { key: "critRate_".into(), value: 6.6, unactivated: false },
                Substat { key: "hp_".into(), value: 4.1, unactivated: false },
                Substat { key: "atk".into(), value: 49.0, unactivated: false },
                Substat { key: "critDMG_".into(), value: 14.0, unactivated: false },
            ],
        }
    }

    #[test]
    fn artifact_serializes_to_good_field_names() {
        let v = serde_json::to_value(storm_cage()).unwrap();
        assert_eq!(
            v,
            json!({
                "setKey": "EmblemOfSeveredFate",
                "slotKey": "sands",
                "level": 20,
                "rarity": 5,
                "mainStatKey": "enerRech_",
                "location": "Xiangling",
                "lock": true,
                "substats": [
                    { "key": "critRate_", "value": 6.6 },
                    { "key": "hp_", "value": 4.1 },
                    { "key": "atk", "value": 49.0 },
                    { "key": "critDMG_", "value": 14.0 }
                ]
            })
        );
    }

    #[test]
    fn good_file_writes_v3_unactivated_substats_and_reads_both_shapes() {
        let mut piece = storm_cage();
        piece.level = 0;
        piece.substats.truncate(3);
        piece.substats.push(Substat { key: "critDMG_".into(), value: 7.0, unactivated: true });
        let mut file = GoodFile::empty();
        file.artifacts.push(piece.clone());

        let v = serde_json::to_value(&file).unwrap();
        assert_eq!(v["version"], 3);
        assert_eq!(v["artifacts"][0]["substats"].as_array().unwrap().len(), 3);
        assert_eq!(v["artifacts"][0]["unactivatedSubstats"], json!([{ "key": "critDMG_", "value": 7.0 }]));
        assert!(v["artifacts"][0]["substats"][0].get("unactivated").is_none());

        let back: GoodFile = serde_json::from_value(v).unwrap();
        assert_eq!(back.artifacts, vec![piece.clone()]);

        // Files written before v3 carried the flag inline.
        let legacy = json!({
            "format": "GOOD", "version": 2, "source": "OpenCollectionReader",
            "artifacts": [{
                "setKey": "EmblemOfSeveredFate", "slotKey": "sands", "level": 0, "rarity": 5,
                "mainStatKey": "enerRech_", "location": "Xiangling", "lock": true,
                "substats": [
                    { "key": "critRate_", "value": 6.6 }, { "key": "hp_", "value": 4.1 },
                    { "key": "atk", "value": 49.0 }, { "key": "critDMG_", "value": 7.0, "unactivated": true }
                ]
            }]
        });
        let back: GoodFile = serde_json::from_value(legacy).unwrap();
        assert_eq!(back.artifacts, vec![piece]);
    }

    #[test]
    fn good_file_round_trips_unknown_fields() {
        let input = json!({
            "format": "GOOD",
            "version": 2,
            "source": "Genshin Optimizer",
            "materials": { "MoraKey": 5 },
            "artifacts": []
        });
        let file: GoodFile = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(file.extra["materials"], input["materials"]);
        let out = serde_json::to_value(&file).unwrap();
        assert_eq!(out["materials"], input["materials"]);
        assert_eq!(out["source"], "Genshin Optimizer");
    }
}
