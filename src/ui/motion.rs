//! How the window gets from one state to the next. What's drawn asks for a value by name; when the value it wants changes, it gets there smoothly.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum Ease {
    /// Quick to answer, slow to arrive.
    Out,
    /// Gone faster and faster.
    In,
    /// Goes a little too far and locks in.
    Lock,
}

#[derive(Clone, Copy)]
struct Track {
    from: f32,
    to: f32,
    start: Instant,
    ms: u16,
    ease: Ease,
}

impl Track {
    fn at(&self, now: Instant) -> f32 {
        let t = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 / f32::from(self.ms).max(0.001);
        if t >= 1.0 || self.ms == 0 {
            return self.to;
        }
        let p = match self.ease {
            Ease::Out => 1.0 - (1.0 - t).powi(4),
            Ease::In => t.powi(3),
            Ease::Lock => 1.0 + 2.4 * (t - 1.0).powi(3) + 1.4 * (t - 1.0).powi(2),
        };
        self.from + (self.to - self.from) * p
    }
}

/// One thing taking another's place.
#[derive(Clone, Copy)]
pub struct Turn {
    pub old: usize,
    pub new: usize,
    /// How far along, 0 to 1.
    pub p: f32,
}

pub struct Motion {
    tracks: RefCell<HashMap<u64, Track>>,
    turns: RefCell<HashMap<u64, (usize, usize)>>,
    pub now: Cell<Instant>,
    /// Something asked for in this picture is still on its way.
    pub moving: Cell<bool>,
    /// Everything is where it should be at once: no animations, or the window was just resized.
    pub still: Cell<bool>,
}

fn name(key: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    h.finish()
}

impl Motion {
    pub fn new() -> Motion {
        Motion { tracks: RefCell::default(), turns: RefCell::default(), now: Cell::new(Instant::now()), moving: Cell::new(false), still: Cell::new(false) }
    }

    /// The first time it's asked for, it comes from `first`.
    pub fn go(&self, key: impl Hash, first: f32, to: f32, ms: u16, ease: Ease) -> f32 {
        let now = self.now.get();
        let mut tracks = self.tracks.borrow_mut();
        let t = tracks.entry(name(key)).or_insert(Track { from: first, to: first, start: now, ms: 0, ease });
        if t.to != to {
            *t = Track { from: t.at(now), to, start: now, ms, ease };
        }
        if self.still.get() {
            t.ms = 0;
        }
        if now.saturating_duration_since(t.start) < Duration::from_millis(t.ms.into()) {
            self.moving.set(true);
        }
        t.at(now)
    }

    /// Goes to a new place. The first place is no move.
    pub fn slide(&self, key: impl Hash, to: f32, ms: u16) -> f32 {
        self.go(key, to, to, ms, Ease::Out)
    }

    /// How much of something is there, 0 to 1. It leaves faster than it comes.
    pub fn shown(&self, key: impl Hash, on: bool, ms: u16) -> f32 {
        self.go(key, 0.0, f32::from(on), if on { ms } else { ms * 11 / 20 }, if on { Ease::Out } else { Ease::In })
    }

    /// Both ends of a highlight on its way. The one in front runs ahead.
    pub fn span(&self, key: impl Hash, a: f32, b: f32) -> (f32, f32) {
        let key = name(key);
        let ahead = self.tracks.borrow().get(&name((key, 0))).is_some_and(|t| a > t.to);
        let (l, r) = if ahead { (260, 130) } else { (130, 260) };
        (self.slide((key, 0), a, l), self.slide((key, 1), b, r))
    }

    /// Which of several is there now, and which one it's replacing. The first is just there.
    pub fn turn(&self, key: impl Hash, now: usize, ms: u16) -> Turn {
        let key = name(key);
        let mut turns = self.turns.borrow_mut();
        let t = turns.entry(key).or_insert((now, now));
        if t.1 != now {
            *t = (t.1, now);
            self.forget(("turn", key));
        }
        let (old, new) = *t;
        let p = if old == new { 1.0 } else { self.go(("turn", key), 0.0, 1.0, ms, Ease::Out) };
        if p >= 1.0 {
            *t = (new, new);
        }
        Turn { old, new, p }
    }

    /// How much of something that passes is over, 0 to 1. None once it is, or if it never was.
    pub fn since(&self, at: Option<Instant>, ms: u16) -> Option<f32> {
        let t = self.now.get().saturating_duration_since(at?).as_secs_f32() * 1000.0 / f32::from(ms);
        let on = t < 1.0 && !self.still.get();
        if on {
            self.moving.set(true);
        }
        on.then_some(t)
    }

    /// Goes round and round, 0 to 1, for as long as it's asked for.
    pub fn round(&self, since: Instant, ms: u16) -> f32 {
        if self.still.get() {
            return 0.0;
        }
        self.moving.set(true);
        (self.now.get().saturating_duration_since(since).as_secs_f32() * 1000.0 / f32::from(ms)).fract()
    }

    /// Forgets something, so it can come again.
    pub fn forget(&self, key: impl Hash) {
        self.tracks.borrow_mut().remove(&name(key));
    }

    /// Forgets where the DPI levels from this one on were.
    pub fn forget_levels(&self, from: usize) {
        (from..crate::model::MAX_LEVELS).for_each(|i| ["level", "level at"].into_iter().for_each(|k| self.forget((k, i))));
    }

    /// Whether something is all there.
    pub fn there(&self, key: impl Hash) -> bool {
        self.tracks.borrow().get(&name(key)).is_some_and(|t| t.at(self.now.get()) >= 1.0)
    }
    /// Which of several was there last.
    pub fn last(&self, key: impl Hash) -> Option<usize> {
        self.turns.borrow().get(&name(key)).map(|t| t.1)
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
    fn the_front_of_a_highlight_runs_ahead_both_ways() {
        let (m, t0) = (Motion::new(), Instant::now());
        at(&m, t0, 0);
        m.span("a", 0.0, 50.0);
        m.span("a", 100.0, 150.0);
        at(&m, t0, 40);
        let (l, r) = m.span("a", 100.0, 150.0);
        assert!(r - l > 60.0, "{l} {r}");
        at(&m, t0, 500);
        assert_eq!(m.span("a", 100.0, 150.0), (100.0, 150.0));
        m.span("a", 0.0, 50.0);
        at(&m, t0, 540);
        let (l, r) = m.span("a", 0.0, 50.0);
        assert!(r - l > 60.0, "{l} {r}");
    }

    #[test]
    fn one_thing_takes_anothers_place_once() {
        let (m, t0) = (Motion::new(), Instant::now());
        at(&m, t0, 0);
        assert_eq!(m.turn("a", 2, 200).p, 1.0);
        assert!(!m.moving.get());
        let t = m.turn("a", 0, 200);
        assert_eq!((t.old, t.new, t.p), (2, 0, 0.0));
        at(&m, t0, 250);
        let t = m.turn("a", 0, 200);
        assert_eq!((t.new, t.p), (0, 1.0));
        m.still.set(true);
        assert_eq!(m.turn("a", 1, 200).p, 1.0);
        assert!(!m.moving.get() && m.since(Some(t0), 5000).is_none());
    }
}
