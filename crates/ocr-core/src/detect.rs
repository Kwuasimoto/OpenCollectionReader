//! Decide when a *new* item panel is on screen, so recognition runs once per
//! item the player clicks instead of once per frame.

use crate::profile::{GameProfile, Regions};
use image::RgbaImage;

/// Consecutive identical samples before a panel counts as settled. At 10
/// samples/s this is a 200ms hold, longer than the game's panel animation.
const STABLE_SAMPLES: u8 = 2;

#[derive(Debug)]
pub struct Detector {
    profile: &'static GameProfile,
    /// Hash of the panel most recently handed to recognition.
    last_emitted: Option<u64>,
    /// Candidate hash and how many consecutive samples have matched it.
    pending: Option<(u64, u8)>,
}

impl Detector {
    pub fn new(profile: &'static GameProfile) -> Self {
        Self { profile, last_emitted: None, pending: None }
    }

    /// Feed one panel crop per sample. Returns the panel when its header
    /// looks like an item, it has held still for [`STABLE_SAMPLES`], and it
    /// differs from the last one emitted.
    pub fn observe(&mut self, panel: &RgbaImage) -> Option<RgbaImage> {
        if !header_is_item(&self.profile.regions, panel) {
            self.pending = None;
            return None;
        }
        let hash = hash_panel(panel);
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

/// Every header anchor must be warm (5★) or purple (4★) and the body anchor
/// must be cream. The blurred inventory behind an empty panel slot fails
/// one or the other.
pub fn header_is_item(regions: &Regions, panel: &RgbaImage) -> bool {
    let pixel = |(x, y): (u32, u32)| -> Option<[u8; 3]> {
        (x < panel.width() && y < panel.height()).then(|| {
            let [r, g, b, _] = panel.get_pixel(x, y).0;
            [r, g, b]
        })
    };
    let header_ok = regions
        .header_anchors
        .iter()
        .all(|&at| pixel(at).is_some_and(|[r, g, b]| is_warm(r, g, b) || is_purple(r, g, b)));
    let body_ok = pixel(regions.body_anchor).is_some_and(|[r, g, b]| is_cream(r, g, b));
    header_ok && body_ok
}

/// Orange through dark brown: the 5★ header gradient runs from
/// `(187,104,50)` at the title strip down to `(114,88,83)`.
fn is_warm(r: u8, g: u8, b: u8) -> bool {
    r >= 100 && r > g && g > b && r - b >= 25
}

fn is_purple(r: u8, g: u8, b: u8) -> bool {
    b >= 120 && b > r && b > g.saturating_add(30)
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
    fn fixture_header_is_item() {
        assert!(header_is_item(&GENSHIN.regions, &fixture()));
        assert!(!header_is_item(&GENSHIN.regions, &RgbaImage::from_pixel(503, 849, Rgba([255, 255, 255, 255]))));
        assert!(is_purple(155, 109, 200));
        assert!(is_warm(187, 104, 50) && is_warm(114, 88, 83));
        assert!(!is_warm(236, 229, 216) && is_cream(236, 229, 216));
    }

    #[test]
    fn hash_changes_with_content() {
        assert_ne!(hash_panel(&fixture()), hash_panel(&altered_fixture()));
        assert_eq!(hash_panel(&fixture()), hash_panel(&fixture()));
    }

    #[test]
    fn same_panel_emits_once_after_two_samples() {
        let mut d = Detector::new(&GENSHIN);
        let panel = fixture();
        assert!(d.observe(&panel).is_none());
        assert!(d.observe(&panel).is_some());
        assert!(d.observe(&panel).is_none());
        assert!(d.observe(&panel).is_none());
    }

    #[test]
    fn changed_panel_emits_again() {
        let mut d = Detector::new(&GENSHIN);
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
        let mut d = Detector::new(&GENSHIN);
        let a = fixture();
        let b = altered_fixture();
        assert!(d.observe(&a).is_none());
        assert!(d.observe(&b).is_none());
        assert!(d.observe(&a).is_none());
        assert!(d.observe(&a).is_some());
    }

    #[test]
    fn non_item_header_never_emits() {
        let mut d = Detector::new(&GENSHIN);
        let blank = RgbaImage::from_pixel(503, 849, Rgba([40, 40, 40, 255]));
        for _ in 0..4 {
            assert!(d.observe(&blank).is_none());
        }
    }

    #[test]
    fn reset_allows_the_same_panel_again() {
        let mut d = Detector::new(&GENSHIN);
        let panel = fixture();
        d.observe(&panel);
        assert!(d.observe(&panel).is_some());
        d.reset();
        d.observe(&panel);
        assert!(d.observe(&panel).is_some());
    }
}
