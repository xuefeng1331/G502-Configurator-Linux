//! Draws the window: the mouse and its labels, the five menus, the settings and what lies over them.

use std::hash::Hash;
use std::sync::atomic::Ordering;
use std::time::Duration;

use iced::mouse::Interaction::{Crosshair, Grab, Pointer, ResizingHorizontally, Text};
use iced::{Color, Font, Point, Rectangle, Vector};

use super::draw::{BODY, BOLD, INK, MEDIUM, Pen, Scene, Side, Veil, along, bounds, cut, fit, lean, rect, slice, square, width, wrap};
use super::gpu::{LIVE, Shot};
use super::motion::{Ease, Motion};
use super::stage::{FLIES, Lamp, Part, Stage};
use super::{ACCENTS, APPS, App, GROUNDS, Id, LIST, Link, NEWS, PAGE, Popup, STEPS, Take, area, frame};
use crate::codes;
use crate::model::{Act, BUTTONS, Fx, MAX_LEVELS, MAX_PROFILES, Play, RATES, Step, dpi_at, rgb_of};
use crate::picture::{lamp_area, shape};
use crate::settings::{Menu, SIZES, VERSION, releases};
use crate::worker::WHOLE;

/// How a label's line leaves it: straight down or up, or sideways to a lane.
#[derive(Clone, Copy)]
enum Way {
    Down,
    Up,
    Right(f32),
    Left(f32),
}
/// For each button: its label's corner in the 648 by 540 frame, where its line ends on the picture, and the way there.
const LABELS: [([f32; 2], [f32; 2], Way); 11] = [
    ([8.0, 492.0], [372.0, 440.0], Way::Up),
    ([8.0, 152.0], [225.0, 335.0], Way::Down),
    ([62.0, 56.0], [404.0, 250.0], Way::Right(211.0)),
    ([498.0, 396.0], [948.0, 262.0], Way::Up),
    ([498.0, 444.0], [822.0, 352.0], Way::Left(487.0)),
    ([498.0, 492.0], [760.0, 480.0], Way::Left(474.0)),
    ([308.0, 492.0], [690.0, 335.0], Way::Up),
    ([158.0, 492.0], [520.0, 432.0], Way::Up),
    ([262.0, 8.0], [618.0, 108.0], Way::Down),
    ([35.0, 104.0], [361.0, 235.0], Way::Right(184.0)),
    ([89.0, 8.0], [480.0, 288.0], Way::Right(238.0)),
];
/// Over the question whether the background part should run.
const NEEDS: &str = "That needs the app to keep running";
const TAN: f32 = 0.554;
/// Across the slant everything here has, and nearly straight down.
const SIDE: Vector = Vector::new(0.8747, -0.4846);
const DOWN: Vector = Vector::new(0.17, 0.9854);
const RED: Color = Color::from_rgb8(0xE2, 0x4B, 0x3C);

#[derive(Clone, Copy)]
struct Skin {
    ground: Color,
    plate: Color,
    plate2: Color,
    plate3: Color,
    well: Color,
    ink: Color,
    muted: Color,
    steel: [Color; 2],
    accent: Color,
    /// Words on the accent.
    on: Color,
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let m = |a: f32, b: f32| a + (b - a) * t;
    Color { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }
}
fn clear(c: Color, a: f32) -> Color {
    Color { a, ..c }
}
pub fn hsv(h: f32, s: f32, v: f32) -> Color {
    let [r, g, b] = crate::model::rgb([h, s, v]);
    Color::from_rgb(r, g, b)
}
fn bytes(c: Color) -> [u8; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
}

/// Where a shape begins and ends along a direction.
fn ends(way: Vector, shape: &[Point]) -> (f32, f32) {
    shape.iter().map(|&p| along(way, p)).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)))
}

struct Ui<'a> {
    app: &'a App,
    m: &'a Motion,
    k: Skin,
    pen: Pen,
}

/// How strong a button's words are while it can't be used.
pub const OFF_INK: f32 = 0.38;

impl App {
    /// The highlight: one of the fixed colours, or the logo's, light enough to read on.
    pub fn accent(&self) -> Color {
        ACCENTS.get(self.set.accent).map_or_else(
            || {
                let [h, s, _] = self.doc.profiles[self.cur].light[0].hsv;
                hsv(h, s * 0.62, 1.0)
            },
            |a| a.1,
        )
    }

    fn skin(&self) -> Skin {
        let [ground, plate, plate2, plate3, well, ink, muted, s0, s1] = GROUNDS[self.set.ground].1;
        Skin { ground, plate, plate2, plate3, well, ink, muted, steel: [s0, s1], accent: self.accent(), on: Color::from_rgb8(0x1A, 0x1C, 0x1F) }
    }

    /// A light's colour on the picture and how strong it is. None is every colour.
    fn lamp(&self, z: usize) -> (Option<Color>, f32) {
        let l = self.doc.profiles[self.cur].light[z];
        // On the mouse even dark colours glow, so the picture is brighter than the number.
        let [h, s, v] = l.hsv;
        let colour = (l.fx != Fx::Cycle).then(|| hsv(h, s, 0.25 + 0.75 * v.powf(0.3)));
        (colour, if l.fx == Fx::Off { 0.0 } else { f32::from(l.bright) / 100.0 * 0.75 + 0.25 })
    }

    /// The loading screen as it is now.
    pub fn shot(&self) -> Shot {
        let (r, f) = frame(self.size, &self.set.open);
        let k = self.skin();
        let lamps = [0, 1].map(|z| {
            let (c, a) = self.lamp(z);
            (c.unwrap_or_else(|| hsv((self.intro.time * 0.6 + z as f32 * 0.3).fract(), 0.85, 1.0)), a)
        });
        self.intro.shot(self.pic.film(), self.size, (Point::new(r.x, r.y + 88.0 * f), 0.556 * f), [k.ground, k.steel[0], k.accent], lamps)
    }

    /// Whether a button is pointed at, on the mouse, by its label or with the keyboard.
    fn target(&self, b: u8) -> bool {
        self.over == Some(Id::Button(b)) || self.over == Some(Id::Tag(b)) || self.focus == Some(Id::Button(b))
    }

    /// The mouse as it should be now.
    pub fn stage(&self) -> Stage {
        let picking = self.is_open(Menu::Buttons);
        let part = |b: u8| {
            let (chosen, hot) = (picking && self.sel == Some(b), self.target(b));
            let held = matches!(self.press, Some((Id::Button(p) | Id::Tag(p), _)) if p == b);
            let drop = self.drag.is_some() && hot;
            Part {
                lift: if chosen || drop { 1.0 } else if hot { 0.6 } else { 0.0 } - if held { 0.75 } else { 0.0 },
                tint: f32::from(chosen || drop),
                light: f32::from(hot),
            }
        };
        let mut parts: [Part; 9] = std::array::from_fn(|b| part(b as u8));
        // Tilting the wheel moves the wheel.
        let mut tilt = 0.0;
        for (b, side) in [(9, -1.0), (10, 1.0)] {
            let p = part(b);
            if p.light + p.tint > 0.0 && (tilt == 0.0 || p.light > 0.0) {
                (parts[2], tilt) = (Part { lift: p.lift * 0.5, ..p }, side);
            }
        }
        let there = self.ready();
        let lamps = [0, 1].map(|z| {
            let l = self.doc.profiles[self.cur].light[z];
            let (colour, strength) = self.lamp(z);
            // Without power it's dark.
            Lamp { colour, strength: if there && self.link == Link::On { strength } else { 0.0 }, fx: l.fx, secs: f32::from(l.tenths) / 10.0 }
        });
        Stage {
            film: self.pic.film(),
            place: self.scene.place,
            slab: area(self.size),
            accent: self.accent(),
            lamps,
            parts,
            tilt,
            open: self.drag.is_some(),
            beat: self.beat,
            saving: self.status().0 == "Saving",
            there: if there { 1.0 } else { 0.3 },
            still: self.still(),
        }
    }

    fn is_open(&self, m: Menu) -> bool {
        self.ready() && self.set.open.contains(&m)
    }

    fn strip_open(&self) -> bool {
        Menu::ALL.into_iter().any(|m| m.at_bottom() && self.is_open(m))
    }

    /// Where the search field goes.
    pub fn search_at(&self) -> Option<Rectangle> {
        let a = area(self.size);
        // Until its menu is all there, a drawn one stands in for it.
        (self.is_open(Menu::Buttons) && self.popup.is_none() && self.motion.there("buttons")).then(|| rect(a.x + 16.0, a.y + 102.0, 230.0, 38.0))
    }
    /// Where the name field goes in the list under a profile or a macro.
    pub fn name_at(&self) -> Option<Rectangle> {
        self.popup.as_ref().is_some_and(Popup::named).then(|| {
            let r = self.popup_at();
            rect(r.x + 10.0, r.y + 10.0, r.width - 20.0, 38.0)
        })
    }

    /// Where a number is typed: over the chosen level's handle, or over the colour's code.
    pub fn typing_at(&self) -> Option<Rectangle> {
        let (id, _) = self.typing.as_ref()?;
        let r = self.spot(*id)?;
        Some(if *id == Id::Hex { r } else { rect(r.center_x() - 35.0, r.y, 70.0, r.height) })
    }

    /// Where the settings open: under their button.
    pub fn page_at(&self) -> Rectangle {
        Rectangle::new(Point::new(self.size.width - 10.0 - PAGE.width, 62.0), PAGE)
    }

    /// The profile tabs: where each is, and the end of the last.
    fn tabs(&self) -> (Vec<Rectangle>, f32) {
        let mut x = 10.0 + width("G502 Configurator", 19.0, BOLD) + 34.0;
        let room = (self.size.width - x - 470.0) / self.doc.profiles.len() as f32;
        let all = self.doc.profiles.iter().map(|p| {
            let w = (width(&p.name, 15.0, BOLD) + 72.0).min(room.max(84.0) + 18.0);
            let r = rect(x, 14.0, w, 44.0);
            x += w - 19.0;
            r
        });
        let all: Vec<_> = all.collect();
        (all, x)
    }

    /// The list that's open: beside what opened it, inside the window.
    fn popup_at(&self) -> Rectangle {
        let rows = self.rows();
        let (mut w, mut n) = (rows.iter().map(|r| width(r, 15.0, BODY)).fold(170.0, f32::max).min(380.0) + 48.0, rows.len());
        match self.popup {
            // It stays in its place while someone types.
            Some(Popup::Run(..)) => (w, n) = (340.0, APPS),
            Some(Popup::Background) => w = width(NEEDS, 15.0, BOLD) + 44.0,
            _ => {}
        }
        let tall = |n: usize| n as f32 * 36.0 + 20.0 + self.popup_head();
        let h = tall(n);
        let near = self.popup_near().unwrap_or(rect((self.size.width - w) / 2.0, (self.size.height + h) / 2.0, 0.0, 0.0));
        let y = if near.y < self.size.height / 2.0 { near.y + near.height + 8.0 } else { near.y - h - 8.0 };
        rect(near.x.min(self.size.width - w - 14.0).max(14.0), y.min(self.size.height - h - 14.0).max(14.0), w, tall(rows.len()))
    }
    /// What opened the list.
    fn popup_near(&self) -> Option<Rectangle> {
        match &self.popup {
            Some(Popup::Profile) => Some(self.tabs().0[self.cur]),
            Some(Popup::Macro) => self.spot(Id::Macro(self.mac)),
            Some(Popup::AddStep) => self.spot(Id::AddStep),
            Some(Popup::AddGame(_)) => self.spot(Id::AddGame),
            Some(Popup::Game(g)) => self.spot(Id::Game(*g)),
            Some(Popup::Run(b, _)) => self.spot(Id::Button(*b)),
            Some(Popup::Background) | None => None,
        }
    }
    fn popup_below(&self) -> bool {
        self.popup_near().is_none_or(|r| r.y < self.size.height / 2.0)
    }
    /// The room over a list's rows, for its text field or its question.
    fn popup_head(&self) -> f32 {
        match &self.popup {
            Some(p) if p.named() => 46.0,
            Some(Popup::Background) => 40.0,
            _ => 0.0,
        }
    }
    fn spot(&self, id: Id) -> Option<Rectangle> {
        self.scene.hit(&id).map(|h| bounds(&h.shape))
    }

    pub fn build(&self) -> Scene {
        let mut ui = Ui { app: self, m: &self.motion, k: self.skin(), pen: Pen::new(self.size) };
        ui.ground();
        ui.come("header", !self.film(), 460, SIDE, &square(rect(0.0, 0.0, self.size.width, 71.0)), |ui| ui.header());
        if self.ready() {
            ui.bar();
        }
        ui.mouse();
        ui.pen.layer = 3;
        // Each menu comes from its own side.
        let a = area(self.size);
        ui.come("buttons", self.is_open(Menu::Buttons), 320, SIDE, &cut(rect(a.x, a.y, 262.0, a.height - 120.0), 14.0), |ui| ui.buttons());
        let lights = ui.lights_at();
        ui.come("lights", self.is_open(Menu::Lights), 320, SIDE * -1.0, &cut(lights, 14.0), |ui| ui.lights());
        // Over the lights, which make room for it only while it comes.
        ui.pen.layer = 4;
        ui.come("strip", self.strip_open(), 340, SIDE, &cut(ui.strip_at(), 14.0), |ui| ui.strip());
        if !self.ready() && self.stuck() {
            ui.come("gate", true, 320, SIDE, &square(a), |ui| ui.gate());
        } else {
            self.motion.forget("gate");
        }
        ui.pen.layer = 5;
        ui.come("page", self.page.is_some(), 260, DOWN, &cut(self.page_at(), 14.0), |ui| ui.settings());
        ui.pen.layer = 6;
        if !self.ready() && !self.stuck() {
            ui.loading();
        }
        ui.over();
        ui.pen.scene
    }
}

impl Ui<'_> {
    fn clipped(&mut self, to: Rectangle, draw: impl FnOnce(&mut Ui)) {
        // The pen's state lives in the pen, so it's lent out for the while.
        let mut pen = std::mem::replace(&mut self.pen, Pen::new(self.app.size));
        pen.clipped(to, |p| {
            std::mem::swap(&mut self.pen, p);
            draw(self);
            std::mem::swap(&mut self.pen, p);
        });
        self.pen = pen;
    }

    fn veiled(&mut self, v: Veil, draw: impl FnOnce(&mut Ui)) {
        let mut pen = std::mem::replace(&mut self.pen, Pen::new(self.app.size));
        pen.veiled(v, |p| {
            std::mem::swap(&mut self.pen, p);
            draw(self);
            std::mem::swap(&mut self.pen, p);
        });
        self.pen = pen;
    }

    /// Something comes or goes behind an edge of light that runs over its place.
    fn come(&mut self, key: impl Hash, on: bool, ms: u16, way: Vector, shape: &[Point], draw: impl FnOnce(&mut Ui)) {
        let p = self.m.shown(key, on, ms);
        if p >= 1.0 {
            return draw(self);
        }
        if on || p > 0.0 {
            let (a, b) = ends(way, shape);
            let to = a + (b - a + INK) * p;
            // On the way out the words are gone before anything else is.
            let ink = if on { 1.0 } else { ((p - 0.93) / 0.07).max(0.0) };
            self.veiled(Veil { way, from: f32::MIN, to, ink, live: on }, draw);
            self.edge(shape, way, to, p);
        }
    }

    /// One thing takes another's place: the edge of light leaves the new one behind it.
    fn swap(&mut self, key: impl Hash, now: usize, shape: &[Point], draw: impl Fn(&mut Ui, usize)) {
        let t = self.m.turn(key, now, 300);
        if t.p >= 1.0 {
            return draw(self, now);
        }
        let way = if t.new > t.old { SIDE } else { SIDE * -1.0 };
        let (a, b) = ends(way, shape);
        let at = a + (b - a + INK) * t.p;
        self.veiled(Veil { way, from: at, to: f32::MAX, ink: (1.0 - t.p * 1.6).max(0.0), live: false }, |ui| draw(ui, t.old));
        self.veiled(Veil { way, from: f32::MIN, to: at, ink: 1.0, live: true }, |ui| draw(ui, now));
        self.edge(shape, way, at, t.p);
    }

    /// A line of light across a shape, and its glow behind it. It fades as it arrives.
    fn edge(&mut self, shape: &[Point], way: Vector, at: f32, p: f32) {
        let put = |v: f32| shape[0] + way * (v - along(way, shape[0]));
        let (a, strong) = (self.k.accent, ((1.0 - p) * 6.0).min(1.0));
        self.pen.slope(slice(shape, way, at - 110.0, at), put(at - 110.0), put(at), &[(0.0, clear(a, 0.0)), (1.0, clear(a, 0.34 * strong))]);
        self.pen.fill(slice(shape, way, at - 2.5, at), clear(mix(a, Color::WHITE, 0.45), strong));
    }

    /// What a pressed control shows: light that spreads from there.
    fn touch(&mut self, id: Id, shape: &[Point]) {
        if let Some((_, p, at)) = self.app.tapped.filter(|e| e.0 == id)
            && let Some(t) = self.m.since(Some(at), 380)
        {
            let (a, b) = ends(SIDE, shape);
            let (o, w) = (along(SIDE, p), (b - a) * (1.0 - (1.0 - t).powi(3)));
            self.pen.fill(slice(shape, SIDE, o - w, o + w), clear(mix(self.k.accent, Color::WHITE, 0.4), 0.42 * (1.0 - t)));
        }
    }

    fn held(&self, id: Id) -> bool {
        self.app.press.is_some_and(|p| p.0 == id)
    }
    /// A pressed control gives way a little.
    fn sunk(&self, id: Id, r: Rectangle) -> Rectangle {
        r.shrink(1.8 * self.m.slide(("held", id), f32::from(self.held(id) && self.app.over == Some(id)), 90))
    }
    fn on(&self, key: impl Hash, on: bool) -> f32 {
        self.m.slide(("on", key), f32::from(on), 160)
    }
    /// Whether a control is pointed at. That only ever changes its colour: nothing on it moves, grows or shines.
    fn hot(&self, id: Id) -> f32 {
        self.m.slide(("hot", id), f32::from(self.app.over == Some(id) && self.app.drag.is_none()), 80)
    }
    fn left(&mut self, s: impl Into<String>, x: f32, y: f32, size: f32, font: Font, c: Color) {
        self.pen.words(s, x, y, size, font, c, Side::Left);
    }
    fn mid(&mut self, s: impl Into<String>, r: Rectangle, size: f32, font: Font, c: Color) {
        self.pen.words(s, r.center_x(), r.center_y(), size, font, c, Side::Middle);
    }

    /// A button with two cut corners.
    fn button(&mut self, r: Rectangle, id: Id, label: &str, live: bool) {
        let hot = if live { self.hot(id) } else { 0.0 };
        let a = OFF_INK + (1.0 - OFF_INK) * self.on(id, live);
        let b = self.sunk(id, r);
        self.pen.fill(cut(b, 8.0), clear(mix(self.k.plate2, self.k.plate3, hot), a));
        self.touch(id, &cut(b, 8.0));
        self.mid(label, r, 15.0, MEDIUM, clear(self.k.ink, a));
        if live {
            self.pen.hit(id, cut(r, 8.0), Pointer);
        }
    }

    /// Choices in a row or a grid.
    fn group(&mut self, items: &[(Rectangle, Id, String)], chosen: usize, leaning: bool, font: Font) {
        let form = |r: Rectangle| if leaning { lean(r) } else { square(r) };
        for (r, id, _) in items {
            let hot = self.hot(*id);
            self.pen.fill(form(*r), mix(self.k.plate2, self.k.plate3, hot));
            self.touch(*id, &form(*r));
            self.pen.hit(*id, form(*r), Pointer);
        }
        // Over its neighbours, which lean into it.
        let Some((r, first, _)) = items.get(chosen).map(|i| (i.0, items[0].1, 0)) else { return };
        let at = self.highlight(first, r);
        self.pen.fill(form(at), self.k.accent);
        self.touch(items[chosen].1, &form(at));
        for (r, _, label) in items {
            self.mid(label.clone(), *r, 15.0, font, mix(self.k.ink, self.k.on, under(at, *r)));
        }
    }
    /// The highlight on its way to a new place, stretched while it runs.
    fn highlight(&mut self, key: Id, to: Rectangle) -> Rectangle {
        let (l, r) = self.m.span(("light", key), to.x, to.x + to.width);
        rect(l, self.m.slide(("light y", key), to.y, 200), r - l, to.height)
    }
    /// The same, evenly across one line.
    fn choice(&mut self, r: Rectangle, items: &[(Id, &str)], chosen: usize) {
        let w = (r.width - 4.0 * (items.len() - 1) as f32) / items.len() as f32;
        let items: Vec<_> = items.iter().enumerate().map(|(i, (id, s))| (rect(r.x + i as f32 * (w + 4.0), r.y, w, r.height), *id, s.to_string())).collect();
        self.group(&items, chosen, false, BODY);
    }

    fn switch(&mut self, r: Rectangle, id: Id, label: &str, on: bool) {
        let hot = self.hot(id);
        self.left(label, r.x, r.center_y(), 15.0, BODY, self.k.ink);
        let t = rect(r.x + r.width - 46.0, r.center_y() - 11.0, 46.0, 22.0);
        let x = if on { 21.0 } else { 5.0 };
        // The knob stretches on its way and pulls the light in behind it. The same switch can be in two places at once.
        let (a, b) = self.m.span(("knob", id), x, x + 20.0);
        let p = ((a - 5.0) / 16.0).clamp(0.0, 1.0);
        self.pen.fill(lean(t), mix(self.k.plate2, self.k.plate3, 0.6 + 0.4 * hot));
        if p > 0.0 {
            let (from, to) = ends(SIDE, &lean(t));
            self.pen.fill(slice(&lean(t), SIDE, from, from + (to - from) * p), self.k.accent);
        }
        self.touch(id, &lean(t));
        self.pen.fill(lean(rect(t.x + a, t.y + 4.0, b - a, 14.0)), mix(self.k.ink, self.k.on, p));
        self.pen.hit(id, square(r), Pointer);
    }

    fn slider(&mut self, r: Rectangle, id: Id, label: &str, t: f32, value: String, ends: Option<[Color; 2]>) {
        self.left(label, r.x, r.center_y(), 15.0, BODY, self.k.ink);
        self.pen.words(value, r.x + r.width, r.center_y(), 15.0, BODY, self.k.ink, Side::Right);
        let b = rect(r.x + 88.0, r.center_y() - 3.0, r.width - 146.0, 6.0);
        // Under the hand it stays with the hand; anything else that moves it, it glides to.
        let t = self.m.slide(("slider", id), t, if self.held(id) { 0 } else { 260 });
        if let Some([from, to]) = ends {
            self.pen.slope(square(b), Point::new(b.x, b.y), Point::new(b.x + b.width, b.y), &[(0.0, from), (1.0, to)]);
        } else {
            self.pen.fill(square(b), self.k.well);
            self.pen.fill(square(rect(b.x, b.y, b.width * t, b.height)), self.k.accent);
        }
        let grow = 1.0 + 1.5 * self.on(id, self.held(id));
        let c = mix(self.k.accent, self.k.ink, 0.3 * self.hot(id));
        self.pen.fill(lean(rect(b.x + b.width * t - 9.0 - grow, b.center_y() - 8.0 - grow, 18.0 + 2.0 * grow, 16.0 + 2.0 * grow)), c);
        self.pen.hit(id, square(rect(b.x, r.y, b.width, r.height)), ResizingHorizontally);
    }

    fn close(&mut self, x: f32, y: f32, id: Id) {
        let c = mix(self.k.muted, self.k.ink, self.hot(id));
        for d in [1.0, -1.0] {
            self.pen.line(vec![Point::new(x - 5.0, y - 5.0 * d), Point::new(x + 5.0, y + 5.0 * d)], 1.8, c);
        }
        self.pen.hit(id, square(rect(x - 15.0, y - 15.0, 30.0, 30.0)), Pointer);
    }

    /// What lies on a panel can't fall through to the mouse.
    fn panel(&mut self, r: Rectangle, n: u8) {
        self.pen.fill(cut(r, 14.0), self.k.plate);
        self.pen.hit(Id::Panel(n), cut(r, 14.0), iced::mouse::Interaction::default());
    }

    fn ground(&mut self) {
        let (size, a) = (self.app.size, area(self.app.size));
        self.pen.fill(square(rect(0.0, 0.0, size.width, size.height)), self.k.ground);
        let (r, b, dx, dy) = (a.x + a.width, a.y + a.height, 150.0, 150.0 / TAN);
        let slab = vec![Point::new(a.x + dx, a.y), Point::new(r, a.y), Point::new(r, b - dy), Point::new(r - dx, b), Point::new(a.x, b), Point::new(a.x, a.y + dy)];
        self.pen.slope(slab, Point::new(a.x + a.width * 0.35, a.y), Point::new(a.x + a.width * 0.5, b), &[(0.0, self.k.steel[0]), (0.8, self.k.steel[1])]);
    }

    fn header(&mut self) {
        let app = self.app;
        self.left("G502 Configurator", 10.0, 36.0, 19.0, BOLD, self.k.ink);
        let (mut tabs, _) = app.tabs();
        // Only their widths move, and each starts where the one before it ends.
        let mut end = tabs[0].x;
        for (i, r) in tabs.iter_mut().enumerate() {
            *r = rect(end, r.y, self.m.slide(("tab", i), r.width, 240), r.height);
            end += r.width - 19.0;
        }
        (tabs.len()..MAX_PROFILES).for_each(|i| self.m.forget(("tab", i)));
        if app.ready() {
            self.profiles(&tabs, end);
        }
        self.state();
    }

    fn profiles(&mut self, tabs: &[Rectangle], end: f32) {
        let app = self.app;
        for (i, r) in tabs.iter().enumerate() {
            let hot = self.hot(Id::Profile(i));
            self.pen.fill(lean(*r), mix(self.k.plate, self.k.plate2, hot));
            self.touch(Id::Profile(i), &lean(*r));
            self.pen.hit(Id::Profile(i), lean(*r), Pointer);
        }
        let at = self.highlight(Id::Profile(0), tabs[app.cur]);
        self.pen.fill(lean(at), self.k.accent);
        self.touch(Id::Profile(app.cur), &lean(at));
        for (i, r) in tabs.iter().enumerate() {
            let name = fit(&app.doc.profiles[i].name, 15.0, BOLD, r.width - 58.0);
            self.mid(name, *r, 15.0, BOLD, mix(self.k.ink, self.k.on, under(at, *r)));
        }
        if app.doc.profiles.len() < MAX_PROFILES {
            let r = rect(end, 14.0, 66.0, 44.0);
            let c = mix(self.k.muted, self.k.ink, self.hot(Id::AddProfile));
            let bg = mix(self.k.plate, self.k.plate2, self.hot(Id::AddProfile));
            self.pen.fill(lean(r), bg);
            self.touch(Id::AddProfile, &lean(r));
            let o = r.center();
            for d in [Vector::new(6.0, 0.0), Vector::new(0.0, 6.0)] {
                self.pen.line(vec![o - d, o + d], 2.0, c);
            }
            self.pen.hit(Id::AddProfile, lean(r), Pointer);
        }
    }

    fn state(&mut self) {
        let app = self.app;
        // From the right: settings, the mouse's state, then Undo and Redo once there is something to undo.
        let gear = rect(app.size.width - 10.0 - 118.0, 18.0, 118.0, 36.0);
        let (on, hot) = (self.on("gear", app.page.is_some()), self.hot(Id::Gear));
        let (bg, ink) = (mix(mix(self.k.plate, self.k.plate2, hot), self.k.accent, on), mix(self.k.ink, self.k.on, on));
        self.pen.fill(cut(self.sunk(Id::Gear, gear), 8.0), bg);
        self.touch(Id::Gear, &cut(gear, 8.0));
        // It turns when it opens.
        let turn = self.m.go("turn", 0.0, f32::from(app.page.is_some()) * 3.0, 420, Ease::Lock);
        self.gear(Point::new(gear.x + 24.0, gear.center_y()), ink, bg, turn * std::f32::consts::FRAC_PI_4);
        self.left("Settings", gear.x + 41.0, gear.center_y(), 15.0, MEDIUM, ink);
        if app.set.seen != VERSION {
            self.pen.fill(diamond(Point::new(gear.x + gear.width - 10.0, gear.y + 9.0), 5.0), self.k.accent);
        }
        self.pen.hit(Id::Gear, cut(gear, 8.0), Pointer);
        let x = gear.x - 20.0;
        let (word, bad) = app.status();
        self.pen.words(word, x, 36.0, 15.0, BODY, if bad { self.k.ink } else { self.k.muted }, Side::Right);
        let x = self.m.slide("state", x - width(word, 15.0, BODY) - 14.0, 200);
        // It turns while it saves, and a ring leaves it when that's done.
        let o = Point::new(x, 36.0);
        let busy = self.on("busy", word == "Saving");
        let turn = if word == "Saving" { app.dirty.or(app.beat.saved).map_or(0.0, |t| self.m.round(t, 900)) } else { 0.0 };
        self.pen.fill(spin(o, 6.0 + busy, turn * std::f32::consts::PI), if bad { RED } else { mix(self.k.muted, self.k.accent, busy) });
        if let Some(t) = self.m.since(app.beat.saved, 650) {
            self.pen.ring(diamond(o, 6.0 + 16.0 * (1.0 - (1.0 - t).powi(3))), 2.0, clear(self.k.accent, 1.0 - t));
        }
        if app.trouble.is_some() {
            self.pen.hit(Id::Retry, square(rect(x - 8.0, 18.0, gear.x - x, 36.0)), Pointer);
        }
        let have = [!app.redo.is_empty(), !app.undo.is_empty()];
        self.come("undo", have[0] || have[1], 260, SIDE * -1.0, &square(rect(x - 160.0, 18.0, 142.0, 36.0)), |ui| {
            ui.button(rect(x - 86.0, 18.0, 66.0, 36.0), Id::Redo, "Redo", have[0]);
            ui.button(rect(x - 158.0, 18.0, 66.0, 36.0), Id::Undo, "Undo", have[1]);
        });
    }

    fn gear(&mut self, o: Point, ink: Color, hole: Color, turn: f32) {
        let ring = |r: f32, turn: f32| (0..4).map(move |i| (i as f32 * std::f32::consts::FRAC_PI_2 + turn, r));
        let mut teeth = Vec::new();
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4 + turn;
            teeth.extend([(a - 0.24, 6.6), (a - 0.17, 9.2), (a + 0.17, 9.2), (a + 0.24, 6.6)]);
        }
        let at = |(a, r): (f32, f32)| Point::new(o.x + a.cos() * r, o.y + a.sin() * r);
        self.pen.fill(teeth.into_iter().map(at).collect(), ink);
        self.pen.fill(ring(3.6, 0.0).map(at).collect(), hole);
    }

    fn bar(&mut self) {
        let app = self.app;
        let all: Vec<Menu> = Menu::ALL.into_iter().filter(|&m| app.set.bar[m as usize]).collect();
        let widths: Vec<f32> = all.iter().map(|m| width(m.name(), 15.0, BOLD) + 68.0).collect();
        let total: f32 = widths.iter().sum::<f32>() - 16.0 * all.len().saturating_sub(1) as f32;
        let mut x = (app.size.width - total) / 2.0;
        for (i, (m, w)) in all.iter().zip(widths).enumerate() {
            let there = rect(self.m.slide(("bar", *m), x, 240), app.size.height - 54.0, w, 44.0);
            // They rise one after the other and lock in.
            let r = there + Vector::new(0.0, 66.0 * (1.0 - self.m.go(("rise", *m), 0.0, 1.0, 380 + i as u16 * 90, Ease::Lock)));
            let open = self.m.shown(("open", *m), app.is_open(*m), 300);
            let hot = self.hot(Id::Menu(*m));
            let strong = hot.max(open);
            self.pen.fill(lean(r), mix(mix(self.k.plate, self.k.plate2, strong), self.k.plate3, hot * open));
            if open > 0.0 {
                // Light comes up from the line under an open menu.
                self.pen.slope(lean(r), Point::new(r.x, r.y + r.height), Point::new(r.x, r.y), &[(0.0, clear(self.k.accent, 0.26 * open)), (0.8, clear(self.k.accent, 0.0))]);
                let l = (r.height - 4.0) * TAN;
                let (w, o) = ((r.width - l) * open, r.x + l + (r.width - l) / 2.0);
                self.pen.fill(lean(rect(o - w / 2.0, r.y + r.height - 4.0, w, 4.0)), self.k.accent);
            }
            self.touch(Id::Menu(*m), &lean(r));
            self.mid(m.name(), r, 15.0, BOLD, mix(self.k.muted, self.k.ink, strong));
            self.pen.hit(Id::Menu(*m), lean(there), Pointer);
            x += w - 16.0;
        }
    }

    fn mouse(&mut self) {
        let app = self.app;
        // It makes room for the menus.
        let (Rectangle { x, y, .. }, f) = frame(app.size, &app.set.open);
        let [x, y, f] = [("x", x), ("y", y), ("f", f)].map(|(k, v)| self.m.slide(("frame", k), v, 360));
        let k = 0.556 * f;
        let on = Point::new(x, y + 88.0 * f);
        let place = |r: Rectangle| rect(on.x + r.x * k, on.y + r.y * k, r.width * k, r.height * k);
        let point = |p: Point| Point::new(on.x + p.x * k, on.y + p.y * k);
        let picking = app.is_open(Menu::Buttons);
        let target = |b: u8| app.target(b);
        self.pen.scene.place = (on, k);

        self.pen.layer = 1;
        // The graphics card draws the mouse. Without one, this is it.
        let plain = !LIVE.load(Ordering::Relaxed);
        if plain {
            self.pen.image(&app.pic.shadow, place(app.pic.shadow.at), 1.0);
            self.pen.image(&app.pic.mouse, place(app.pic.mouse.at), if app.ready() { 1.0 } else { 0.3 });
        }
        if !app.ready() {
            return;
        }
        let accent = bytes(app.accent());
        for b in (0..11).filter(|_| plain) {
            if (picking && app.sel == Some(b)) || (app.drag.is_some() && target(b)) {
                let c = app.pic.chosen(b, accent);
                self.pen.image(&c, place(c.at), 1.0);
            } else if target(b) {
                let h = app.pic.hover(b);
                self.pen.image(&h, place(h.at), 1.0);
            }
        }
        for z in 0..2 {
            if plain {
                self.lamp(z, &place);
            }
            self.pen.hit(Id::Lamp(z), square(place(lamp_area(z))), Pointer);
        }
        // Big shapes first, so the small ones lie on them.
        for b in [0, 1, 3, 4, 5, 6, 7, 8, 2, 10, 9] {
            let form: Vec<Point> = if b < 9 {
                shape(b).iter().map(|&p| point(p)).collect()
            } else {
                let c = Point::new(shape(b)[0].x + 12.0, shape(b)[0].y - 6.0);
                (0..8).map(|i| i as f32 * std::f32::consts::FRAC_PI_4).map(|a| point(Point::new(c.x + 19.0 * a.cos(), c.y + 19.0 * a.sin()))).collect()
            };
            self.pen.hit(Id::Button(b), form, Pointer);
        }

        self.pen.layer = 2;
        let mut order: Vec<u8> = (0..11).collect();
        // The chosen one is drawn over the others.
        order.sort_by_key(|&b| (picking && app.sel == Some(b), target(b)));
        for b in order {
            let chosen = picking && app.sel == Some(b);
            // One that's only passed over on the way to another shows nothing.
            let rests = target(b) && self.m.go(("rest", b), 0.0, 1.0, 140, Ease::Out) >= 1.0;
            if !target(b) {
                self.m.forget(("rest", b));
            }
            let shown = chosen || rests || app.drag.is_some() || ((picking || app.page == Some(1)) && app.set.all_labels);
            // It draws itself in, but leaves in one piece.
            self.pen.fade = self.m.slide(("label ink", b), f32::from(shown), if shown { 0 } else { 90 });
            if self.pen.fade > 0.0 {
                let p = self.m.go(("label", b), 0.0, 1.0, 300, Ease::Out);
                self.label(b, (x, y, f), chosen || (app.drag.is_some() && target(b)), shown, p);
            } else {
                self.m.forget(("label", b));
            }
            self.pen.fade = 1.0;
        }
    }

    fn lamp(&mut self, z: usize, place: &impl Fn(Rectangle) -> Rectangle) {
        let (paint, a) = self.app.lamp(z);
        let (light, glow) = self.app.pic.lamp(z, paint.map(bytes));
        let hot = self.hot(Id::Lamp(z));
        self.pen.image(&glow, place(glow.at), a * (0.8 + 0.2 * hot));
        self.pen.image(&light, place(light.at), a);
    }

    /// A label's line runs from its button to where the label then unfolds.
    fn label(&mut self, b: u8, (x, y, f): (f32, f32, f32), bright: bool, live: bool, p: f32) {
        let (at, to, way) = LABELS[b as usize];
        let z = (f / 0.93).min(1.0);
        let (w, h) = (137.0 * z, 42.0 * z);
        let r = rect(x + at[0] * f, y + at[1] * f, w, h);
        let end = Point::new(x + to[0] * 0.556 * f, y + 88.0 * f + to[1] * 0.556 * f);
        let mut line = match way {
            Way::Down | Way::Up => {
                let port = end.x.clamp(r.x + 12.0, r.x + w - 12.0);
                let (from, sign) = if matches!(way, Way::Down) { (r.y + h, -1.0) } else { (r.y, 1.0) };
                vec![Point::new(port, from), Point::new(port, end.y + sign * (end.x - port).abs() / TAN)]
            }
            Way::Right(lane) | Way::Left(lane) => {
                let (lane, from, sign) = (x + lane * f, if matches!(way, Way::Right(_)) { r.x + w } else { r.x }, if matches!(way, Way::Right(_)) { -1.0 } else { 1.0 });
                vec![Point::new(from, r.center_y()), Point::new(lane, r.center_y()), Point::new(lane, end.y + sign * (end.x - lane).abs() / TAN)]
            }
        };
        line.push(end);
        let dark = Color::from_rgb8(0x10, 0x12, 0x15);
        let on = self.on(("tag", b), bright);
        line.reverse();
        let line = part(&line, p / 0.55);
        let tip = line[line.len() - 1];
        let light = mix(Color::from_rgb8(0xF4, 0xF6, 0xF8), self.k.accent, on);
        self.pen.line(line.clone(), 4.0 + on, dark);
        self.pen.line(line, 1.4 + 1.2 * on, light);
        self.pen.dot(end, 4.8, dark);
        self.pen.dot(end, 3.6, light);
        if p < 0.55 {
            self.pen.dot(tip, 6.5, clear(self.k.accent, 0.35));
            self.pen.dot(tip, 3.0, Color::WHITE);
        }
        // Unfolds from the side the line came to.
        let way = if matches!(way, Way::Right(_)) { SIDE * -1.0 } else { SIDE };
        let plate = cut(r, 10.0 * z);
        let (from, to) = ends(way, &plate);
        let to = from + (to - from + INK) * ((p - 0.4) / 0.6).clamp(0.0, 1.0);
        self.veiled(Veil { way, from: f32::MIN, to, ink: 1.0, live }, |ui| ui.tag(b, r, z, on));
        if p < 1.0 {
            self.edge(&plate, way, to, p);
        }
    }

    fn tag(&mut self, b: u8, r: Rectangle, z: f32, on: f32) {
        let app = self.app;
        let w = r.width;
        let (plate, ink, quiet) = (mix(mix(self.k.plate2, self.k.plate3, self.hot(Id::Tag(b))), self.k.accent, on), mix(self.k.ink, self.k.on, on), mix(self.k.muted, self.k.on, on));
        self.pen.fill(cut(r, 10.0 * z), plate);
        self.touch(Id::Tag(b), &cut(r, 10.0 * z));
        let (does, name) = (app.doc.profiles[app.cur].binds[app.bank][b as usize].name(), BUTTONS[b as usize]);
        let size = (14.5 * (w - 20.0 * z) / width(&does, 14.5, BOLD)).clamp(12.5 * z, 14.5 * z);
        let words = fit(&does, size, BOLD, w - 20.0 * z);
        if does == name {
            self.left(words, r.x + 12.0 * z, r.center_y(), size, BOLD, ink);
        } else {
            self.left(words, r.x + 12.0 * z, r.y + 14.0 * z, size, BOLD, ink);
            self.left(name, r.x + 12.0 * z, r.y + 30.0 * z, 12.5 * z, BODY, quiet);
        }
        self.pen.hit(Id::Tag(b), cut(r, 10.0 * z), Pointer);
    }

    fn buttons(&mut self) {
        let app = self.app;
        let a = area(app.size);
        let r = rect(a.x, a.y, 262.0, a.height - 120.0);
        self.panel(r, 3);
        let (x, w) = (r.x + 16.0, 230.0);
        self.left(app.sel.map_or("Choose a button", |b| BUTTONS[b as usize]), x, r.y + 29.0, 19.0, BOLD, self.k.ink);
        self.close(r.x + r.width - 29.0, r.y + 29.0, Id::Close(Menu::Buttons));
        self.choice(rect(x, r.y + 56.0, w, 36.0), &[(Id::Bank(0), "Normal"), (Id::Bank(1), "G-Shift")], app.bank);
        // While a list lies over it, the real field isn't there.
        if app.search_at().is_none() {
            self.pen.fill(square(rect(x, r.y + 102.0, w, 38.0)), self.k.well);
            let (s, c) = if app.search.is_empty() { ("Search actions".into(), self.k.muted) } else { (app.search.clone(), self.k.ink) };
            self.left(s, x + 12.0, r.y + 121.0, 15.0, BODY, c);
        }
        let asks = app.capture == Some(Take::Button);
        let b = rect(x, r.y + 146.0, w, 36.0);
        if asks {
            self.waits(b);
            self.mid("Press it now", b, 15.0, MEDIUM, self.k.on);
            self.pen.hit(Id::Capture, cut(b, 8.0), Pointer);
        } else {
            self.button(b, Id::Capture, "Press a key or shortcut", app.sel.is_some());
        }
        let view = rect(x - 6.0, r.y + 190.0, w + 12.0, r.height - 190.0 - 48.0);
        self.switch(rect(x, r.y + r.height - 42.0, w, 34.0), Id::AllLabels, "Show all labels", app.set.all_labels);

        let query = app.search.trim().to_lowercase();
        let now = app.sel.map(|b| &app.doc.profiles[app.cur].binds[app.bank][b as usize]);
        let scroll = self.scrolled(LIST);
        self.pen.hit(LIST, square(view), iced::mouse::Interaction::default());
        let mut height = 0.0;
        self.clipped(view, |ui| {
            let mut y = view.y - scroll.round();
            let top = y;
            for (g, (name, actions)) in app.groups().iter().enumerate() {
                let alone = *name == crate::model::OFF;
                let found: Vec<usize> = (0..actions.len()).filter(|&i| query.is_empty() || actions[i].name().to_lowercase().contains(&query)).collect();
                if query.is_empty() && !alone {
                    let (id, row) = (Id::Fold(g), rect(x, y, w, 34.0));
                    let on = app.fold == Some(g);
                    let (hot, open) = (ui.hot(id), ui.m.shown(id, on, 280));
                    ui.pen.fill(square(row), clear(ui.k.plate2, hot));
                    ui.touch(id, &square(row));
                    ui.left(*name, x + 10.0, row.center_y(), 15.0, BOLD, ui.k.ink);
                    // The arrow points right, and turns down as it opens.
                    let o = Point::new(row.x + w - 16.0, row.center_y());
                    let (sin, cos) = (open * std::f32::consts::FRAC_PI_2).sin_cos();
                    let turn = |a: f32, b: f32| Point::new(o.x + a * cos - b * sin, o.y + a * sin + b * cos);
                    ui.pen.line(vec![turn(-2.5, -5.0), turn(2.5, 0.0), turn(-2.5, 5.0)], 2.0, ui.k.muted);
                    ui.pen.hit(id, square(row), Pointer);
                    y += 34.0;
                    if on || open > 0.0 {
                        // Of a long list only what's in sight unfolds, so it's never a jump.
                        let all = found.len() as f32 * 33.0;
                        let h = if open < 1.0 { all.min(view.height) * open } else { all };
                        // The edge runs on past the last one, or that would stay half faded. Of a long list that one isn't in sight yet.
                        let past = if all > view.height && open < 1.0 { 0.0 } else { INK * ((open - 0.9) / 0.1).max(0.0) };
                        let v = Veil { way: Vector::new(0.0, 1.0), from: f32::MIN, to: y + h + past, ink: 1.0, live: on };
                        ui.veiled(v, |ui| ui.actions(g, actions, &found, now, x, y, w, 20.0));
                        y += h;
                    }
                } else if !found.is_empty() {
                    ui.actions(g, actions, &found, now, x, y, w, 10.0);
                    y += found.len() as f32 * 33.0;
                }
            }
            if y == top {
                ui.left("No action has that name", x + 10.0, y + 17.0, 15.0, BODY, ui.k.muted);
            }
            height = y - top;
        });
        let most = (height - view.height).max(0.0);
        self.pen.scroll(LIST, view, most);
        self.rail(rect(r.x + r.width - 9.0, view.y, 3.0, view.height), scroll, most);
    }

    #[allow(clippy::too_many_arguments)]
    fn actions(&mut self, g: usize, actions: &[Act], found: &[usize], now: Option<&Act>, x: f32, y: f32, w: f32, inset: f32) {
        for (n, &i) in found.iter().enumerate() {
            let (id, row) = (Id::Act(g, i), rect(x, y + n as f32 * 33.0, w, 33.0));
            // There are over a hundred keys; only those in sight are drawn.
            if row.y > self.app.size.height || row.y + row.height < 0.0 {
                continue;
            }
            let hint = if let Act::Code(c) = actions[i] { codes::hint(c) } else { String::new() };
            let (plate, ink, quiet) = if now == Some(&actions[i]) { (self.k.accent, self.k.on, self.k.on) } else { (clear(self.k.plate2, self.hot(id)), self.k.ink, self.k.muted) };
            self.pen.fill(square(row), plate);
            self.touch(id, &square(row));
            let room = w - inset - 10.0 - if hint.is_empty() { 0.0 } else { width(&hint, 14.0, BODY) + 10.0 };
            self.left(fit(&actions[i].name(), 15.0, BODY, room), x + inset, row.center_y(), 15.0, BODY, ink);
            self.pen.words(hint, x + w - 10.0, row.center_y(), 14.0, BODY, quiet, Side::Right);
            self.pen.hit(id, square(row), Grab);
        }
    }

    /// How far a list is scrolled.
    fn rail(&mut self, r: Rectangle, at: f32, most: f32) {
        if most > 0.0 {
            let h = (r.height * r.height / (r.height + most)).max(24.0);
            self.pen.fill(square(rect(r.x, r.y + (r.height - h) * (at / most).clamp(0.0, 1.0), r.width, h)), self.k.plate3);
        }
    }

    /// A plate that waits for a key: light comes and goes on it.
    fn waits(&mut self, r: Rectangle) {
        let t = self.app.tapped.map_or(0.0, |t| self.m.round(t.2, 1100));
        self.pen.fill(cut(r, 8.0), mix(self.k.accent, self.k.plate3, 0.22 - 0.22 * (t * std::f32::consts::TAU).cos()));
    }

    /// Where a list is, on its way to where the wheel sent it.
    fn scrolled(&self, id: Id) -> f32 {
        self.m.slide(("scroll", id), self.app.scroll.get(&id).copied().unwrap_or(0.0), 170)
    }

    fn lights_at(&self) -> Rectangle {
        let a = area(self.app.size);
        // All of it fits beside a bottom menu too; without one there's more room for the board.
        let tall = (a.height - if self.app.strip_open() { 120.0 } else { 0.0 }).min(538.0);
        rect(a.x + a.width - 290.0, a.y, 290.0, self.m.slide("lights tall", tall, 260))
    }
    fn strip_at(&self) -> Rectangle {
        let a = area(self.app.size);
        rect(a.x, a.y + a.height - 112.0, a.width, 112.0)
    }

    fn lights(&mut self) {
        let app = self.app;
        let r = self.lights_at();
        self.panel(r, 4);
        let (x, w, l) = (r.x + 16.0, 258.0, app.light());
        self.left("Lights", x, r.y + 29.0, 19.0, BOLD, self.k.ink);
        self.close(r.x + r.width - 29.0, r.y + 29.0, Id::Close(Menu::Lights));
        self.choice(rect(x, r.y + 56.0, w, 36.0), &[(Id::Zone(0), "Both"), (Id::Zone(1), "Logo"), (Id::Zone(2), "DPI lights")], app.zone);
        let cell = (w - 8.0) / 3.0;
        let all: Vec<_> = Fx::ALL.iter().enumerate().map(|(i, f)| (rect(x + (i % 3) as f32 * (cell + 4.0), r.y + 104.0 + (i / 3) as f32 * 40.0, cell, 36.0), Id::Fx(i), f.name().to_string())).collect();
        self.group(&all, l.fx as usize, false, BODY);

        // Only what this effect has.
        let y = r.y + 188.0;
        let has = usize::from(l.fx.has_colour()) + 2 * usize::from(l.fx.moves());
        self.swap("effect", has, &square(rect(r.x, y - 6.0, r.width, r.height - 196.0)), |ui, has| {
            let (colour, moves) = (has & 1 == 1, has & 2 == 2);
            let board = (r.height - 332.0 - 56.0 * f32::from(moves)).clamp(36.0, 150.0);
            if colour {
                ui.colour(rect(x, y, w, board), l.hsv);
            }
            if moves {
                let y = y + if colour { board + 136.0 } else { 0.0 };
                ui.slider(rect(x, y, w, 28.0), Id::Speed, "Speed", f32::from(200 - l.tenths.min(200)) / 190.0, format!("{:.1} s", f32::from(l.tenths) / 10.0), None);
                ui.slider(rect(x, y + 28.0, w, 28.0), Id::Bright, "Brightness", f32::from(l.bright) / 100.0, format!("{}%", l.bright), None);
            }
        });
    }

    fn colour(&mut self, b: Rectangle, [h, s, v]: [f32; 3]) {
        let c = rgb_of([h, s, v]);
        // Another light's colour isn't a jump.
        let held = self.held(Id::Board) || self.held(Id::Hue);
        let [h, s, v] = [("h", h), ("s", s), ("v", v)].map(|(k, to)| self.m.slide(("colour", k), to, if held { 0 } else { 260 }));
        let grown = [Id::Board, Id::Hue].map(|id| self.on(("grown", id), self.held(id)));
        self.pen.fill(square(b), hsv(h, 1.0, 1.0));
        self.pen.slope(square(b), Point::new(b.x, b.y), Point::new(b.x + b.width, b.y), &[(0.0, Color::WHITE), (1.0, clear(Color::WHITE, 0.0))]);
        self.pen.slope(square(b), Point::new(b.x, b.y), Point::new(b.x, b.y + b.height), &[(0.0, clear(Color::BLACK, 0.0)), (1.0, Color::BLACK)]);
        self.pen.hit(Id::Board, square(b), Crosshair);
        let at = Point::new((b.x + s * b.width).clamp(b.x + 9.0, b.x + b.width - 9.0), (b.y + (1.0 - v) * b.height).clamp(b.y + 9.0, b.y + b.height - 9.0));
        let size = 10.0 + 5.0 * grown[0];
        self.pen.fill(diamond(at, size), clear(hsv(h, s, v), grown[0]));
        self.pen.ring(diamond(at, size), 3.6, clear(Color::BLACK, 0.45));
        self.pen.ring(diamond(at, size), 2.0, Color::WHITE);
        let t = rect(b.x, b.y + b.height + 8.0, b.width, 14.0);
        let stops: Vec<_> = (0..=6).map(|i| (i as f32 / 6.0, hsv(i as f32 / 6.0, 1.0, 1.0))).collect();
        self.pen.slope(square(t), Point::new(t.x, t.y), Point::new(t.x + t.width, t.y), &stops);
        let k = (t.x + h * t.width).clamp(t.x + 4.0, t.x + t.width - 4.0);
        let g = 2.0 * grown[1];
        self.pen.fill(square(rect(k - 4.0, t.y - 4.0 - g, 8.0, 22.0 + 2.0 * g)), clear(Color::BLACK, 0.45));
        self.pen.fill(square(rect(k - 3.0, t.y - 3.0 - g, 6.0, 20.0 + 2.0 * g)), Color::WHITE);
        self.pen.hit(Id::Hue, square(rect(t.x, t.y - 4.0, t.width, 22.0)), ResizingHorizontally);
        let field = rect(b.x + b.width - 84.0, t.y + 22.0, 84.0, 30.0);
        self.left("Hex code", b.x, field.center_y(), 15.0, BODY, self.k.ink);
        self.pen.words("#", field.x - 7.0, field.center_y(), 15.0, BODY, self.k.muted, Side::Right);
        let hot = self.hot(Id::Hex);
        self.pen.fill(square(field), self.k.well);
        self.pen.ring(square(field.shrink(1.0)), 2.0, clear(self.k.plate3, hot));
        self.mid(hex_code(c), field, 15.0, BODY, self.k.ink);
        self.pen.hit(Id::Hex, square(field), Text);
        for (i, name) in ["Red", "Green", "Blue"].into_iter().enumerate() {
            let end = |v: u8| {
                let mut c = c;
                c[i] = v;
                Color::from_rgb8(c[0], c[1], c[2])
            };
            let r = rect(b.x, field.y + 34.0 + i as f32 * 24.0, b.width, 24.0);
            self.slider(r, Id::Rgb(i), name, f32::from(c[i]) / 255.0, c[i].to_string(), Some([end(0), end(255)]));
        }
    }

    fn strip(&mut self) {
        let app = self.app;
        let r = self.strip_at();
        self.panel(r, 5);
        let all = [(Menu::Dpi, (|u, r| u.dpi(r)) as fn(&mut Ui, Rectangle)), (Menu::Macros, |u, r| u.macros(r)), (Menu::Games, |u, r| u.games(r))];
        // On its way out it still shows what it was.
        let now = all.iter().position(|a| app.is_open(a.0)).or(self.m.last("strip")).unwrap_or(0);
        self.swap("strip", now, &cut(r, 14.0), |ui, i| {
            all[i].1(ui, r);
            ui.close(r.x + r.width - 29.0, r.y + 25.0, Id::Close(all[i].0));
        });
    }

    fn dpi(&mut self, r: Rectangle) {
        let app = self.app;
        let p = &app.doc.profiles[app.cur];
        let side = 390.0;
        let t = rect(r.x + 44.0, r.y + 54.0, r.width - side - 140.0, 8.0);
        self.pen.fill(square(t), self.k.well);
        // A level that isn't there now comes back in its own place later.
        self.m.forget_levels(p.dpi.len());
        // The rail is lit up to the level the mouse uses.
        let held = matches!(app.press, Some((Id::Level(_), _)));
        let lit = self.m.slide("lit", dpi_at(p.dpi[app.level]) * t.width, if held { 0 } else { 340 });
        self.pen.slope(square(rect(t.x, t.y, lit, t.height)), Point::new(t.x, t.y), Point::new(t.x + lit.max(1.0), t.y), &[(0.0, clear(self.k.accent, 0.10)), (1.0, clear(self.k.accent, 0.95))]);
        self.pen.hit(Id::Rail, square(rect(t.x, t.y - 12.0, t.width, 34.0)), Pointer);
        for v in [100, 200, 400, 800, 1600, 3200, 6400, 12_800, 25_600] {
            let x = t.x + dpi_at(v) * t.width;
            self.pen.fill(square(rect(x - 0.5, t.y + 11.0, 1.0, 5.0)), self.k.plate3);
            self.pen.words(v.to_string(), x, t.y + 27.0, 13.0, BODY, self.k.muted, Side::Middle);
        }
        // Handles close together stand side by side; each still points at its own value.
        let wide: Vec<f32> = p.dpi.iter().map(|v| width(&v.to_string(), 15.0, BOLD) + 34.0).collect();
        let mut x: Vec<f32> = p.dpi.iter().map(|&v| t.x + dpi_at(v) * t.width).collect();
        spread(&mut x, &wide, t.x - 26.0, t.x + t.width + 26.0);
        // On their way they stay apart too.
        let ms = |i| if held && i == app.level { 0 } else { 260 };
        x.iter_mut().enumerate().for_each(|(i, x)| *x = self.m.slide(("level", i), *x, ms(i)));
        spread(&mut x, &wide, t.x - 26.0, t.x + t.width + 26.0);
        for (i, &v) in p.dpi.iter().enumerate() {
            let id = Id::Level(i);
            let mine = i == app.level;
            let (x, ms) = (x[i], ms(i));
            let (on, up) = (self.on(id, mine), self.on(("up", id), self.held(id)));
            let h = rect(x - wide[i] / 2.0, r.y + 12.0 - 3.0 * up, wide[i], 30.0);
            let c = mix(mix(self.k.plate2, self.k.plate3, 0.4 + 0.6 * self.hot(id)), self.k.accent, on);
            let at = t.x + self.m.slide(("level at", i), dpi_at(v), ms) * t.width;
            self.pen.line(vec![Point::new(x, h.y + h.height - 1.0), Point::new(at, t.y - 4.0), Point::new(at, t.y + t.height)], 2.0, c);
            self.pen.fill(lean(h), c);
            self.touch(id, &lean(h));
            self.mid(v.to_string(), h, 15.0, BOLD, mix(self.k.ink, self.k.on, on));
            self.pen.hit(id, lean(h), ResizingHorizontally);
        }

        let (x, y) = (r.x + r.width - side - 50.0, r.y + 14.0);
        self.left("Reports per second", x, y + 18.0, 15.0, BODY, self.k.muted);
        let all: Vec<_> = RATES.iter().enumerate().map(|(i, v)| (rect(x + 146.0 + i as f32 * 60.0, y, 66.0, 34.0), Id::Rate(i), v.to_string())).collect();
        let chosen = RATES.iter().position(|&v| v == p.rate).unwrap_or(3);
        self.group(&all, chosen, true, BODY);
        let y = y + 46.0;
        let mut x = x;
        for (id, label, on) in [(Id::StartLevel, "Start level", app.level == p.start), (Id::ShiftLevel, "DPI Shift level", app.level == p.shift)] {
            let w = width(label, 15.0, MEDIUM) + 28.0;
            let b = rect(x, y, w, 36.0);
            let on = self.on(id, on);
            let c = mix(mix(self.k.plate2, self.k.plate3, self.hot(id)), self.k.accent, on);
            self.pen.fill(cut(self.sunk(id, b), 8.0), c);
            self.touch(id, &cut(b, 8.0));
            self.mid(label, b, 15.0, MEDIUM, mix(self.k.ink, self.k.on, on));
            self.pen.hit(id, cut(b, 8.0), Pointer);
            x += w + 6.0;
        }
        self.button(rect(x, y, 78.0, 36.0), Id::DropLevel, "Remove", p.dpi.len() > 1);
        self.button(rect(x + 84.0, y, 60.0, 36.0), Id::AddLevel, "Add", p.dpi.len() < MAX_LEVELS);
    }

    fn macros(&mut self, r: Rectangle) {
        let app = self.app;
        let y = r.y + 12.0;
        let mut x = r.x + 24.0;
        let all: Vec<_> = app
            .doc
            .macros
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let name = fit(&m.name, 15.0, BODY, 130.0);
                let b = rect(x, y, width(&name, 15.0, BODY) + 28.0, 36.0);
                x += b.width + 4.0;
                (b, Id::Macro(i), name)
            })
            .collect();
        self.group(&all, app.mac, false, BODY);
        self.button(rect(x + 2.0, y, 106.0, 36.0), Id::NewMacro, "New macro", app.doc.macros.len() < 6);
        let Some(m) = app.doc.macros.get(app.mac) else { return };
        let right = r.x + r.width - 56.0;
        let rec = app.recording.is_some();
        let b = rect(right - 86.0, y, 86.0, 36.0);
        let c = mix(mix(self.k.plate2, self.k.plate3, self.hot(Id::Record)), RED, self.on(Id::Record, rec));
        // While it records, a ring keeps leaving it.
        if let Some(t) = app.recording.map(|t| self.m.round(t, 1200)).filter(|t| *t > 0.0) {
            self.pen.fill(cut(b.expand(9.0 * t), 8.0 + 4.0 * t), clear(RED, 0.45 * (1.0 - t)));
        }
        self.pen.fill(cut(self.sunk(Id::Record, b), 8.0), c);
        self.touch(Id::Record, &cut(b, 8.0));
        self.mid(if rec { "Stop" } else { "Record" }, b, 15.0, MEDIUM, if rec { Color::WHITE } else { self.k.ink });
        self.pen.hit(Id::Record, cut(b, 8.0), Pointer);
        self.choice(rect(b.x - 262.0, y, 254.0, 36.0), &[(Id::Play(0), "Once"), (Id::Play(1), "While held"), (Id::Play(2), "Toggle")], match m.play {
            Play::Once => 0,
            Play::Held => 1,
            Play::Toggle => 2,
        });

        // The chosen step's own buttons stand at the end of the row, so the row never jumps.
        let y = r.y + 62.0;
        let time = app.step.and_then(|s| m.steps.get(s).cloned()).and_then(|mut s| s.ms().copied());
        let tools = self.m.slide("tools wide", if time.is_some() { 290.0 } else if app.step.is_some() { 96.0 } else { 0.0 }, 220);
        if app.step.is_some() {
            self.come("tools", true, 260, SIDE * -1.0, &square(rect(right - 280.0, y, 280.0, 36.0)), |ui| {
                ui.button(rect(right - 84.0, y, 84.0, 36.0), Id::DropStep, "Remove", true);
                if let Some(ms) = time {
                    ui.button(rect(right - 278.0, y, 58.0, 36.0), Id::Shorter, "−10", true);
                    ui.mid(format!("{ms} ms"), rect(right - 220.0, y, 74.0, 36.0), 15.0, BODY, ui.k.ink);
                    ui.button(rect(right - 146.0, y, 58.0, 36.0), Id::Longer, "+10", true);
                }
            });
        } else {
            self.m.forget("tools");
        }
        let view = rect(r.x + 18.0, y - 2.0, right - r.x - 18.0 - tools, 40.0);
        let sizes: Vec<f32> = m.steps.iter().map(|s| match s {
            Step::Wait(_) => width(&s.name(), 14.0, BODY) + 12.0,
            _ => width(&s.name(), 15.0, BOLD) + 40.0,
        }).collect();
        let asks = app.capture == Some(Take::Step);
        let add = if asks { "Press it now" } else { "Add step" };
        let total = sizes.iter().sum::<f32>() + 6.0 + 124.0;
        let most = (total - view.width).max(0.0);
        let scroll = self.scrolled(STEPS).min(most);
        self.pen.scroll(STEPS, view, most);
        self.clipped(view, |ui| {
            let mut x = view.x + 6.0 - scroll;
            for (i, (s, w)) in m.steps.iter().zip(sizes).enumerate() {
                let (id, b) = (Id::Step(i), rect(x, y, w, 36.0));
                let (hot, on) = (ui.hot(id), ui.on(id, app.step == Some(i)));
                match s {
                    Step::Press(..) | Step::Down(_) | Step::Up(_) => {
                        ui.pen.fill(lean(b), mix(mix(ui.k.plate2, ui.k.plate3, 0.5 + 0.5 * hot), ui.k.accent, on));
                        ui.touch(id, &lean(b));
                        ui.mid(s.name(), b, 15.0, BOLD, mix(ui.k.ink, ui.k.on, on));
                    }
                    Step::Wait(_) => {
                        ui.pen.fill(square(rect(b.x + 1.0, b.y + 5.0, b.width - 2.0, 26.0)), clear(ui.k.accent, on));
                        ui.mid(s.name(), b, 14.0, BODY, mix(mix(ui.k.muted, ui.k.ink, hot), ui.k.on, on));
                    }
                }
                ui.pen.hit(id, square(b), Pointer);
                x += w;
            }
            ui.button(rect(x + 6.0, y, 112.0, 36.0), Id::AddStep, add, !rec);
        });
    }

    fn games(&mut self, r: Rectangle) {
        let app = self.app;
        let mut x = r.x + 24.0;
        for (i, g) in app.doc.games.iter().enumerate() {
            let (name, plays) = (fit(&g.name, 15.0, BOLD, 150.0), app.doc.profiles[app.doc.in_slot(g.slot).unwrap_or(0)].name.clone());
            let w = width(&name, 15.0, BOLD).max(width(&plays, 14.0, BODY).min(150.0)) + 72.0;
            let b = rect(x, r.y + 26.0, w, 60.0);
            let id = Id::Game(i);
            self.pen.fill(lean(self.sunk(id, b)), mix(self.k.plate2, self.k.plate3, self.hot(id)));
            self.touch(id, &lean(b));
            self.left(name, b.x + 28.0, b.y + 20.0, 15.0, BOLD, self.k.ink);
            self.left(fit(&plays, 14.0, BODY, 150.0), b.x + 34.0, b.y + 41.0, 14.0, BODY, self.k.muted);
            self.pen.hit(id, lean(b), Pointer);
            x += w - 24.0;
        }
        let x = if app.doc.games.is_empty() { r.x + 24.0 } else { x + 34.0 };
        self.button(rect(x, r.y + 38.0, 112.0, 36.0), Id::AddGame, "Add a game", app.doc.games.len() < 5);
        self.switch(rect(r.x + r.width - 250.0, r.y + 38.0, 184.0, 36.0), Id::ByGame, "Switch by game", app.doc.by_game);
    }

    fn settings(&mut self) {
        let app = self.app;
        let r = app.page_at();
        self.pen.fill(cut(r + Vector::new(3.0, 5.0), 14.0), clear(Color::BLACK, 0.35));
        self.panel(r, 6);
        self.pen.ring(cut(r, 14.0), 1.0, self.k.plate3);
        // The tabs lean into each other and fill the whole line.
        let tabs = ["Look", "Menus", "Mouse", "What's new", "About"];
        let words = tabs.map(|t| width(t, 15.0, BOLD));
        let air = (r.width - 36.0 + 4.0 * 14.0 - words.iter().sum::<f32>()) / 5.0;
        let mut x = r.x + 18.0;
        let all: Vec<_> = (0..5).map(|i| {
            let b = rect(x, r.y + 16.0, words[i] + air, 36.0);
            x += b.width - 14.0;
            (b, Id::Tab(i), tabs[i].to_string())
        }).collect();
        self.group(&all, app.tab, true, BOLD);
        let inner = rect(r.x + 18.0, r.y + 74.0, r.width - 36.0, r.height - 92.0);
        let place = rect(r.x + 1.0, inner.y - 10.0, r.width - 2.0, r.height - 78.0);
        self.swap("tab", app.tab, &square(place), |ui, i| match i {
            0 => ui.look(inner),
            1 => ui.menus(inner),
            2 => ui.hardware(inner),
            3 => ui.news(inner),
            _ => ui.about(inner),
        });
    }

    fn row(&mut self, r: Rectangle, n: usize, label: &str) -> Rectangle {
        let y = r.y + n as f32 * 60.0;
        self.left(label, r.x, y + 18.0, 15.0, BODY, self.k.ink);
        rect(r.x + 100.0, y, 340.0, 36.0)
    }

    fn look(&mut self, r: Rectangle) {
        let app = self.app;
        let c = self.row(r, 0, "Highlight");
        for (i, (_, colour)) in ACCENTS.iter().enumerate() {
            let b = rect(c.x + i as f32 * 42.0, c.y, 54.0, 36.0);
            let id = Id::Accent(i);
            self.pen.fill(lean(self.sunk(id, b)), mix(*colour, self.k.ground, 0.18 * self.hot(id)));
            self.touch(id, &lean(b));
            self.pen.hit(id, lean(b), Pointer);
        }
        let last = rect(c.x + 226.0, c.y, 114.0, 36.0);
        self.button(last, Id::Accent(ACCENTS.len()), "Mouse lights", true);
        let to = if app.set.accent < ACCENTS.len() { rect(c.x + app.set.accent as f32 * 42.0 + 20.0, 0.0, 34.0, 0.0) } else { last };
        let (a, b) = self.m.span("accent", to.x, to.x + to.width);
        self.pen.fill(square(rect(a, c.y + 40.0, b - a, 3.0)), self.k.ink);

        let c = self.row(r, 1, "Background");
        let all: Vec<_> = GROUNDS.iter().enumerate().map(|(i, g)| (Id::Ground(i), g.0)).collect();
        self.choice(c, &all, app.set.ground);
        let c = self.row(r, 2, "Size");
        let names = SIZES.map(|s| format!("{s}%"));
        let all: Vec<_> = names.iter().enumerate().map(|(i, s)| (Id::Size(i), s.as_str())).collect();
        self.choice(c, &all, SIZES.iter().position(|&s| s == app.set.size).unwrap_or(1));
        let c = self.row(r, 3, "Animations");
        self.switch(rect(c.x, c.y, 46.0, 36.0), Id::Animate, "", app.set.animate);
    }

    fn menus(&mut self, r: Rectangle) {
        let app = self.app;
        self.left("In the bar", r.x, r.y + 14.0, 19.0, BOLD, self.k.ink);
        for (i, m) in Menu::ALL.into_iter().enumerate() {
            self.switch(rect(r.x, r.y + 34.0 + i as f32 * 42.0, 216.0, 36.0), Id::Bar(m), m.name(), app.set.bar[i]);
        }
        let x = r.x + 252.0;
        self.left("On the mouse", x, r.y + 14.0, 19.0, BOLD, self.k.ink);
        self.switch(rect(x, r.y + 34.0, 230.0, 36.0), Id::AllLabels, "Show all labels", app.set.all_labels);
        self.switch(rect(x, r.y + 76.0, 230.0, 36.0), Id::Reopen, "Reopen menus on start", app.set.reopen);
        self.left("In the background", x, r.y + 140.0, 19.0, BOLD, self.k.ink);
        self.switch(rect(x, r.y + 160.0, 230.0, 36.0), Id::Background, "Keep running", app.set.background);
        if app.set.background {
            self.switch(rect(x, r.y + 202.0, 230.0, 36.0), Id::Login, "Start at login", app.set.login);
        }
    }

    fn hardware(&mut self, r: Rectangle) {
        let app = self.app;
        self.left("Logitech G502 HERO", r.x, r.y + 14.0, 19.0, BOLD, self.k.ink);
        let on = app.link == Link::On;
        for (i, (a, b)) in [("State", app.status().0), ("Firmware", if app.firmware.is_empty() { "Unknown" } else { &app.firmware })].into_iter().enumerate() {
            let y = r.y + 56.0 + i as f32 * 32.0;
            self.left(a, r.x, y, 15.0, BODY, self.k.muted);
            self.left(b, r.x + 150.0, y, 15.0, BODY, self.k.ink);
        }
        for (i, (label, id, does, live)) in [
            ("This profile", Id::Factory, "Factory settings", app.ready()),
            ("Whole mouse", Id::Original, if app.sure { "Replace everything" } else { "Restore the backup" }, on && app.backup),
        ]
        .into_iter()
        .enumerate()
        {
            let y = r.y + 126.0 + i as f32 * 46.0;
            self.left(label, r.x, y + 18.0, 15.0, BODY, self.k.ink);
            self.button(rect(r.x + 150.0, y, 190.0, 36.0), id, does, live);
        }
    }

    /// What's being read from the mouse right now, and a slanted tick for each piece of its memory.
    fn loading(&mut self) {
        let app = self.app;
        let read = (app.intro.read * WHOLE as f32) as usize;
        let words = match read {
            0 => "Finding your mouse".to_string(),
            1 => "Reading the list of profiles".into(),
            n @ 2..=6 => format!("Reading profile {}", n - 1),
            n @ 7..=16 => format!("Reading macros, {} of 10", n - 6),
            n @ 17..WHOLE => format!("Reading factory profile {}", n - 16),
            _ => "Ready".into(),
        };
        let a = app.intro.words();
        let (x, y) = (app.size.width / 2.0, app.size.height - 58.0);
        self.pen.words(words, x, y - 24.0, 17.0, MEDIUM, clear(self.k.ink, a), Side::Middle);
        for i in 0..WHOLE {
            let r = rect(x + (i as f32 - WHOLE as f32 / 2.0) * 15.0, y, 17.0, 9.0);
            self.pen.fill(lean(r), if i < read { clear(self.k.accent, a) } else { clear(self.k.ink, 0.14 * a) });
        }
    }

    /// Before the mouse was ever read there's nothing to change.
    fn gate(&mut self) {
        let app = self.app;
        let c = area(app.size).center();
        if app.link != Link::Locked {
            let r = rect(c.x - 190.0, c.y - 36.0, 380.0, 72.0);
            self.pen.fill(cut(r, 14.0), self.k.plate);
            return self.mid("Plug in your G502 HERO", r, 19.0, BOLD, self.k.ink);
        }
        let command = App::command();
        // One long line, cut where it fits, as a terminal would.
        let mut lines = vec![String::new()];
        for ch in command.chars() {
            let last = lines.len() - 1;
            if width(&lines[last], 14.0, BODY) > 560.0 {
                lines.push(ch.to_string());
            } else {
                lines[last].push(ch);
            }
        }
        let h = 160.0 + lines.len() as f32 * 21.0;
        let r = rect(c.x - 310.0, c.y - h / 2.0, 620.0, h);
        self.pen.fill(cut(r, 14.0), self.k.plate);
        self.left("Linux doesn't let this app use your mouse", r.x + 24.0, r.y + 34.0, 19.0, BOLD, self.k.ink);
        self.left("Run this once in a terminal:", r.x + 24.0, r.y + 64.0, 15.0, BODY, self.k.ink);
        let well = rect(r.x + 18.0, r.y + 82.0, r.width - 36.0, lines.len() as f32 * 21.0 + 16.0);
        self.pen.fill(square(well), self.k.well);
        for (i, l) in lines.into_iter().enumerate() {
            self.left(l, well.x + 8.0, well.y + 18.0 + i as f32 * 21.0, 14.0, BODY, self.k.ink);
        }
        self.button(rect(r.x + r.width - 158.0, r.y + r.height - 50.0, 140.0, 36.0), Id::CopyCommand, "Copy command", true);
    }

    fn news(&mut self, r: Rectangle) {
        let scroll = self.scrolled(NEWS);
        let mut height = 0.0;
        self.clipped(r, |ui| {
            let mut y = r.y - scroll.round();
            for (i, rel) in releases().iter().enumerate() {
                y += if i > 0 { 26.0 } else { 0.0 };
                let title = format!("Version {}", rel.version);
                ui.left(title.clone(), r.x, y + 14.0, 19.0, BOLD, ui.k.ink);
                ui.left(rel.date.clone(), r.x + width(&title, 19.0, BOLD) + 12.0, y + 15.5, 14.0, BODY, ui.k.muted);
                y += 36.0;
                for (part, items) in &rel.parts {
                    let w = width(part, 14.0, BOLD) + 28.0;
                    ui.pen.fill(lean(rect(r.x, y, w, 24.0)), if i == 0 { ui.k.accent } else { ui.k.plate2 });
                    ui.mid(part.clone(), rect(r.x, y, w, 24.0), 14.0, BOLD, if i == 0 { ui.k.on } else { ui.k.ink });
                    y += 36.0;
                    for item in items {
                        ui.pen.fill(diamond(Point::new(r.x + 6.0, y + 10.0), 4.0), ui.k.muted);
                        for line in wrap(item, 15.0, BODY, r.width - 34.0) {
                            ui.left(line, r.x + 22.0, y + 10.0, 15.0, BODY, ui.k.ink);
                            y += 21.0;
                        }
                        y += 8.0;
                    }
                }
            }
            height = y + scroll.round() - r.y;
        });
        let most = (height - r.height).max(0.0);
        self.pen.scroll(NEWS, r, most);
        self.rail(rect(r.x + r.width + 10.0, r.y, 3.0, r.height), scroll, most);
    }

    fn about(&mut self, r: Rectangle) {
        self.left("G502 Configurator", r.x, r.y + 14.0, 19.0, BOLD, self.k.ink);
        for (i, (a, b)) in [("Version", VERSION), ("Mouse", "Logitech G502 HERO, with a cable"), ("Font", "Chakra Petch, SIL Open Font License"), ("Status", "Unofficial, not made by Logitech")].into_iter().enumerate() {
            let y = r.y + 56.0 + i as f32 * 32.0;
            self.left(a, r.x, y, 15.0, BODY, self.k.muted);
            self.left(b, r.x + 100.0, y, 15.0, BODY, self.k.ink);
        }
        self.button(rect(r.x, r.y + 204.0, 132.0, 36.0), Id::Reset, "Reset settings", self.app.set != crate::settings::Settings::default());
    }

    /// Lists, messages, the action being dragged, and the keyboard's place.
    fn over(&mut self) {
        let app = self.app;
        if app.popup.is_some() {
            let r = app.popup_at();
            // Away from what opened it.
            let way = if app.popup_below() { DOWN } else { DOWN * -1.0 };
            self.come("popup", true, 240, way, &cut(r, 14.0), |ui| ui.list(r));
        } else {
            self.m.forget("popup");
        }
        self.passing();
        if let Some(h) = app.focus.and_then(|f| self.pen.scene.hits.iter().rev().find(|h| h.id == f)) {
            let (ring, clip) = (h.shape.clone(), h.clip);
            let draw = |ui: &mut Ui| {
                ui.pen.ring(ring.clone(), 4.5, clear(Color::BLACK, 0.7));
                ui.pen.ring(ring, 2.0, Color::WHITE);
            };
            match clip {
                Some(c) => self.clipped(c, draw),
                None => draw(self),
            }
        }
    }

    fn list(&mut self, r: Rectangle) {
        let app = self.app;
        let rows = app.rows();
        let top = r.y + 10.0 + app.popup_head();
        self.pen.fill(cut(rect(r.x + 3.0, r.y + 5.0, r.width, r.height), 14.0), clear(Color::BLACK, 0.35));
        self.pen.fill(cut(r, 14.0), self.k.plate2);
        self.pen.ring(cut(r, 14.0), 1.0, self.k.plate3);
        self.pen.hit(Id::Panel(9), cut(r, 14.0), iced::mouse::Interaction::default());
        if app.popup == Some(Popup::Background) {
            self.left(NEEDS, r.x + 22.0, r.y + 29.0, 15.0, BOLD, self.k.ink);
        }
        let plain = matches!(&app.popup, Some(Popup::AddGame(w)) if w.is_empty());
        for (i, s) in rows.iter().enumerate() {
            let b = rect(r.x + 10.0, top + i as f32 * 36.0, r.width - 20.0, 36.0);
            let here = matches!(app.popup, Some(Popup::Game(g)) if app.doc.in_slot(app.doc.games[g].slot) == Some(i));
            let hot = self.hot(Id::Row(i));
            self.pen.fill(square(b), if here { self.k.accent } else { clear(self.k.plate3, hot) });
            self.touch(Id::Row(i), &square(b));
            let ink = if here { self.k.on } else if plain { self.k.muted } else { self.k.ink };
            self.left(fit(s, 15.0, BODY, b.width - 24.0), b.x + 12.0, b.center_y(), 15.0, BODY, ink);
            if !plain {
                self.pen.hit(Id::Row(i), square(b), Pointer);
            }
        }
    }

    /// What's only passing: messages, the action being dragged, and one on its way to its button.
    fn passing(&mut self) {
        let app = self.app;
        let now = self.m.now.get();
        if let Some((s, since)) = &app.toast {
            let w = width(s, 15.0, MEDIUM) + 48.0;
            // It locks in from below, and sinks again before it's taken away.
            let on = now.saturating_duration_since(*since) < Duration::from_millis(3600);
            let p = self.m.go("toast", 0.0, f32::from(on), if on { 320 } else { 170 }, if on { Ease::Lock } else { Ease::In });
            // Beside the bar nothing else is ever drawn.
            let b = rect(app.size.width - 10.0 - w, app.size.height - 52.0 + 60.0 * (1.0 - p), w, 40.0);
            self.pen.fill(cut(b, 10.0), self.k.ink);
            if let Some(t) = self.m.since(Some(*since), 700) {
                let (a, z) = ends(SIDE, &cut(b, 10.0));
                let at = a + (z - a + 60.0) * t;
                self.pen.fill(slice(&cut(b, 10.0), SIDE, at - 40.0, at), clear(self.k.accent, 0.55 * (1.0 - t)));
            }
            self.mid(s.clone(), b, 15.0, MEDIUM, self.k.on);
        }
        if let Some((act, at)) = &app.drag {
            let s = act.name();
            let w = width(&s, 15.0, BOLD) + 30.0;
            // Its trail comes after it.
            for (i, ms) in [260, 180, 110].into_iter().enumerate() {
                let (x, y) = (self.m.slide(("trail x", i), at.x, ms), self.m.slide(("trail y", i), at.y, ms));
                if (x - at.x).hypot(y - at.y) > 2.0 {
                    self.pen.fill(cut(rect(x + 12.0, y + 10.0, w, 34.0), 8.0), clear(self.k.accent, 0.10 + 0.07 * i as f32));
                }
            }
            let p = self.m.go("chip", 0.0, 1.0, 200, Ease::Lock);
            let b = rect(at.x + 12.0, at.y + 10.0, w, 34.0);
            self.pen.fill(cut(b + Vector::new(3.0, 7.0) * p, 8.0), clear(Color::BLACK, 0.35));
            self.pen.fill(cut(b, 8.0), self.k.accent);
            self.mid(s, b, 15.0, BOLD, self.k.on);
        } else {
            for i in 0..3 {
                self.m.forget(("trail x", i));
                self.m.forget(("trail y", i));
            }
            self.m.forget("chip");
        }
        if let Some((b, from, at)) = app.beat.bound
            && let Some(t) = self.m.since(Some(at), (FLIES * 1000.0) as u16)
            && let Some(to) = self.pen.scene.hit(&Id::Button(b)).map(|h| bounds(&h.shape).center())
        {
            // A bow, not a line, with its trail behind it.
            for (i, late) in [0.30, 0.22, 0.14, 0.07, 0.0].into_iter().enumerate() {
                let t = (t - late).max(0.0);
                let t = t * t * (3.0 - 2.0 * t);
                let o = from + (to - from) * t + Vector::new(0.0, -70.0 * (t * std::f32::consts::PI).sin());
                let (w, h) = (54.0 - 36.0 * t, 20.0 - 10.0 * t);
                let c = if i == 4 { mix(self.k.accent, Color::WHITE, 0.35) } else { clear(self.k.accent, 0.12 + 0.09 * i as f32) };
                self.pen.fill(lean(rect(o.x - w / 2.0, o.y - h / 2.0, w, h)), c);
            }
        }
    }
}

/// How much of a word the highlight is under.
fn under(light: Rectangle, word: Rectangle) -> f32 {
    let x = word.center_x();
    if (light.y - word.y).abs() > word.height / 2.0 { 0.0 } else { ((x - light.x).min(light.x + light.width - x) / 14.0).clamp(0.0, 1.0) }
}

/// The first part of a line, 0 to 1.
fn part(line: &[Point], p: f32) -> Vec<Point> {
    let mut left = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() * p.clamp(0.0, 1.0);
    let mut out = vec![line[0]];
    for w in line.windows(2) {
        let long = w[0].distance(w[1]);
        if left < long {
            out.push(w[0] + (w[1] - w[0]) * (left / long));
            break;
        }
        left -= long;
        out.push(w[1]);
    }
    out
}

pub fn hex_code([r, g, b]: [u8; 3]) -> String {
    format!("{r:02X}{g:02X}{b:02X}")
}

fn diamond(o: Point, r: f32) -> Vec<Point> {
    spin(o, r, 0.0)
}
/// A diamond turned by an angle.
fn spin(o: Point, r: f32, turn: f32) -> Vec<Point> {
    (0..4).map(|i| i as f32 * std::f32::consts::FRAC_PI_2 + turn).map(|a| Point::new(o.x + a.sin() * r, o.y - a.cos() * r)).collect()
}

/// Pushes things on a line apart until none overlap, inside its ends. They are in order and stay so.
fn spread(x: &mut [f32], wide: &[f32], from: f32, to: f32) {
    let gap = |i: usize| (wide[i] + wide[i + 1]) / 2.0 - 12.0;
    for _ in 0..40 {
        for i in 0..x.len().saturating_sub(1) {
            let over = gap(i) - (x[i + 1] - x[i]);
            if over > 0.0 {
                x[i] -= over / 2.0;
                x[i + 1] += over / 2.0;
            }
        }
        for (x, w) in x.iter_mut().zip(wide) {
            *x = x.clamp(from + w / 2.0, to - w / 2.0);
        }
    }
}
