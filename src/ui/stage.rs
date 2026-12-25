//! The mouse on its floor: what of it stands out, how it's lit, and how it gets from one state to the next.
//! It lives by itself: while only this moves, nothing else in the window is drawn anew.

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::{Action, shader};
use iced::{Color, Event, Point, Rectangle, mouse, window};

use super::Message;
use super::draw::bounds;
use super::gpu::Shot;
use super::intro::PARTS;
use crate::model::{Fx, rgb};
use crate::picture::{Film, SIZE, shape};

/// When the things the mouse answers to last happened.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Beat {
    pub saved: Option<Instant>,
    pub profile: Option<Instant>,
    pub level: Option<Instant>,
    /// A button got an action, and where that came from.
    pub bound: Option<(u8, Point, Instant)>,
}
/// How long an action is on its way to its button, in seconds. The part locks in when it arrives.
pub const FLIES: f32 = 0.2;
/// After this nothing of any of them is left to see.
const OVER: f32 = 2.4;
const NEVER: f32 = 99.0;
/// Where the shadow falls when the pointer is elsewhere, in the picture's pixels.
const SUN: [f32; 2] = [62.0, 104.0];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    /// None is every colour.
    pub colour: Option<Color>,
    pub strength: f32,
    pub fx: Fx,
    /// One round of the effect.
    pub secs: f32,
}

/// How one part should be: how far out, how much of the highlight's colour, how lit.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Part {
    pub lift: f32,
    pub tint: f32,
    pub light: f32,
}

pub struct Stage {
    pub film: Arc<Film>,
    /// Where the picture is in the window, and how big.
    pub place: (Point, f32),
    pub slab: Rectangle,
    pub accent: Color,
    pub lamps: [Lamp; 2],
    pub parts: [Part; 9],
    /// The wheel is pushed to the left, -1, or to the right.
    pub tilt: f32,
    /// An action is being dragged: the mouse comes apart to take it.
    pub open: bool,
    pub beat: Beat,
    pub saving: bool,
    pub there: f32,
    pub still: bool,
}

/// Something on a spring.
#[derive(Debug, Clone, Copy, Default)]
struct Spring {
    at: f32,
    speed: f32,
}

impl Spring {
    /// Pulls it on. `loose` below 1 lets it swing past a little. Tells whether it still moves.
    fn pull(&mut self, to: f32, by: f32, stiff: f32, loose: f32) -> bool {
        // In small steps, or a slow picture would throw it off.
        let n = (by / 0.004).ceil().max(1.0);
        for _ in 0..n as usize {
            self.speed += ((to - self.at) * stiff - self.speed * 2.0 * stiff.sqrt() * loose) * by / n;
            self.at += self.speed * by / n;
        }
        let rests = (self.at - to).abs() < 0.002 && self.speed.abs() < 0.02;
        if rests {
            *self = Spring { at: to, speed: 0.0 };
        }
        !rests
    }
}

/// How it is right now.
#[derive(Default)]
pub struct Life {
    last: Option<Instant>,
    time: f32,
    /// The pointer in the window, and the light that follows it.
    aim: Option<Point>,
    hand: [f32; 2],
    near: f32,
    parts: [[Spring; 3]; 9],
    apart: Spring,
    tilt: Spring,
    lamps: [[f32; 4]; 2],
    was: [[f32; 4]; 2],
    profile: Option<Instant>,
    busy: f32,
}

fn since(at: Option<Instant>, now: Instant) -> f32 {
    at.map_or(NEVER, |a| now.saturating_duration_since(a).as_secs_f32())
}

impl Life {
    /// Goes on to `now` and tells whether there's more to come.
    fn step(&mut self, s: &Stage, now: Instant) -> bool {
        let first = self.last.is_none();
        // After a rest the first picture isn't a jump.
        let by = self.last.map_or(0.0, |l| now.saturating_duration_since(l).as_secs_f32().min(1.0 / 30.0));
        self.last = Some(now);
        self.time += by;
        let still = s.still || first;
        let near = |a: &mut f32, to: f32, speed: f32| {
            *a += (to - *a) * if still { 1.0 } else { 1.0 - (-by * speed).exp() };
            let rests = (*a - to).abs() < 0.002;
            if rests {
                *a = to;
            }
            !rests
        };
        let pull = |a: &mut Spring, to: f32, stiff: f32, loose: f32| {
            if still {
                *a = Spring { at: to, speed: 0.0 };
                return false;
            }
            a.pull(to, by, stiff, loose)
        };

        let mut more = false;
        for (p, want) in self.parts.iter_mut().zip(s.parts) {
            more |= pull(&mut p[0], want.lift, 700.0, 0.55);
            more |= pull(&mut p[1], want.tint, 900.0, 1.0);
            more |= pull(&mut p[2], want.light, 900.0, 1.0);
        }
        more |= pull(&mut self.apart, f32::from(s.open), 260.0, 0.62);
        more |= pull(&mut self.tilt, s.tilt, 600.0, 0.6);
        more |= near(&mut self.busy, f32::from(s.saving && !s.still), 9.0) || self.busy > 0.0;

        // The light follows the pointer softly, and comes on where the pointer comes in.
        if let Some(p) = self.aim.filter(|_| !s.still) {
            let to = [(p.x - s.place.0.x) / s.place.1, (p.y - s.place.0.y) / s.place.1];
            if self.near < 0.01 {
                self.hand = to;
            }
            let mut on = false;
            for (h, to) in self.hand.iter_mut().zip(to) {
                *h += (to - *h) * (1.0 - (-by * 11.0).exp());
                on |= (*h - to).abs() > 0.5;
            }
            more |= on;
        }
        more |= near(&mut self.near, f32::from(self.aim.is_some() && !s.still), 7.0);

        // Another profile: its light runs over the mouse and leaves the new colours behind.
        let turned = self.profile != s.beat.profile;
        if turned {
            (self.profile, self.was) = (s.beat.profile, self.lamps);
        }
        for (z, l) in s.lamps.iter().enumerate() {
            let round = self.time / l.secs.max(0.1);
            let c = match l.fx {
                Fx::Cycle if !s.still => rgb([(round + z as f32 * 0.04).fract(), 0.85, 1.0]),
                _ => l.colour.map_or([1.0; 3], |c| [c.r, c.g, c.b]),
            };
            let breath = if l.fx == Fx::Breathe && !s.still { 0.05 + 0.95 * (round * std::f32::consts::PI).sin().powi(2) } else { 1.0 };
            for (a, to) in self.lamps[z].iter_mut().zip([c[0], c[1], c[2], l.strength * breath]) {
                if turned {
                    *a = to;
                }
                more |= near(a, to, 16.0) && !(l.fx.moves() && !s.still);
            }
        }
        let b = &s.beat;
        more |= !s.still && [b.saved, b.profile, b.level, b.bound.map(|b| b.2)].into_iter().any(|t| since(t, now) < OVER);
        more
    }

    fn values(&self, s: &Stage, size: iced::Size) -> Vec<[f32; 4]> {
        let now = self.last.unwrap_or_else(Instant::now);
        let age = |t: Option<Instant>| if s.still { NEVER } else { since(t, now) };
        // The nearer the pointer's light, the longer the shadow it throws to the other side.
        let sun = [0, 1].map(|i| {
            let middle = [SIZE.0 as f32 * 0.55, SIZE.1 as f32 * 0.5][i];
            // It turns with the pointer but never hides behind the mouse.
            SUN[i] + ((middle - self.hand[i]) * 0.11).clamp([-105.0, -38.0][i], [75.0, 46.0][i]) * self.near
        });
        let every = s.lamps.map(|l| f32::from(l.colour.is_none() && s.still));
        let (bound, spot) = s.beat.bound.map_or((None, Point::ORIGIN), |(b, _, t)| (Some(t), bounds(shape(b)).center()));
        let ages = [age(s.beat.saved), age(s.beat.profile), age(s.beat.level), age(bound)];
        let mut out = vec![
            [size.width, size.height, self.time, 0.0],
            [s.place.0.x, s.place.0.y, s.place.1, s.there],
            [s.slab.x, s.slab.y, s.slab.x + s.slab.width, s.slab.y + s.slab.height],
            [self.hand[0], self.hand[1], self.near, self.busy],
            [sun[0], sun[1], every[0], every[1]],
            [s.accent.r, s.accent.g, s.accent.b, 1.0],
            self.lamps[0],
            self.lamps[1],
            self.was[0],
            self.was[1],
            ages,
            [spot.x, spot.y, 0.0, 0.0],
        ];
        for b in 0..9u8 {
            let [lift, tint, light] = self.parts[b as usize].map(|p| p.at);
            let away = PARTS.iter().find(|p| p.0 == b).map_or([0.0; 2], |p| p.1);
            // The part an action flies to reaches for it, and locks in as it lands.
            let mine = s.beat.bound.is_some_and(|x| if x.0 > 8 { b == 2 } else { b == x.0 });
            let (reach, flash) = match ages[3] {
                t if mine && t < FLIES => ((t / FLIES * std::f32::consts::FRAC_PI_2).sin(), 0.0),
                t if mine => ((1.0 - (t - FLIES) / 0.09).max(0.0).powi(2), (-(t - FLIES) / 0.16).exp()),
                _ => (0.0, 0.0),
            };
            let out_ = lift * 0.034 + self.apart.at * 0.19 + reach * 0.06;
            let up = lift + self.apart.at * 0.7 + reach * 0.8;
            let r = bounds(shape(b));
            let side = if b == 2 { self.tilt.at } else { 0.0 };
            out.push([away[0] * out_ + side * 9.0, away[1] * out_ - up * 6.0 + side * 4.0, up, tint]);
            out.push([r.x, r.y, r.x + r.width, r.y + r.height]);
            out.push([light, flash, side, 0.0]);
        }
        out
    }
}

impl shader::Program<Message> for Stage {
    type State = Life;
    type Primitive = Shot;

    fn update(&self, life: &mut Life, event: &Event, _: Rectangle, _: mouse::Cursor) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => life.aim = Some(*position),
            Event::Mouse(mouse::Event::CursorLeft) => life.aim = None,
            Event::Window(window::Event::RedrawRequested(now)) => {
                if life.step(self, *now) {
                    return Some(Action::request_redraw());
                }
                // A light that only breathes needs fewer pictures.
                let slow = !self.still && self.lamps.iter().any(|l| l.fx.moves() && l.strength > 0.0);
                return slow.then(|| Action::request_redraw_at(*now + Duration::from_millis(33)));
            }
            _ => return None,
        }
        (!self.still).then(Action::request_redraw)
    }

    fn draw(&self, life: &Life, _: mouse::Cursor, b: Rectangle) -> Shot {
        Shot { film: self.film.clone(), show: 0, values: life.values(self, b.size()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> Stage {
        let lamp = Lamp { colour: Some(Color::WHITE), strength: 1.0, fx: Fx::Fixed, secs: 1.0 };
        Stage { film: crate::picture::Picture::new().film(), place: (Point::ORIGIN, 1.0), slab: Rectangle::default(), accent: Color::WHITE, lamps: [lamp; 2], parts: Default::default(), tilt: 0.0, open: false, beat: Beat::default(), saving: false, there: 1.0, still: false }
    }
    /// Pictures until it rests, 10 ms apart.
    fn rests(life: &mut Life, s: &Stage, now: &mut Instant) -> usize {
        (0..1000).position(|_| { *now += Duration::from_millis(10); !life.step(s, *now) }).expect("it never rests")
    }

    #[test]
    fn a_part_comes_out_swings_a_little_and_rests() {
        let (mut s, mut life, mut now) = (stage(), Life::default(), Instant::now());
        assert_eq!(rests(&mut life, &s, &mut now), 0, "it starts where it belongs");
        s.parts[4].lift = 1.0;
        let mut most = 0.0f32;
        for _ in 0..200 {
            now += Duration::from_millis(10);
            let more = life.step(&s, now);
            most = most.max(life.parts[4][0].at);
            if !more { break; }
        }
        assert!(life.parts[4][0].at == 1.0 && most > 1.02 && most < 1.3, "{most}");
        // Even with pictures far apart it doesn't fly off.
        s.parts[4].lift = 0.0;
        for _ in 0..60 {
            now += Duration::from_millis(400);
            life.step(&s, now);
            assert!(life.parts[4][0].at.abs() < 1.3);
        }
        assert_eq!(life.parts[4][0].at, 0.0);
    }

    #[test]
    fn everything_that_happens_comes_to_rest_and_a_breathing_light_counts_as_rest() {
        let (mut s, mut life, mut now) = (stage(), Life::default(), Instant::now());
        life.step(&s, now);
        s.beat = Beat { saved: Some(now), profile: Some(now), level: Some(now), bound: Some((9, Point::ORIGIN, now)) };
        life.aim = Some(Point::new(300.0, 200.0));
        assert!(rests(&mut life, &s, &mut now) < 300);
        s.lamps[0].fx = Fx::Breathe;
        assert!(rests(&mut life, &s, &mut now) < 5);
        let a = life.lamps[0][3];
        for _ in 0..12 { now += Duration::from_millis(33); life.step(&s, now); }
        assert!((life.lamps[0][3] - a).abs() > 0.1, "it breathes");
    }

    #[test]
    fn without_animations_nothing_moves() {
        let (mut s, mut life, mut now) = (stage(), Life::default(), Instant::now());
        s.still = true;
        life.step(&s, now);
        s.parts[1] = Part { lift: 1.0, tint: 1.0, light: 1.0 };
        s.beat.profile = Some(now);
        s.lamps[0] = Lamp { colour: None, fx: Fx::Cycle, ..s.lamps[0] };
        s.saving = true;
        life.aim = Some(Point::new(300.0, 200.0));
        assert_eq!(rests(&mut life, &s, &mut now), 0);
        assert_eq!((life.parts[1][0].at, life.near, life.busy), (1.0, 0.0, 0.0));
        assert_eq!(life.values(&s, iced::Size::new(9.0, 9.0))[4][2], 1.0, "every colour side by side");
    }
}
