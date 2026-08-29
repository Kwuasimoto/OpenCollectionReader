//! Decide when a *new* item panel is on screen, so recognition runs once per
//! item the player clicks instead of once per frame.

use crate::profile::{GameProfile, Regions};
use image::RgbaImage;

/// Consecutive identical samples before a panel counts as settled. At 10
/// samples/s this is a 200ms hold, longer than the game's panel animation.
const STABLE_SAMPLES: u8 = 2;

pub struct Detector {
    /// Whether a sample is worth watching at all (an item panel, a
    /// character tab); everything else resets the hold.
    gate: Box<dyn Fn(&RgbaImage) -> bool + Send>,
    /// What "the same sample" means: an exact hash for the static Bag
    /// panel, a coarse fingerprint for the animated character screen.
    fingerprint: Box<dyn Fn(&RgbaImage) -> u64 + Send>,
    /// Hash of the sample most recently handed to recognition.
    last_emitted: Option<u64>,
    /// Candidate hash and how many consecutive samples have matched it.
    pending: Option<(u64, u8)>,
}

impl Detector {
    pub fn new(
        gate: impl Fn(&RgbaImage) -> bool + Send + 'static,
        fingerprint: impl Fn(&RgbaImage) -> u64 + Send + 'static,
    ) -> Self {
        Self { gate: Box::new(gate), fingerprint: Box::new(fingerprint), last_emitted: None, pending: None }
    }

    /// Bag item panels (artifacts, weapons): static, so exact pixels.
    pub fn for_panels(profile: &'static GameProfile) -> Self {
        Self::new(move |img| looks_like_item(&profile.regions, img), hash_panel)
    }

    /// Character screen composites with a data-bearing tab open. Star
    /// particles drift behind the text, so equality is judged on a coarse
    /// fingerprint of the text regions and constellation rings instead.
    pub fn for_characters(profile: &'static GameProfile) -> Self {
        Self::new(move |img| profile.character.active_tab(img).is_some(), move |img| profile.character.fingerprint(img))
    }

    /// Feed one sample. Returns it when the gate accepts it, it has held
    /// still for [`STABLE_SAMPLES`], and it differs from the last one
    /// emitted.
    pub fn observe(&mut self, panel: &RgbaImage) -> Option<RgbaImage> {
        if !(self.gate)(panel) {
            self.pending = None;
            return None;
        }
        let hash = (self.fingerprint)(panel);
        if self.last_emitted == Some(hash) {
            self.pending = None;
            return None;
        }
        let seen = match self.pending {
            Some((pending, seen)) if pending == hash => seen + 1,
            _ => 1,
        };
        if seen < STABLE_SAMPLES {
            self.pending = Some((hash, seen));
            return None;
        }
        self.pending = None;
        self.last_emitted = Some(hash);
        Some(panel.clone())
    }

    /// Forget the last emitted panel, e.g. after capture restarts.
    pub fn reset(&mut self) {
        self.last_emitted = None;
        self.pending = None;
    }
}

impl std::fmt::Debug for GameProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GameProfile").field("name", &self.name).finish_non_exhaustive()
    }
}

/// FNV-1a over every fourth pixel's RGB. Cheap enough to run per sample.
pub fn hash_panel(panel: &RgbaImage) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = OFFSET;
    for px in panel.pixels().step_by(4) {
        for &channel in &px.0[..3] {
            hash ^= u64::from(channel);
            hash = hash.wrapping_mul(PRIME);
        }
    }
    hash
}

/// An item panel of any rarity shows at least one yellow star on the star
/// row and a cream body. The blurred inventory behind an empty panel slot
/// has neither; the header tint is deliberately not consulted so 1★–5★
/// artifacts and weapons all pass.
pub fn looks_like_item(regions: &Regions, panel: &RgbaImage) -> bool {
    let (x, y) = regions.body_anchor;
    let body_ok = x < panel.width() && y < panel.height() && {
        let [r, g, b, _] = panel.get_pixel(x, y).0;
        is_cream(r, g, b)
    };
    body_ok && count_stars(regions, panel) >= 1
}

/// Number of yellow star blobs along the star row (runs of ≥6 yellow
/// pixels); rarity for artifacts and weapons alike.
pub fn count_stars(regions: &Regions, panel: &RgbaImage) -> u8 {
    let y = regions.star_row_y;
    let (x0, x1) = regions.star_x_range;
    if y >= panel.height() {
        return 0;
    }
    let mut stars = 0u8;
    let mut run = 0u32;
    for x in x0..x1.min(panel.width()) {
        let [r, g, b, _] = panel.get_pixel(x, y).0;
        let yellow = r >= 200 && g >= 150 && b <= 120;
        if yellow {
            run += 1;
        } else {
            if run >= 6 {
                stars += 1;
            }
            run = 0;
        }
    }
    if run >= 6 {
        stars += 1;
    }
    stars
}

/// The body background, `(236,229,216)` on the fixture.
fn is_cream(r: u8, g: u8, b: u8) -> bool {
    r >= 215 && g >= 205 && b >= 190 && r >= g && g >= b
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::GENSHIN;
    use image::Rgba;

    fn fixture() -> RgbaImage {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/storm-cage.png");
        image::open(path).expect("fixtures/storm-cage.png present").to_rgba8()
    }

    fn altered_fixture() -> RgbaImage {
        let mut img = fixture();
        for y in 400..420 {
            for x in 100..150 {
                img.put_pixel(x, y, Rgba([0, 0, 0, 255]));
            }
        }
        img
    }

    #[test]
    fn fixture_looks_like_item() {
        assert!(looks_like_item(&GENSHIN.regions, &fixture()));
        assert_eq!(count_stars(&GENSHIN.regions, &fixture()), 5);
        assert!(!looks_like_item(&GENSHIN.regions, &RgbaImage::from_pixel(503, 849, Rgba([255, 255, 255, 255]))));
        assert!(is_cream(236, 229, 216));
    }

    #[test]
    fn hash_changes_with_content() {
        assert_ne!(hash_panel(&fixture()), hash_panel(&altered_fixture()));
        assert_eq!(hash_panel(&fixture()), hash_panel(&fixture()));
    }

    #[test]
    fn same_panel_emits_once_after_two_samples() {
        let mut d = Detector::for_panels(&GENSHIN);
        let panel = fixture();
        assert!(d.observe(&panel).is_none());
        assert!(d.observe(&panel).is_some());
        assert!(d.observe(&panel).is_none());
        assert!(d.observe(&panel).is_none());
    }

    #[test]
    fn changed_panel_emits_again() {
        let mut d = Detector::for_panels(&GENSHIN);
        let a = fixture();
        let b = altered_fixture();
        d.observe(&a);
        assert!(d.observe(&a).is_some());
        assert!(d.observe(&b).is_none());
        assert!(d.observe(&b).is_some());
        assert!(d.observe(&b).is_none());
    }

    #[test]
    fn flicker_does_not_emit() {
        let mut d = Detector::for_panels(&GENSHIN);
        let a = fixture();
        let b = altered_fixture();
        assert!(d.observe(&a).is_none());
        assert!(d.observe(&b).is_none());
        assert!(d.observe(&a).is_none());
        assert!(d.observe(&a).is_some());
    }

    #[test]
    fn non_item_header_never_emits() {
        let mut d = Detector::for_panels(&GENSHIN);
        let blank = RgbaImage::from_pixel(503, 849, Rgba([40, 40, 40, 255]));
        for _ in 0..4 {
            assert!(d.observe(&blank).is_none());
        }
    }

    #[test]
    fn reset_allows_the_same_panel_again() {
        let mut d = Detector::for_panels(&GENSHIN);
        let panel = fixture();
        d.observe(&panel);
        assert!(d.observe(&panel).is_some());
        d.reset();
        d.observe(&panel);
        assert!(d.observe(&panel).is_some());
    }
}
