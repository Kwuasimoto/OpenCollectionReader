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

/// A GOOD file. Unknown top-level fields (`characters`, `weapons`, …) are kept
/// in `extra` so an export from Genshin Optimizer survives a load/save cycle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoodFile {
    pub format: String,
    pub version: u32,
    pub source: String,
    #[serde(default)]
    pub artifacts: Vec<Artifact>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl GoodFile {
    pub const SOURCE: &'static str = "OpenCollectionReader";

    pub fn empty() -> Self {
        Self {
            format: "GOOD".into(),
            version: 2,
            source: Self::SOURCE.into(),
            artifacts: Vec::new(),
            extra: serde_json::Map::new(),
        }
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
    fn good_file_round_trips_unknown_fields() {
        let input = json!({
            "format": "GOOD",
            "version": 2,
            "source": "Genshin Optimizer",
            "characters": [{ "key": "Xiangling", "level": 90 }],
            "artifacts": []
        });
        let file: GoodFile = serde_json::from_value(input.clone()).unwrap();
        assert_eq!(file.extra["characters"], input["characters"]);
        let out = serde_json::to_value(&file).unwrap();
        assert_eq!(out["characters"], input["characters"]);
        assert_eq!(out["source"], "Genshin Optimizer");
    }
}
