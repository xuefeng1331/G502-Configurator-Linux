//! How the window moves. Anything drawn asks for a value by name; when what it asks for changes, it gets there smoothly.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// How long words take to leave. The next ones wait for that.
pub const WORDS: u16 = 60;
pub const FAST: u16 = 100;
pub const SOFT: u16 = 150;
pub const ENTER: u16 = 200;
pub const GLIDE: u16 = 300;

/// The desktop's own "no animations" setting.
static SYSTEM_STILL: LazyLock<bool> = LazyLock::new(|| {
    !cfg!(test)
        && std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "enable-animations"]).output().is_ok_and(|o| o.stdout.starts_with(b"false"))
});

pub fn system_still() -> bool {
    *SYSTEM_STILL
}

#[derive(Clone, Copy)]
struct Track {
    from: f32,
    to: f32,
    start: Instant,
    wait: u16,
    ms: u16,
    /// Speeding up on the way out, slowing down on the way in.
    leaving: bool,
}

impl Track {
    fn at(&self, now: Instant) -> f32 {
        let t = if self.ms == 0 { 1.0 } else { ((now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 - f32::from(self.wait)) / f32::from(self.ms)).clamp(0.0, 1.0) };
        let p = if self.leaving { t.powi(3) } else { 1.0 - (1.0 - t).powi(4) };
        if t >= 1.0 { self.to } else { self.from + (self.to - self.from) * p }
    }
    fn moving(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) < Duration::from_millis(u64::from(self.wait + self.ms))
    }
}

pub struct Motion {
    tracks: RefCell<HashMap<u64, Track>>,
    pub now: Cell<Instant>,
    /// Something asked for this frame is still on its way.
    pub moving: Cell<bool>,
    /// Only a light on the mouse is changing: fewer pictures a second will do.
    pub slow: Cell<bool>,
    /// Less motion: moves happen at once, fades stay short.
    pub still: Cell<bool>,
    /// The window was resized: everything is where it should be at once.
    pub jump: Cell<bool>,
}

impl Motion {
    pub fn new() -> Motion {
        Motion { tracks: RefCell::default(), now: Cell::new(Instant::now()), moving: Cell::new(false), slow: Cell::new(false), still: Cell::new(false), jump: Cell::new(false) }
    }

    fn track(&self, key: impl Hash, first: f32, to: f32, (wait, ms): (u16, u16), leaving: bool) -> f32 {
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        let now = self.now.get();
        let mut tracks = self.tracks.borrow_mut();
        let t = tracks.entry(h.finish()).or_insert(Track { from: first, to: first, start: now, wait: 0, ms: 0, leaving });
        if t.to != to {
            *t = Track { from: t.at(now), to, start: now, wait, ms, leaving };
        }
        if self.jump.get() {
            (t.wait, t.ms) = (0, 0);
        }
        if t.moving(now) {
            self.moving.set(true);
        }
        t.at(now)
    }

    /// Goes to a new place. The first place is no move.
    pub fn slide(&self, key: impl Hash, to: f32, ms: u16) -> f32 {
        self.track(key, to, to, (0, if self.still.get() { 0 } else { ms }), false)
    }

    /// Fades to a new strength or colour.
    pub fn fade(&self, key: impl Hash, to: f32, ms: u16) -> f32 {
        self.track(key, to, to, (0, if self.still.get() { ms.min(FAST) } else { ms }), false)
    }

    /// Arrives in 200 ms, leaves in 150: how far in it is, 0 to 1.
    pub fn shown(&self, key: impl Hash, on: bool) -> f32 {
        let ms = if on { ENTER } else { SOFT };
        self.track(key, if on { 1.0 } else { 0.0 }, if on { 1.0 } else { 0.0 }, (0, if self.still.get() { FAST } else { ms }), !on)
    }

    /// The same for the words on it: they leave before anything else does and come once the old ones are gone, so the words of two menus never mix.
    pub fn words(&self, key: impl Hash, on: bool) -> f32 {
        let to = if on { 1.0 } else { 0.0 };
        self.track(("words", key), to, to, if on { (WORDS, if self.still.get() { FAST } else { ENTER } - WORDS) } else { (0, WORDS) }, false)
    }

    /// The same, but it also arrives the first time it's asked for.
    pub fn arrives(&self, key: impl Hash, ms: u16) -> f32 {
        self.track(key, 0.0, 1.0, (0, if self.still.get() { FAST } else { ms }), false)
    }

    /// Forgets something, so it can arrive again.
    pub fn forget(&self, key: impl Hash) {
        let mut h = DefaultHasher::new();
        key.hash(&mut h);
        self.tracks.borrow_mut().remove(&h.finish());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(m: &Motion, t0: Instant, ms: u64) {
        m.now.set(t0 + Duration::from_millis(ms));
        m.moving.set(false);
    }

    #[test]
    fn a_move_turned_round_does_not_jump() {
        let (m, t0) = (Motion::new(), Instant::now());
        at(&m, t0, 0);
        assert_eq!(m.slide("a", 10.0, 300), 10.0, "the first place is no move");
        assert!(!m.moving.get());
        assert_eq!(m.slide("a", 110.0, 300), 10.0);
        assert!(m.moving.get());
        at(&m, t0, 80);
        let half = m.slide("a", 110.0, 300);
        assert!(half > 40.0 && half < 110.0);
        assert!((m.slide("a", 10.0, 300) - half).abs() < 0.01);
        at(&m, t0, 400);
        assert_eq!(m.slide("a", 10.0, 300), 10.0);
        assert!(!m.moving.get());
    }

    #[test]
    fn less_motion_never_moves_and_only_fades_briefly() {
        let (m, t0) = (Motion::new(), Instant::now());
        m.still.set(true);
        at(&m, t0, 0);
        m.slide("a", 0.0, 300);
        assert_eq!(m.slide("a", 50.0, 300), 50.0);
        m.shown("b", false);
        assert_eq!(m.shown("b", true), 0.0);
        at(&m, t0, 101);
        assert_eq!(m.shown("b", true), 1.0);
    }
}
