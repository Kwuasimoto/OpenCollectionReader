//! Wires `capture → detect → read → parse → store` on a background thread
//! and reports through [`Event`]s. The only entry point a UI needs.

use crate::capture::{self, CaptureError, FrameSink};
use crate::detect::Detector;
use crate::model::{Artifact, Character, Talent, Weapon};
use crate::ocr::{self, PanelText, TextRecognizer};
use crate::profile::{GameProfile, Identity, Kind, Tab, TabData};
use crate::store::{Store, Upsert};
use image::RgbaImage;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Panel samples per second come from this; recognition only runs on change.
pub const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
const RETRY_DELAY: Duration = Duration::from_secs(2);
/// Matching frames gathered before a character screen is read (600 ms at
/// the sample rate): slow sparkles need that long to move off a pixel.
const CHARACTER_HOLD_FRAMES: usize = 6;
/// Fingerprint drift that still counts as the same character screen.
const CHARACTER_TOLERANCE: i64 = 40;
/// Drift of the header-name profile that still counts as the same character.
const HEADER_TOLERANCE: i64 = 40;

#[derive(Debug, Clone)]
pub struct Config {
    /// GOOD file to write after every accepted artifact.
    pub output: PathBuf,
    /// Existing GOOD file to merge into. Defaults to `output` if it exists.
    pub input: Option<PathBuf>,
    /// Where panels that failed to parse are saved for inspection.
    pub rejects_dir: PathBuf,
    /// When set, every panel the detector emits is saved here as
    /// `NNN.png` — parsed or not — to build a training corpus.
    pub samples_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Searching,
    Watching,
    Stopped,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase")]
pub enum Event {
    Status {
        state: State,
        detail: String,
    },
    ArtifactLogged {
        name: String,
        artifact: Artifact,
        session_count: usize,
        total_count: usize,
    },
    Duplicate {
        name: String,
        artifact: Artifact,
    },
    WeaponLogged {
        name: String,
        weapon: Weapon,
        session_count: usize,
        total_count: usize,
    },
    WeaponDuplicate {
        name: String,
        weapon: Weapon,
    },
    /// A character tab was read; the entry is written once all three are.
    CharacterProgress {
        key: String,
        name: String,
        attributes: bool,
        constellation: bool,
        talents: bool,
    },
    CharacterLogged {
        name: String,
        character: Character,
        total_count: usize,
    },
    /// A Constellation or Talents tab was read before this character's
    /// Attributes tab; it is held and attached once Attributes is read.
    CharacterUnidentified {
        tab: Tab,
    },
    Rejected {
        reason: String,
        reject_path: Option<PathBuf>,
    },
    SampleSaved {
        path: PathBuf,
        count: usize,
    },
}

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error(transparent)]
    Store(#[from] crate::store::StoreError),
    #[error(transparent)]
    Ocr(#[from] crate::ocr::OcrError),
    #[error("pipeline thread failed to start")]
    ThreadStart,
}

type Sink = Box<dyn Fn(Event) + Send + Sync>;

pub struct Handle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    initial_count: usize,
}

impl Handle {
    /// Artifacts already in the store when the pipeline started.
    pub fn initial_count(&self) -> usize {
        self.initial_count
    }

    /// Signals the pipeline to stop and waits for it (at most one poll
    /// interval plus whatever recognition is in flight).
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Starts the pipeline for one game. Returns once the store is loaded and
/// the recognizer is built, so those failures surface here rather than in
/// the log alone.
pub fn start(
    profile: &'static GameProfile,
    cfg: Config,
    sink: impl Fn(Event) + Send + Sync + 'static,
) -> Result<Handle, PipelineError> {
    let stop = Arc::new(AtomicBool::new(false));
    let (ready_tx, ready_rx) = mpsc::channel::<Result<usize, PipelineError>>();
    let thread_stop = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("ocr-pipeline".into())
        .spawn(move || {
            // Engine objects are created on the thread that uses them.
            let init = || -> Result<Session, PipelineError> {
                let store = Store::load(cfg.input.as_deref().unwrap_or(&cfg.output))?;
                log::info!("store has {} artifacts", store.len());
                let recognizer = ocr::build_recognizer(profile)?;
                let sample_count = cfg.samples_dir.as_deref().map_or(0, highest_sample_id);
                if let Some(dir) = &cfg.samples_dir {
                    log::info!("recording panels to {} (continuing after #{sample_count})", dir.display());
                }
                Ok(Session {
                    profile,
                    cfg,
                    store,
                    recognizer,
                    detector: Detector::for_panels(profile),
                    character_detector: Detector::for_characters(profile),
                    drafts: HashMap::new(),
                    last_character_screen: None,
                    character_hold: None,
                    current: None,
                    pending: Vec::new(),
                    recorded_screens: Vec::new(),
                    session_count: 0,
                    weapon_session_count: 0,
                    sample_count,
                    state: State::Searching,
                    sink: Box::new(sink),
                })
            };
            match init() {
                Ok(session) => {
                    let _ = ready_tx.send(Ok(session.store.len()));
                    run(session, thread_stop);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            }
        })
        .map_err(|_| PipelineError::ThreadStart)?;
    let initial_count = ready_rx.recv().map_err(|_| PipelineError::ThreadStart)??;
    Ok(Handle { stop, thread: Some(thread), initial_count })
}

struct Session {
    profile: &'static GameProfile,
    cfg: Config,
    store: Store,
    recognizer: Box<dyn TextRecognizer + Send>,
    detector: Detector,
    character_detector: Detector,
    /// Character tabs seen so far, by character key.
    drafts: HashMap<String, CharacterDraft>,
    /// Tab + text of the last character screen read, so a fingerprint
    /// wobble on an unchanged screen costs nothing.
    last_character_screen: Option<String>,
    /// Frames of the character screen being held before it is read, with
    /// the header-name profile of the latest one. Sparkles drift between
    /// frames while text stays put, so the per-pixel minimum over
    /// [`CHARACTER_HOLD_FRAMES`] matching frames wipes them before reading.
    character_hold: Option<(Vec<i64>, Vec<RgbaImage>, Vec<i64>)>,
    /// The character whose Attributes tab was read last, with the header
    /// name profile seen then: Constellation and Talents readings attach
    /// to it while the header still looks the same.
    current: Option<(Identity, Vec<i64>)>,
    /// Constellation/Talents readings seen before an Attributes read for
    /// their header, attached when it arrives.
    pending: Vec<(Tab, TabData, Vec<i64>)>,
    /// Fingerprints of character screens recorded this session, so a
    /// screen that drifts back and forth is saved once.
    recorded_screens: Vec<Vec<i64>>,
    session_count: usize,
    weapon_session_count: usize,
    sample_count: usize,
    state: State,
    sink: Sink,
}

#[derive(Debug, Default, Clone)]
struct CharacterDraft {
    display: String,
    level: Option<(u8, u8)>,
    constellation: Option<u8>,
    talents: Option<Talent>,
}

impl CharacterDraft {
    fn complete(&self, key: &str) -> Option<Character> {
        let (level, ascension) = self.level?;
        Some(Character { key: key.to_string(), level, constellation: self.constellation?, ascension, talent: self.talents? })
    }
}

impl Session {
    fn set_state(&mut self, state: State, detail: impl Into<String>) {
        let detail = detail.into();
        if self.state != state {
            log::info!("{state:?}: {detail}");
        }
        self.state = state;
        (self.sink)(Event::Status { state, detail });
    }

    /// One sample: the Bag panel crop and the two character-screen crops.
    fn on_frame(&mut self, crops: Vec<RgbaImage>) {
        if self.state != State::Watching {
            let (w, h) = self.profile.supported_size;
            self.set_state(State::Watching, format!("Watching {} ({w}x{h})", self.profile.name));
        }
        let Ok([panel, icon, tabs, column, header_name]) = <[RgbaImage; 5]>::try_from(crops) else {
            log::error!("capture delivered the wrong number of crops");
            return;
        };
        self.on_panel(panel);
        let composite = self.profile.character.stack(&icon, &tabs, &column);
        let header_print = self.profile.character.header_name_print(&header_name);
        self.on_character_screen(composite, header_print);
    }

    fn on_panel(&mut self, sample: RgbaImage) {
        let Some(panel) = self.detector.observe(&sample) else {
            return;
        };
        self.record_sample(&panel);
        let started = Instant::now();
        let text = match ocr::read_panel(self.recognizer.as_ref(), self.profile, &panel) {
            Ok(text) => text,
            Err(e) => return self.reject(format!("ocr: {e}"), &panel),
        };
        log::debug!("panel text: {text:?}");
        match (self.profile.kind_of)(&text.slot) {
            Some(Kind::Artifact) => self.on_artifact(text, &panel, started),
            Some(Kind::Weapon) => self.on_weapon(&panel, started),
            // Gadgets and other cards share the panel layout; clicking them
            // is normal, not a failure.
            None | Some(Kind::Character) => log::debug!("skipped: not an item panel (second line reads {:?})", text.slot),
        }
    }

    fn on_artifact(&mut self, text: PanelText, panel: &RgbaImage, started: Instant) {
        let artifact = match (self.profile.parse)(&self.profile.regions, &text, panel) {
            Ok(artifact) => artifact,
            Err(e @ crate::profile::ParseError::NotAnArtifact(_)) => {
                log::debug!("skipped: {e}");
                return;
            }
            Err(e) => return self.reject(format!("{e} — text: {text:?}"), panel),
        };
        match self.store.upsert(artifact.clone()) {
            Upsert::Inserted | Upsert::Updated => {
                if !self.save() {
                    return;
                }
                self.session_count += 1;
                log::info!(
                    "logged {} {} {} +{} [{} total] in {}ms",
                    text.name,
                    artifact.slot_key,
                    artifact.main_stat_key,
                    artifact.level,
                    self.store.len(),
                    started.elapsed().as_millis()
                );
                (self.sink)(Event::ArtifactLogged {
                    name: text.name,
                    artifact,
                    session_count: self.session_count,
                    total_count: self.store.len(),
                });
            }
            Upsert::Duplicate => {
                log::info!("duplicate {} {} (already in file)", text.name, artifact.slot_key);
                (self.sink)(Event::Duplicate { name: text.name, artifact });
            }
        }
    }

    fn on_weapon(&mut self, panel: &RgbaImage, started: Instant) {
        let text = match ocr::read_weapon_panel(self.recognizer.as_ref(), self.profile, panel) {
            Ok(text) => text,
            Err(e) => return self.reject(format!("ocr: {e}"), panel),
        };
        log::debug!("weapon text: {text:?}");
        let weapon = match (self.profile.parse_weapon)(&self.profile.regions, &self.profile.weapon_regions, &text, panel) {
            Ok(weapon) => weapon,
            Err(e @ crate::profile::ParseError::NotAWeapon(_)) => {
                log::debug!("skipped: {e}");
                return;
            }
            Err(e) => return self.reject(format!("{e} — text: {text:?}"), panel),
        };
        match self.store.upsert_weapon(weapon.clone()) {
            Upsert::Inserted | Upsert::Updated => {
                if !self.save() {
                    return;
                }
                self.weapon_session_count += 1;
                log::info!(
                    "logged weapon {} Lv.{} R{} [{} total] in {}ms",
                    text.name,
                    weapon.level,
                    weapon.refinement,
                    self.store.weapon_count(),
                    started.elapsed().as_millis()
                );
                (self.sink)(Event::WeaponLogged {
                    name: text.name,
                    weapon,
                    session_count: self.weapon_session_count,
                    total_count: self.store.weapon_count(),
                });
            }
            Upsert::Duplicate => {
                log::info!("duplicate weapon {} (already in file)", text.name);
                (self.sink)(Event::WeaponDuplicate { name: text.name, weapon });
            }
        }
    }

    fn on_character_screen(&mut self, sample: RgbaImage, header_print: Vec<i64>) {
        let fingerprint = self.profile.character.fingerprint(&sample);
        if let Some((held, frames, latest_header)) = &mut self.character_hold {
            if crate::detect::within(held, &fingerprint, CHARACTER_TOLERANCE) {
                frames.push(sample);
                *latest_header = header_print;
                if frames.len() < CHARACTER_HOLD_FRAMES {
                    return;
                }
                let (_, frames, header) = self.character_hold.take().expect("hold present");
                return self.read_character_frames(frames, header);
            }
            // The screen changed: read what was gathered, then watch the new one.
            let (_, frames, header) = self.character_hold.take().expect("hold present");
            self.read_character_frames(frames, header);
        }
        if self.character_detector.observe(&sample).is_some() {
            self.character_hold = Some((fingerprint, vec![sample], header_print));
        }
    }

    fn read_character_frames(&mut self, frames: Vec<RgbaImage>, header_print: Vec<i64>) {
        // A screen switch fades the column in; frames from before the fade
        // would blank the minimum, so keep only those that look like the
        // last one.
        let Some(last) = frames.last() else {
            return;
        };
        let settled = self.profile.character.fingerprint(last);
        let keep: Vec<&RgbaImage> = frames
            .iter()
            .filter(|f| crate::detect::within(&self.profile.character.fingerprint(f), &settled, CHARACTER_TOLERANCE))
            .collect();
        let Some(composite) = darkest_of(keep.into_iter()) else {
            return;
        };
        let Some(tab) = self.profile.character.active_tab(&composite) else {
            return;
        };
        if !self.profile.character.settled(tab, &composite) {
            // Still animating in. Forget it, so the finished screen — which
            // may differ from this frame by less than the drift tolerance —
            // is emitted again and read then.
            log::debug!("character {tab:?}: content not on screen yet, waiting");
            self.character_detector.reset();
            return;
        }
        let started = Instant::now();
        let text = match ocr::read_character_screen(self.recognizer.as_ref(), self.profile, tab, &composite) {
            Ok(text) => text,
            Err(e) => return self.reject(format!("ocr: {e}"), &composite),
        };
        // Sameness is judged on what a reading would mean, not on raw
        // text: the small header is read with noise while untrained, and
        // that must not turn one screen into ten samples.
        let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
        // Coarse (bucket 64): sparkles nudge the header profile by a few
        // pixels and must not make the same screen look new.
        let header = header_print.iter().map(|v| (v / 64).to_string()).collect::<Vec<_>>().join(".");
        let signature = match tab {
            Tab::Attributes => format!("{tab:?}|{}|{}", text.name.trim(), digits(&text.level)),
            Tab::Constellation => format!("{tab:?}|{header}"),
            Tab::Talents => format!("{tab:?}|{header}|{}", text.talents.iter().map(|t| digits(t)).collect::<Vec<_>>().join(",")),
        };
        if self.last_character_screen.as_deref() == Some(signature.as_str()) {
            return;
        }
        self.last_character_screen = Some(signature);
        let print = self.profile.character.fingerprint(&composite);
        if !self.recorded_screens.iter().any(|seen| crate::detect::within(seen, &print, CHARACTER_TOLERANCE)) {
            self.recorded_screens.push(print);
            self.record_sample(&composite);
        }
        log::debug!("character {tab:?} text: {text:?}");
        let reading = match (self.profile.read_character)(&self.profile.character, tab, &text, &composite) {
            Ok(reading) => reading,
            Err(e @ crate::profile::ParseError::NotACharacter(_)) => {
                log::debug!("skipped: {e}");
                return;
            }
            Err(e) => return self.reject(format!("{e} — text: {text:?}"), &composite),
        };
        log::info!("character {tab:?}: {:?} in {}ms", reading.data, started.elapsed().as_millis());
        match reading.who {
            Some(who) => {
                // Attributes: this is now the current character; anything
                // read under the same header before this attaches to it.
                self.current = Some((who.clone(), header_print.clone()));
                self.apply(&who, reading.data);
                let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
                    .into_iter()
                    .partition(|(_, _, print)| crate::detect::within(print, &header_print, HEADER_TOLERANCE));
                self.pending = others;
                for (_, data, _) in mine {
                    self.apply(&who, data);
                }
            }
            None => match &self.current {
                Some((who, print)) if crate::detect::within(print, &header_print, HEADER_TOLERANCE) => {
                    let who = who.clone();
                    self.apply(&who, reading.data);
                }
                _ => {
                    self.current = None;
                    let already = self
                        .pending
                        .iter()
                        .any(|(t, d, print)| *t == tab && *d == reading.data && crate::detect::within(print, &header_print, HEADER_TOLERANCE));
                    if already {
                        log::debug!("character {tab:?} still waiting for Attributes");
                        return;
                    }
                    log::info!("character {tab:?} read before Attributes; holding until they are");
                    self.pending.push((tab, reading.data, header_print));
                    self.pending.truncate(24);
                    (self.sink)(Event::CharacterUnidentified { tab });
                }
            },
        }
    }

    /// Records one tab's data for a character and writes the entry once
    /// all three tabs are in.
    fn apply(&mut self, who: &Identity, data: TabData) {
        let key = who.key.clone();
        let draft = self.drafts.entry(key.clone()).or_default();
        draft.display = who.display.clone();
        match data {
            TabData::Attributes { level, ascension } => draft.level = Some((level, ascension)),
            TabData::Constellation { count } => draft.constellation = Some(count),
            TabData::Talents { auto, skill, burst, .. } => draft.talents = Some(Talent { auto, skill, burst }),
        }
        let draft = draft.clone();
        (self.sink)(Event::CharacterProgress {
            key: key.clone(),
            name: draft.display.clone(),
            attributes: draft.level.is_some(),
            constellation: draft.constellation.is_some(),
            talents: draft.talents.is_some(),
        });
        let Some(character) = draft.complete(&key) else {
            return;
        };
        match self.store.upsert_character(character.clone()) {
            Upsert::Inserted | Upsert::Updated => {
                if !self.save() {
                    return;
                }
                log::info!("logged character {} [{} total]", draft.display, self.store.character_count());
                (self.sink)(Event::CharacterLogged {
                    name: draft.display,
                    character,
                    total_count: self.store.character_count(),
                });
            }
            Upsert::Duplicate => log::debug!("character {} unchanged", draft.display),
        }
    }

    /// Writes the store; a failed write is reported and logged, and the
    /// item stays in memory for the next attempt.
    fn save(&mut self) -> bool {
        match self.store.save(&self.cfg.output) {
            Ok(()) => true,
            Err(e) => {
                log::error!("save failed: {e}");
                (self.sink)(Event::Rejected { reason: format!("save failed: {e}"), reject_path: None });
                false
            }
        }
    }

    /// Saves the panel for training when recording is on. Failure to save
    /// is logged and does not stop recognition.
    fn record_sample(&mut self, panel: &RgbaImage) {
        let Some(dir) = &self.cfg.samples_dir else {
            return;
        };
        self.sample_count += 1;
        let path = dir.join(format!("{:03}.png", self.sample_count));
        match std::fs::create_dir_all(dir).and_then(|()| panel.save(&path).map_err(std::io::Error::other)) {
            Ok(()) => {
                log::info!("sample {} saved to {}", self.sample_count, path.display());
                (self.sink)(Event::SampleSaved { path, count: self.sample_count });
            }
            Err(e) => log::error!("could not save sample to {}: {e}", path.display()),
        }
    }

    fn reject(&mut self, reason: String, panel: &RgbaImage) {
        let reject_path = save_reject(&self.cfg.rejects_dir, panel);
        log::warn!("rejected: {reason}");
        (self.sink)(Event::Rejected { reason, reject_path });
    }
}

/// Highest numeric sample id in the folder (0 when empty), so numbering
/// continues after deletions instead of overwriting survivors.
fn highest_sample_id(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "png"))
                .filter_map(|p| p.file_stem()?.to_str()?.parse::<usize>().ok())
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0)
}

fn save_reject(dir: &Path, panel: &RgbaImage) -> Option<PathBuf> {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis();
    let path = dir.join(format!("{millis}.png"));
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|()| panel.save(&path).map_err(std::io::Error::other)) {
        log::error!("could not save reject to {}: {e}", path.display());
        return None;
    }
    Some(path)
}

fn lock(s: &Mutex<Session>) -> MutexGuard<'_, Session> {
    s.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run(session: Session, stop: Arc<AtomicBool>) {
    let profile = session.profile;
    let session = Arc::new(Mutex::new(session));

    let c = &profile.character;
    let rects = vec![profile.panel, c.icon, c.tabs_strip, c.column, c.header_name];
    while !stop.load(Ordering::Relaxed) {
        let on_frame: FrameSink = {
            let session = Arc::clone(&session);
            Box::new(move |crops| lock(&session).on_frame(crops))
        };
        match capture::run_capture(profile, Arc::clone(&stop), SAMPLE_INTERVAL, rects.clone(), on_frame) {
            Ok(()) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let mut s = lock(&session);
                s.detector.reset();
                s.character_detector.reset();
                s.set_state(State::Searching, "Game window closed — waiting for it to come back");
            }
            Err(CaptureError::WindowNotFound(_)) => {
                lock(&session).set_state(State::Searching, format!("Game not found — is {} running?", profile.name));
            }
            Err(e) => {
                log::error!("{e}");
                lock(&session).set_state(State::Searching, e.to_string());
            }
        }
        sleep_unless_stopped(&stop, RETRY_DELAY);
    }
    lock(&session).set_state(State::Stopped, "Stopped");
}

/// Per-pixel minimum over same-sized frames: bright particles that move
/// between frames vanish, static text on the dark screen survives.
fn darkest_of<'a>(mut frames: impl Iterator<Item = &'a RgbaImage>) -> Option<RgbaImage> {
    let mut out = frames.next()?.clone();
    for frame in frames {
        if frame.dimensions() != out.dimensions() {
            continue;
        }
        for (dst, src) in out.pixels_mut().zip(frame.pixels()) {
            for c in 0..3 {
                dst.0[c] = dst.0[c].min(src.0[c]);
            }
        }
    }
    Some(out)
}

fn sleep_unless_stopped(stop: &AtomicBool, total: Duration) {
    let step = Duration::from_millis(100);
    let deadline = Instant::now() + total;
    while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(step);
    }
}
