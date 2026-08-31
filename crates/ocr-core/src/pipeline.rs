//! Wires `capture → detect → read → parse → store` and reports through
//! [`Event`]s. The only entry point a UI needs.
//!
//! Two threads share the work. The capture thread runs only the cheap
//! per-frame checks — panel change detection, character-screen settle and
//! hold — and hands each panel or settled screen to a reader thread over a
//! bounded queue. The reader owns the model, the store and the events, so
//! scrolling is never blocked by recognition: panels queue up while one is
//! being read and are processed in order.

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
/// Settled frames gathered before a character screen is read (600 ms at
/// the sample rate): slow sparkles need that long to move off a pixel.
const CHARACTER_HOLD_FRAMES: usize = 6;
/// How often a character screen whose read was rejected is sent again —
/// the content may have been caught mid-fade.
const MAX_SCREEN_RETRIES: u8 = 3;
/// Panels waiting to be read before the capture side blocks. Scrolling
/// bursts this far ahead of the reader; results catch up in order.
const QUEUE_DEPTH: usize = 16;

/// What makes a character screen a new one: the open tab, the badge
/// element and the header-name signature. Sparkles and the idle animation
/// change none of these, so a screen is read once, and again only when one
/// of them changes — a tab switch or a character switch, animated or not.
#[derive(Debug, Clone)]
struct ScreenKey {
    tab: Tab,
    element: Option<&'static str>,
    header: Vec<i64>,
}

impl ScreenKey {
    fn same(&self, other: &ScreenKey) -> bool {
        self.tab == other.tab && self.element == other.element && crate::profile::same_header(&self.header, &other.header)
    }
}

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
    /// Where installed line models live; the model is read from here when
    /// the pipeline starts.
    pub models_dir: PathBuf,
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
        /// From the profile's rarity table (the GOOD entry has none).
        rarity: Option<u8>,
        session_count: usize,
        total_count: usize,
    },
    WeaponDuplicate {
        name: String,
        weapon: Weapon,
        rarity: Option<u8>,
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
        rarity: Option<u8>,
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

type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// Work the capture thread hands to the reader thread.
enum Job {
    /// A new, settled Bag panel (artifact or weapon).
    Panel(RgbaImage),
    /// A settled character screen: the sparkle-free composite and its key.
    /// `retries` counts how often this same screen was sent before.
    Screen { composite: RgbaImage, key: ScreenKey, retries: u8 },
}

/// The character screen the reader has read (or is about to). The capture
/// side does not send a screen matching it again; the reader clears it to
/// ask for the same screen once more after a retryable failure.
type ReadGate = Arc<Mutex<Option<ScreenKey>>>;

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

    /// Signals the pipeline to stop and waits for it: capture ends within
    /// a poll interval, then queued reads finish (nothing seen is lost).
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
            // Engine objects are created on the thread tree that uses them.
            let sink: Sink = Arc::new(sink);
            let init = || -> Result<(Front, Reader, mpsc::Receiver<Job>), PipelineError> {
                let store = Store::load(cfg.input.as_deref().unwrap_or(&cfg.output))?;
                log::info!("store has {} artifacts", store.len());
                let recognizer = ocr::build_recognizer(profile, &cfg.models_dir)?;
                let sample_count = cfg.samples_dir.as_deref().map_or(0, highest_sample_id);
                if let Some(dir) = &cfg.samples_dir {
                    log::info!("recording panels to {} (continuing after #{sample_count})", dir.display());
                }
                let (jobs_tx, jobs_rx) = mpsc::sync_channel::<Job>(QUEUE_DEPTH);
                let read_gate: ReadGate = Arc::new(Mutex::new(None));
                let front = Front {
                    profile,
                    detector: Detector::for_panels(profile),
                    screen_hold: None,
                    last_enqueued: None,
                    retries: 0,
                    read_gate: Arc::clone(&read_gate),
                    jobs: jobs_tx,
                    sink: Arc::clone(&sink),
                    state: State::Searching,
                };
                let reader = Reader {
                    profile,
                    cfg,
                    store,
                    recognizer,
                    drafts: HashMap::new(),
                    current: None,
                    pending: Vec::new(),
                    session_count: 0,
                    weapon_session_count: 0,
                    sample_count,
                    read_gate,
                    sink,
                };
                Ok((front, reader, jobs_rx))
            };
            match init() {
                Ok((front, reader, jobs_rx)) => {
                    let _ = ready_tx.send(Ok(reader.store.len()));
                    run(front, reader, jobs_rx, thread_stop);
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

/// The capture side: cheap per-frame checks only, so frames keep flowing
/// while the reader works.
struct Front {
    profile: &'static GameProfile,
    detector: Detector,
    /// Settled frames of the character screen being held before it is
    /// sent. Sparkles drift between frames while text stays put, so the
    /// per-pixel minimum over [`CHARACTER_HOLD_FRAMES`] of them wipes them
    /// before reading.
    screen_hold: Option<(ScreenKey, Vec<RgbaImage>)>,
    /// The screen sent last, to count retries when it is sent again.
    last_enqueued: Option<ScreenKey>,
    retries: u8,
    read_gate: ReadGate,
    jobs: mpsc::SyncSender<Job>,
    sink: Sink,
    state: State,
}

impl Front {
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
        if let Some(panel) = self.detector.observe(&panel) {
            self.send(Job::Panel(panel));
        }
        let composite = self.profile.character.stack(&icon, &tabs, &column);
        let header_print = self.profile.character.header_name_print(&header_name);
        self.on_character_screen(composite, header_print);
    }

    fn on_character_screen(&mut self, sample: RgbaImage, header_print: Vec<i64>) {
        let screen = &self.profile.character;
        let Some(tab) = screen.active_tab(&sample) else {
            self.flush_hold();
            return;
        };
        if !screen.settled(tab, &sample) {
            // Still animating in; whatever was held belongs to the screen
            // before the switch.
            self.flush_hold();
            return;
        }
        let key = ScreenKey { tab, element: screen.element(&sample), header: header_print };
        if self.screen_hold.is_none() && lock_gate(&self.read_gate).as_ref().is_some_and(|last| last.same(&key)) {
            return; // the screen read (or queued) last, still on screen
        }
        match &mut self.screen_hold {
            Some((held, frames)) if held.same(&key) => {
                frames.push(sample);
                if frames.len() >= CHARACTER_HOLD_FRAMES {
                    self.flush_hold();
                }
            }
            _ => {
                self.flush_hold();
                self.screen_hold = Some((key, vec![sample]));
            }
        }
    }

    /// Sends whatever screen is being held, if any.
    fn flush_hold(&mut self) {
        let Some((key, frames)) = self.screen_hold.take() else {
            return;
        };
        // Every held frame was settled and of this screen, so the per-pixel
        // minimum only removes what moved: the sparkles.
        let Some(composite) = darkest_of(frames.iter()) else {
            return;
        };
        self.retries = match &self.last_enqueued {
            Some(last) if last.same(&key) => self.retries + 1,
            _ => 0,
        };
        self.last_enqueued = Some(key.clone());
        *lock_gate(&self.read_gate) = Some(key.clone());
        let retries = self.retries;
        self.send(Job::Screen { composite, key, retries });
    }

    /// Blocks when [`QUEUE_DEPTH`] reads are already waiting — backpressure
    /// instead of unbounded memory.
    fn send(&mut self, job: Job) {
        if self.jobs.send(job).is_err() {
            // The reader is gone (it panicked); captured panels have
            // nowhere to go.
            log::error!("reader thread is gone; dropping captured panel");
        }
    }

    /// After a capture restart nothing on screen counts as already seen.
    fn reset(&mut self) {
        self.detector.reset();
        self.screen_hold = None;
        self.last_enqueued = None;
        self.retries = 0;
        *lock_gate(&self.read_gate) = None;
    }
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

/// The reader side: owns the model, the store and the events, and works
/// through the queue in order.
struct Reader {
    profile: &'static GameProfile,
    cfg: Config,
    store: Store,
    recognizer: Box<dyn TextRecognizer + Send + Sync>,
    /// Character tabs seen so far, by character key.
    drafts: HashMap<String, CharacterDraft>,
    /// The character whose Attributes tab was read last, with the header
    /// name profile seen then: Constellation and Talents readings attach
    /// to it while the header still looks the same.
    current: Option<(Identity, Vec<i64>)>,
    /// Constellation/Talents readings seen before an Attributes read for
    /// their header, attached when it arrives.
    pending: Vec<(Tab, TabData, Vec<i64>)>,
    session_count: usize,
    weapon_session_count: usize,
    sample_count: usize,
    read_gate: ReadGate,
    sink: Sink,
}

impl Reader {
    fn process(&mut self, job: Job) {
        match job {
            Job::Panel(panel) => self.on_panel(&panel),
            Job::Screen { composite, key, retries } => self.on_screen(composite, key, retries),
        }
    }

    fn on_panel(&mut self, panel: &RgbaImage) {
        self.record_sample(panel);
        let started = Instant::now();
        let text = match ocr::read_panel(self.recognizer.as_ref(), self.profile, panel) {
            Ok(text) => text,
            Err(e) => return self.reject(format!("ocr: {e}"), panel),
        };
        log::debug!("panel text: {text:?}");
        match (self.profile.kind_of)(&text.slot) {
            Some(Kind::Artifact) => self.on_artifact(text, panel, started),
            Some(Kind::Weapon) => self.on_weapon(panel, started),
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
                    rarity: (self.profile.weapon_rarity)(&weapon.key),
                    weapon,
                    session_count: self.weapon_session_count,
                    total_count: self.store.weapon_count(),
                });
            }
            Upsert::Duplicate => {
                log::info!("duplicate weapon {} (already in file)", text.name);
                (self.sink)(Event::WeaponDuplicate {
                    name: text.name,
                    rarity: (self.profile.weapon_rarity)(&weapon.key),
                    weapon,
                });
            }
        }
    }

    fn on_screen(&mut self, composite: RgbaImage, key: ScreenKey, retries: u8) {
        let tab = key.tab;
        let header_print = key.header.clone();
        let started = Instant::now();
        let text = match ocr::read_character_screen(self.recognizer.as_ref(), self.profile, tab, &composite) {
            Ok(text) => text,
            Err(e) => return self.reject(format!("ocr: {e}"), &composite),
        };
        self.record_sample(&composite);
        log::debug!("character {tab:?} text: {text:?}");
        let reading = match (self.profile.read_character)(&self.profile.character, tab, &text, &composite) {
            Ok(reading) => reading,
            Err(e @ crate::profile::ParseError::NotACharacter(_)) => {
                log::debug!("skipped: {e}");
                return;
            }
            Err(e) => {
                // Read too early (text still fading in) or genuinely
                // unreadable: ask for the same screen again a couple of
                // times before giving up on it until it changes.
                if retries < MAX_SCREEN_RETRIES {
                    log::info!("character {tab:?}: {e}; will read again");
                    let mut gate = lock_gate(&self.read_gate);
                    if gate.as_ref().is_some_and(|g| g.same(&key)) {
                        *gate = None;
                    }
                    return;
                }
                return self.reject(format!("{e} — text: {text:?}"), &composite);
            }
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
                    .partition(|(_, _, print)| crate::profile::same_header(print, &header_print));
                self.pending = others;
                for (_, data, _) in mine {
                    self.apply(&who, data);
                }
            }
            None => match &self.current {
                Some((who, print)) if crate::profile::same_header(print, &header_print) => {
                    let who = who.clone();
                    self.apply(&who, reading.data);
                }
                _ => {
                    self.current = None;
                    let already = self
                        .pending
                        .iter()
                        .any(|(t, d, print)| *t == tab && *d == reading.data && crate::profile::same_header(print, &header_print));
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
                    rarity: (self.profile.character_rarity)(&character.key),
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

fn lock(s: &Mutex<Front>) -> MutexGuard<'_, Front> {
    s.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn lock_gate(gate: &Mutex<Option<ScreenKey>>) -> MutexGuard<'_, Option<ScreenKey>> {
    gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run(front: Front, mut reader: Reader, jobs: mpsc::Receiver<Job>, stop: Arc<AtomicBool>) {
    let profile = front.profile;
    let front = Arc::new(Mutex::new(front));
    let reader_thread = std::thread::Builder::new()
        .name("ocr-reader".into())
        .spawn(move || {
            // Ends when every sender is gone: the queue drains first, so
            // nothing already captured is lost on stop.
            for job in jobs {
                reader.process(job);
            }
        })
        .expect("reader thread failed to start");

    let c = &profile.character;
    let rects = vec![profile.panel, c.icon, c.tabs_strip, c.column, c.header_name];
    while !stop.load(Ordering::Relaxed) {
        let on_frame: FrameSink = {
            let front = Arc::clone(&front);
            Box::new(move |crops| lock(&front).on_frame(crops))
        };
        match capture::run_capture(profile, Arc::clone(&stop), SAMPLE_INTERVAL, rects.clone(), on_frame) {
            Ok(()) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let mut f = lock(&front);
                f.reset();
                f.set_state(State::Searching, "Game window closed — waiting for it to come back");
            }
            Err(CaptureError::WindowNotFound(_)) => {
                lock(&front).set_state(State::Searching, format!("Game not found — is {} running?", profile.name));
            }
            Err(e) => {
                log::error!("{e}");
                lock(&front).set_state(State::Searching, e.to_string());
            }
        }
        sleep_unless_stopped(&stop, RETRY_DELAY);
    }
    lock(&front).set_state(State::Stopped, "Stopped");
    drop(front); // closes the queue; the reader drains it and exits
    let _ = reader_thread.join();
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
