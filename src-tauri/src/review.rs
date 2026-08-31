//! Labeling support for the Review tab: list recorded panels, draft a label
//! with the current model, save corrections. Labels go to `labels.jsonl`
//! next to the samples, in the same shape as `fixtures/samples/labels.jsonl`
//! so `scripts/adopt-samples.py` can move them into the training corpus.
//! One flat folder holds every kind of panel; each label says which.

use base64::Engine;
use ocr_core::model::{Artifact, Weapon};
use ocr_core::ocr::{
    CharacterText, PanelText, TextRecognizer, WeaponText, build_recognizer, read_character_screen, read_panel,
    read_weapon_panel,
};
use ocr_core::profile::{Reading, Tab};
use ocr_core::{GENSHIN, Kind, character, parse, vocab, weapon};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, State};

#[derive(Default)]
pub struct ReviewState(Mutex<Option<Box<dyn TextRecognizer + Send + Sync>>>);

impl ReviewState {
    /// Drops any cached recognizer, so the next draft rebuilds it. Called
    /// when a model is installed or removed.
    pub fn reset(&self) {
        *self.0.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }
}

fn recognizer<'a>(
    state: &'a ReviewState,
    app: &AppHandle,
) -> Result<MutexGuard<'a, Option<Box<dyn TextRecognizer + Send + Sync>>>, String> {
    let mut slot = state.0.lock().unwrap_or_else(|p| p.into_inner());
    if slot.is_none() {
        let models = crate::pipeline::models_path(app)?;
        *slot = Some(build_recognizer(&GENSHIN, &models).map_err(|e| e.to_string())?);
    }
    Ok(slot)
}

fn samples_dir(app: &AppHandle) -> Result<PathBuf, String> {
    crate::pipeline::samples_path(app)
}

/// One line of `labels.jsonl`. `negative` marks a panel that is neither an
/// artifact nor a weapon (gadget, map card); those carry no item.
/// The shown-text fields (`main_value`, `base_atk`, …) are what the panel
/// displays, kept so training lines can be cut without re-reading.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    pub id: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub main_value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<Artifact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weapon: Option<Weapon>,
    /// Stars on the panel; weapons need it to know whether a refinement
    /// line exists (3★ and up).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rarity: u8,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_atk: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub secondary_label: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub secondary_value: String,
    /// Character screens: which tab, who (key + element from the badge),
    /// and the shown strings per tab. `name` is the column name on the
    /// Attributes tab (the other tabs show none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<Tab>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub character_key: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub element: String,
    /// `70 / 70` as the Attributes tab shows it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub level_shown: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constellation: Option<u8>,
    /// The three `Lv. N` numbers as shown (boost included) and which were cyan.
    #[serde(default, skip_serializing_if = "all_empty")]
    pub talents_shown: [String; 3],
    #[serde(default, skip_serializing_if = "none_true")]
    pub boosted: [bool; 3],
    /// Where the three level lines were read from, `[x, y, w, h]` each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub talent_boxes: Vec<[u32; 4]>,
    #[serde(default)]
    pub negative: bool,
}

fn all_empty(v: &[String; 3]) -> bool {
    v.iter().all(String::is_empty)
}

fn none_true(v: &[bool; 3]) -> bool {
    !v.iter().any(|b| *b)
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

fn read_labels(dir: &Path) -> Vec<Label> {
    std::fs::read_to_string(dir.join("labels.jsonl"))
        .map(|text| text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect())
        .unwrap_or_default()
}

fn write_labels(dir: &Path, labels: &[Label]) -> Result<(), String> {
    let mut out = String::new();
    for l in labels {
        out.push_str(&serde_json::to_string(l).map_err(|e| e.to_string())?);
        out.push('\n');
    }
    std::fs::write(dir.join("labels.jsonl"), out).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleSummary {
    pub id: String,
    pub labeled: bool,
    pub negative: bool,
}

#[tauri::command]
pub fn samples_list(app: AppHandle) -> Result<Vec<SampleSummary>, String> {
    let dir = samples_dir(&app)?;
    let labels = read_labels(&dir);
    let mut ids: Vec<String> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .collect();
    ids.sort();
    Ok(ids
        .into_iter()
        .map(|id| {
            let label = labels.iter().find(|l| l.id == id);
            SampleSummary { labeled: label.is_some(), negative: label.is_some_and(|l| l.negative), id }
        })
        .collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleDraft {
    pub id: String,
    /// `data:image/png;base64,...` so the webview needs no file access.
    pub image: String,
    /// What the second header line says the panel is; `None` = unknown.
    /// Composites are `Kind::Character` by their size.
    pub kind: Option<Kind>,
    pub rarity: u8,
    /// Character screens only: the tab the glow says is open, the model's
    /// reading of every region (so the reviewer can pick another tab), the
    /// parsed result for the detected tab, and the ring count regardless.
    pub tab: Option<Tab>,
    pub character_text: Option<CharacterText>,
    pub reading: Option<Reading>,
    pub constellation: Option<u8>,
    /// Element from the badge colour.
    pub element: Option<String>,
    /// The column name snapped to a character key (or `Traveler<Element>`),
    /// independent of whether the level parsed.
    pub identity: Option<ocr_core::profile::Identity>,
    /// What the model read with the artifact regions (Bag panels; empty
    /// for character screens; its `slot` decides the kind).
    pub text: PanelText,
    pub artifact: Option<Artifact>,
    /// Weapon-region reading and parse, when the panel is a weapon.
    pub weapon_text: Option<WeaponText>,
    pub weapon: Option<Weapon>,
    /// When the weapon parser refused: whatever pieces still read cleanly
    /// (name → key, lock, equipped, level if the badge parsed), so the form
    /// starts close instead of blank.
    pub weapon_guess: Option<Weapon>,
    /// Why the parser refused, if it did.
    pub error: Option<String>,
    /// An existing label, if this panel was reviewed before.
    pub label: Option<Label>,
}

#[tauri::command]
pub fn sample_draft(app: AppHandle, state: State<'_, ReviewState>, id: String) -> Result<SampleDraft, String> {
    let dir = samples_dir(&app)?;
    let path = dir.join(format!("{id}.png"));
    let bytes = std::fs::read(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let panel = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
    let guard = recognizer(&state, &app)?;
    let rec = guard.as_ref().expect("recognizer built above");
    let label = read_labels(&dir).into_iter().find(|l| l.id == id);
    let image = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes));
    if GENSHIN.character.is_composite(&panel) {
        let tab = GENSHIN.character.active_tab(&panel);
        // Read the Attributes and Talents regions both, whatever tab is
        // open: the reviewer may decide the glow was misjudged.
        let mut ct = read_character_screen(rec.as_ref(), &GENSHIN, Tab::Attributes, &panel).map_err(|e| e.to_string())?;
        let talents = read_character_screen(rec.as_ref(), &GENSHIN, Tab::Talents, &panel).map_err(|e| e.to_string())?;
        ct.talents = talents.talents;
        ct.confidence.talents = talents.confidence.talents;
        let (reading, error) = match tab {
            Some(tab) => match (GENSHIN.read_character)(&GENSHIN.character, tab, &ct, &panel) {
                Ok(r) => (Some(r), None),
                Err(e) => (None, Some(e.to_string())),
            },
            None => (None, Some("no data tab is open on this screen".to_string())),
        };
        let constellation = Some(character::count_constellations(&GENSHIN.character, &panel));
        let element = GENSHIN.character.element(&panel).map(str::to_string);
        let identity = (tab == Some(Tab::Attributes)).then(|| character::identify(&GENSHIN.character, &ct.name, &panel).ok()).flatten();
        return Ok(SampleDraft {
            id,
            image,
            kind: Some(Kind::Character),
            rarity: 0,
            tab,
            character_text: Some(ct),
            reading,
            constellation,
            element,
            identity,
            text: empty_panel_text(),
            artifact: None,
            weapon_text: None,
            weapon: None,
            weapon_guess: None,
            error,
            label,
        });
    }
    let text = read_panel(rec.as_ref(), &GENSHIN, &panel).map_err(|e| e.to_string())?;
    let kind = (GENSHIN.kind_of)(&text.slot);
    let rarity = parse::rarity_from_stars(&GENSHIN.regions, &panel);
    let (artifact, weapon_text, weapon, weapon_guess, error) = match kind {
        Some(Kind::Weapon) => {
            let wt = read_weapon_panel(rec.as_ref(), &GENSHIN, &panel).map_err(|e| e.to_string())?;
            match (GENSHIN.parse_weapon)(&GENSHIN.regions, &GENSHIN.weapon_regions, &wt, &panel) {
                Ok(w) => (None, Some(wt), Some(w), None, None),
                Err(e) => {
                    let guess = weapon_guess(&wt, &panel);
                    (None, Some(wt), None, Some(guess), Some(e.to_string()))
                }
            }
        }
        _ => match (GENSHIN.parse)(&GENSHIN.regions, &text, &panel) {
            Ok(a) => (Some(a), None, None, None, None),
            Err(e) => (None, None, None, None, Some(e.to_string())),
        },
    };
    Ok(SampleDraft {
        id,
        image,
        kind,
        rarity,
        tab: None,
        character_text: None,
        reading: None,
        constellation: None,
        element: None,
        identity: None,
        text,
        artifact,
        weapon_text,
        weapon,
        weapon_guess,
        error,
        label,
    })
}

fn empty_panel_text() -> PanelText {
    PanelText {
        name: String::new(),
        slot: String::new(),
        main_label: String::new(),
        main_value: String::new(),
        level: String::new(),
        rows: Vec::new(),
        equipped: String::new(),
        confidence: ocr_core::ocr::Confidence {
            name: 1.0,
            slot: 1.0,
            main_label: 1.0,
            main_value: 1.0,
            level: 1.0,
            rows: Vec::new(),
            equipped: 1.0,
        },
    }
}

fn weapon_guess(wt: &WeaponText, panel: &image::RgbaImage) -> Weapon {
    let (level, ascension) = weapon::parse_level(&wt.level).unwrap_or((1, 0));
    Weapon {
        key: vocab::snap_weapon(&wt.name).map(|(k, _)| k.to_string()).unwrap_or_default(),
        level,
        ascension,
        refinement: weapon::parse_refinement(&wt.refinement).unwrap_or(1),
        location: parse::parse_equipped(&wt.equipped),
        lock: parse::lock_is_coral(GENSHIN.weapon_regions.lock, panel),
    }
}

#[tauri::command]
pub fn sample_label_save(app: AppHandle, label: Label) -> Result<usize, String> {
    let dir = samples_dir(&app)?;
    let mut labels = read_labels(&dir);
    match labels.iter_mut().find(|l| l.id == label.id) {
        Some(existing) => *existing = label,
        None => labels.push(label),
    }
    labels.sort_by(|a, b| a.id.cmp(&b.id));
    write_labels(&dir, &labels)?;
    Ok(labels.len())
}

/// Removes a recorded sample and its label, if any.
#[tauri::command]
pub fn sample_delete(app: AppHandle, id: String) -> Result<(), String> {
    let dir = samples_dir(&app)?;
    let path = dir.join(format!("{id}.png"));
    std::fs::remove_file(&path).map_err(|e| format!("delete {}: {e}", path.display()))?;
    let labels: Vec<Label> = read_labels(&dir).into_iter().filter(|l| l.id != id).collect();
    write_labels(&dir, &labels)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Vocab {
    pub sets: Vec<&'static str>,
    pub characters: Vec<&'static str>,
    pub slots: Vec<(&'static str, &'static str)>,
    pub stats: Vec<(&'static str, &'static str)>,
    /// (type key, weapon key).
    pub weapons: Vec<(&'static str, &'static str)>,
    /// (display, type key).
    pub weapon_types: Vec<(&'static str, &'static str)>,
    pub elements: Vec<&'static str>,
}

/// The closed vocabulary the parsers snap to, so the review form can only
/// produce keys the training pipeline accepts.
#[tauri::command]
pub fn review_vocab() -> Vocab {
    Vocab {
        sets: vocab::SET_KEYS.to_vec(),
        characters: vocab::CHARACTER_KEYS.to_vec(),
        slots: vocab::SLOTS.to_vec(),
        stats: vocab::STATS.to_vec(),
        weapons: vocab::WEAPON_KEYS.to_vec(),
        weapon_types: vocab::WEAPON_TYPES.to_vec(),
        elements: character::ELEMENTS.to_vec(),
    }
}
