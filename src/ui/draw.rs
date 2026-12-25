//! The scene: shapes, words and pictures in layers, and the areas that react to the pointer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::Paragraph as _;
use iced::font::{Family, Weight};
use iced::widget::canvas::{self, Frame, LineCap, LineJoin, Path, Stroke, gradient};
use iced::widget::image::Handle;
use iced::{Color, Event, Font, Pixels, Point, Rectangle, Renderer, Size, Theme, Vector, alignment, mouse, window};

use super::{Id, Message};
use crate::picture::{Piece, inside};

const fn chakra(weight: Weight) -> Font {
    Font { family: Family::Name("Chakra Petch"), weight, ..Font::DEFAULT }
}
pub const BODY: Font = chakra(Weight::Normal);
pub const MEDIUM: Font = chakra(Weight::Medium);
pub const BOLD: Font = chakra(Weight::Semibold);

pub const LAYERS: usize = 6;

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle { x, y, width, height }
}

/// How wide words are, remembered.
pub fn width(s: &str, size: f32, font: Font) -> f32 {
    thread_local!(static SEEN: RefCell<HashMap<(String, u32, Weight), f32>> = RefCell::default());
    SEEN.with_borrow_mut(|seen| {
        *seen.entry((s.to_string(), size.to_bits(), font.weight)).or_insert_with(|| {
            Paragraph::with_text(iced::advanced::text::Text {
                content: s,
                bounds: Size::new(f32::INFINITY, f32::INFINITY),
                size: Pixels(size),
                line_height: Default::default(),
                font,
                align_x: Default::default(),
                align_y: alignment::Vertical::Top,
                shaping: Default::default(),
                wrapping: Default::default(),
            })
            .min_bounds()
            .width
        })
    })
}

/// Cuts words that don't fit, with an ellipsis.
pub fn fit(s: &str, size: f32, font: Font, max: f32) -> String {
    if width(s, size, font) <= max {
        return s.to_string();
    }
    let mut cut: String = s.to_string();
    while cut.pop().is_some() && width(&format!("{}…", cut.trim_end()), size, font) > max {}
    format!("{}…", cut.trim_end())
}

/// Breaks a sentence into lines.
pub fn wrap(s: &str, size: f32, font: Font, max: f32) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in s.split_whitespace() {
        let last = lines.last_mut().expect("starts with one");
        let longer = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if last.is_empty() || width(&longer, size, font) <= max { *last = longer } else { lines.push(word.to_string()) }
    }
    lines
}

/// A plate leaning at the angle of the mouse's own DPI lights.
pub fn lean(r: Rectangle) -> Vec<Point> {
    let s = r.height * 0.554;
    vec![Point::new(r.x, r.y), Point::new(r.x + r.width - s, r.y), Point::new(r.x + r.width, r.y + r.height), Point::new(r.x + s, r.y + r.height)]
}
/// A plate with two corners cut off at the same angle.
pub fn cut(r: Rectangle, c: f32) -> Vec<Point> {
    let (right, bottom, d) = (r.x + r.width, r.y + r.height, c / 0.554);
    vec![Point::new(r.x, r.y), Point::new(right - c, r.y), Point::new(right, r.y + d), Point::new(right, bottom), Point::new(r.x + c, bottom), Point::new(r.x, bottom - d)]
}
pub fn square(r: Rectangle) -> Vec<Point> {
    vec![Point::new(r.x, r.y), Point::new(r.x + r.width, r.y), Point::new(r.x + r.width, r.y + r.height), Point::new(r.x, r.y + r.height)]
}

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Middle,
    Right,
}

pub struct Words {
    pub s: String,
    /// The side it's lined up by, halfway up.
    pub at: Point,
    pub size: f32,
    pub font: Font,
    pub color: Color,
    pub side: Side,
}

pub enum Op {
    Fill(Vec<Point>, Color),
    Slope(Vec<Point>, Point, Point, Vec<(f32, Color)>),
    Line(Vec<Point>, f32, Color, bool),
    Dot(Point, f32, Color),
    Words(Words),
    Image(Handle, Rectangle, f32),
}

pub struct Hit {
    pub id: Id,
    pub shape: Vec<Point>,
    pub clip: Option<Rectangle>,
    pub cursor: mouse::Interaction,
}

/// Something the wheel moves, and how far it can go.
pub struct Scroll {
    pub id: Id,
    pub area: Rectangle,
    pub most: f32,
}

#[derive(Default)]
pub struct Scene {
    pub size: Size,
    pub layers: [Vec<(Option<Rectangle>, Op)>; LAYERS],
    pub hits: Vec<Hit>,
    pub scrolls: Vec<Scroll>,
    /// Where the mouse's picture is, and how big.
    pub place: (Point, f32),
    /// What each layer became, kept while only the mouse moves. None until a layer is drawn the second time.
    drawn: [RefCell<Option<Vec<canvas::Cache>>>; LAYERS],
}

impl Scene {
    pub fn at(&self, p: Point) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| h.clip.is_none_or(|c| c.contains(p)) && inside(&h.shape, p))
    }
    pub fn hit(&self, id: &Id) -> Option<&Hit> {
        self.hits.iter().rev().find(|h| h.id == *id)
    }
}

pub fn bounds(shape: &[Point]) -> Rectangle {
    let (mut a, mut b) = (Point::new(f32::MAX, f32::MAX), Point::new(f32::MIN, f32::MIN));
    for p in shape {
        a = Point::new(a.x.min(p.x), a.y.min(p.y));
        b = Point::new(b.x.max(p.x), b.y.max(p.y));
    }
    rect(a.x, a.y, b.x - a.x, b.y - a.y)
}

/// How far a point is along a direction.
pub fn along(way: Vector, p: Point) -> f32 {
    way.x * p.x + way.y * p.y
}

/// The part of a shape between two lines across a direction.
pub fn slice(shape: &[Point], way: Vector, from: f32, to: f32) -> Vec<Point> {
    let half = |shape: &[Point], over: &dyn Fn(Point) -> f32| {
        let mut out = Vec::with_capacity(shape.len() + 2);
        for (i, &a) in shape.iter().enumerate() {
            let b = shape[(i + 1) % shape.len()];
            let (x, y) = (over(a), over(b));
            if x >= 0.0 {
                out.push(a);
            }
            if (x >= 0.0) != (y >= 0.0) {
                out.push(a + (b - a) * (x / (x - y)));
            }
        }
        out
    };
    half(&half(shape, &|p| along(way, p) - from), &|p| to - along(way, p))
}

/// Something on its way in or out: only what lies between two lines is there.
#[derive(Clone, Copy)]
pub struct Veil {
    pub way: Vector,
    pub from: f32,
    pub to: f32,
    /// How strong its words are.
    pub ink: f32,
    /// Whether it can be used: not while it leaves.
    pub live: bool,
}
/// Words don't get cut. They fade in over this much behind the edge.
pub const INK: f32 = 36.0;

impl Veil {
    fn over(&self, op: Op) -> Option<Op> {
        let there = |p: Point| (self.from..=self.to).contains(&along(self.way, p));
        let left = |s: Vec<Point>| Some(if s.iter().all(|&p| there(p)) { s } else { slice(&s, self.way, self.from, self.to) }).filter(|s| s.len() > 2);
        Some(match op {
            Op::Fill(s, c) => Op::Fill(left(s)?, c),
            Op::Slope(s, a, b, stops) => Op::Slope(left(s)?, a, b, stops),
            Op::Line(s, w, c, close) if !s.iter().all(|&p| there(p)) => {
                // The first stretch of it that's inside. A closed one is opened where it comes in.
                let mut s = s;
                if close {
                    let start = (0..s.len()).find(|&i| !there(s[i]) && there(s[(i + 1) % s.len()]))?;
                    s.rotate_left(start);
                    s.push(s[0]);
                }
                let mut out = Vec::new();
                for (&a, &b) in s.iter().zip(&s[1..]) {
                    let (x, y) = (along(self.way, a), along(self.way, b));
                    let cut = |v: f32| if x == y { a } else { a + (b - a) * ((v.clamp(self.from, self.to) - x) / (y - x)) };
                    if there(a) || there(b) {
                        if out.is_empty() {
                            out.push(cut(x));
                        }
                        out.push(cut(y));
                    } else if !out.is_empty() {
                        break;
                    }
                }
                (out.len() > 1).then_some(Op::Line(out, w, c, false))?
            }
            Op::Dot(p, ..) if !there(p) => return None,
            Op::Words(mut w) => {
                // By both its ends, or it would stick out over the edge.
                let long = width(&w.s, w.size, w.font);
                let x = w.at.x - match w.side {
                    Side::Left => 0.0,
                    Side::Middle => long / 2.0,
                    Side::Right => long,
                };
                let ends = [x, x + long].map(|x| along(self.way, Point::new(x, w.at.y)));
                let (near, far) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
                w.color.a *= self.ink * ((self.to - far) / INK).clamp(0.0, 1.0) * ((near - self.from) / INK + 1.0).clamp(0.0, 1.0);
                (w.color.a > 0.003).then_some(Op::Words(w))?
            }
            op => op,
        })
    }
}

/// Draws into a scene. What it draws can be clipped and veiled as a whole.
pub struct Pen {
    pub scene: Scene,
    pub layer: usize,
    clip: Option<Rectangle>,
    veils: Vec<Veil>,
    /// How strong everything is that's drawn now.
    pub fade: f32,
}

impl Pen {
    pub fn new(size: Size) -> Pen {
        Pen { scene: Scene { size, ..Scene::default() }, layer: 0, clip: None, veils: Vec::new(), fade: 1.0 }
    }

    pub fn clipped(&mut self, to: Rectangle, draw: impl FnOnce(&mut Pen)) {
        let old = self.clip;
        let Some(new) = old.map_or(Some(to), |o| o.intersection(&to)) else { return };
        self.clip = Some(new);
        draw(self);
        self.clip = old;
    }

    pub fn veiled(&mut self, v: Veil, draw: impl FnOnce(&mut Pen)) {
        self.veils.push(v);
        draw(self);
        self.veils.pop();
    }

    fn put(&mut self, op: Op) {
        if let Some(mut op) = self.veils.iter().try_fold(op, |op, v| v.over(op)) {
            match &mut op {
                Op::Fill(_, c) | Op::Line(_, _, c, _) | Op::Dot(_, _, c) | Op::Words(Words { color: c, .. }) => c.a *= self.fade,
                Op::Slope(.., stops) => stops.iter_mut().for_each(|s| s.1.a *= self.fade),
                Op::Image(.., a) => *a *= self.fade,
            }
            self.scene.layers[self.layer].push((self.clip, op));
        }
    }
    fn live(&self) -> bool {
        self.veils.iter().all(|v| v.live)
    }

    pub fn fill(&mut self, shape: Vec<Point>, color: Color) {
        if color.a > 0.003 && shape.len() > 2 {
            self.put(Op::Fill(shape, color));
        }
    }
    pub fn slope(&mut self, shape: Vec<Point>, from: Point, to: Point, stops: &[(f32, Color)]) {
        if shape.len() > 2 {
            self.put(Op::Slope(shape, from, to, stops.to_vec()));
        }
    }
    pub fn line(&mut self, points: Vec<Point>, width: f32, color: Color) {
        self.put(Op::Line(points, width, color, false));
    }
    pub fn ring(&mut self, points: Vec<Point>, width: f32, color: Color) {
        self.put(Op::Line(points, width, color, true));
    }
    pub fn dot(&mut self, at: Point, r: f32, color: Color) {
        self.put(Op::Dot(at, r, color));
    }
    pub fn image(&mut self, piece: &Piece, at: Rectangle, alpha: f32) {
        if alpha > 0.003 {
            self.put(Op::Image(piece.handle.clone(), at, alpha));
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn words(&mut self, s: impl Into<String>, x: f32, y: f32, size: f32, font: Font, color: Color, side: Side) {
        if color.a > 0.003 {
            self.put(Op::Words(Words { s: s.into(), at: Point::new(x, y), size, font, color, side }));
        }
    }
    /// What's on its way in can already be used where it will be.
    pub fn hit(&mut self, id: Id, shape: Vec<Point>, cursor: mouse::Interaction) {
        if self.live() {
            self.scene.hits.push(Hit { id, shape, clip: self.clip, cursor });
        }
    }
    pub fn scroll(&mut self, id: Id, area: Rectangle, most: f32) {
        if self.live() {
            self.scene.scrolls.push(Scroll { id, area, most });
        }
    }
}

pub fn path(points: &[Point], close: bool) -> Path {
    Path::new(|b| {
        for (i, &p) in points.iter().enumerate() {
            if i == 0 { b.move_to(p) } else { b.line_to(p) }
        }
        if close {
            b.close();
        }
    })
}

fn paint(f: &mut Frame, op: &Op) {
    match op {
        Op::Fill(s, c) => f.fill(&path(s, true), *c),
        Op::Slope(s, a, b, stops) => f.fill(&path(s, true), gradient::Linear::new(*a, *b).add_stops(stops.iter().map(|&(offset, color)| iced::gradient::ColorStop { offset, color }))),
        Op::Line(s, w, c, close) => {
            let stroke = Stroke { line_join: LineJoin::Miter, line_cap: LineCap::Butt, ..Stroke::default() };
            f.stroke(&path(s, *close), stroke.with_color(*c).with_width(*w));
        }
        Op::Dot(p, r, c) => f.fill(&Path::circle(*p, *r), *c),
        Op::Words(w) => f.fill_text(canvas::Text {
            content: w.s.clone(),
            position: w.at,
            color: w.color,
            size: Pixels(w.size),
            font: w.font,
            align_x: match w.side {
                Side::Left => iced::advanced::text::Alignment::Left,
                Side::Middle => iced::advanced::text::Alignment::Center,
                Side::Right => iced::advanced::text::Alignment::Right,
            },
            align_y: alignment::Vertical::Center,
            ..canvas::Text::default()
        }),
        Op::Image(h, r, a) => f.draw_image(*r, canvas::Image::new(h.clone()).opacity(*a)),
    }
}

/// One layer of the scene. Layers keep pictures and words in order: within one, words lie on pictures and pictures on shapes.
pub struct Sheet {
    pub scene: Rc<Scene>,
    pub layer: usize,
}

impl canvas::Program<Message> for Sheet {
    type State = ();

    fn draw(&self, (): &(), renderer: &Renderer, _: &Theme, b: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        // Each clipped run is a piece of its own: inside one frame, clipped shapes would end up under the others.
        let runs = self.scene.layers[self.layer].chunk_by(|a, b| a.0 == b.0);
        let place = |run: &[(Option<Rectangle>, Op)]| run[0].0.unwrap_or(Rectangle::with_size(b.size()));
        let draw = |run: &[(Option<Rectangle>, Op)], f: &mut Frame| run.iter().for_each(|o| paint(f, &o.1));
        let mut drawn = self.scene.drawn[self.layer].borrow_mut();
        // Keeping it costs more than drawing it once, so a scene that's replaced at every picture isn't kept.
        let Some(kept) = &mut *drawn else {
            *drawn = Some(Vec::new());
            return runs
                .map(|run| {
                    let mut f = Frame::with_bounds(renderer, place(run));
                    draw(run, &mut f);
                    f.into_geometry()
                })
                .collect();
        };
        kept.resize_with(runs.clone().count(), canvas::Cache::new);
        runs.zip(kept).map(|(run, c)| c.draw_with_bounds(renderer, place(run), |f| draw(run, f))).collect()
    }
}

/// The pointer: turns what happens over the scene into messages.
pub struct Hands {
    pub scene: Rc<Scene>,
    pub dragging: bool,
}

#[derive(Default)]
pub struct Held {
    over: Option<Id>,
    down: bool,
}

impl canvas::Program<Message> for Hands {
    type State = Held;

    fn update(&self, held: &mut Held, event: &Event, b: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Message>> {
        use canvas::Action;
        if let Event::Window(window::Event::RedrawRequested(_)) = event
            && b.size() != self.scene.size
        {
            return Some(Action::publish(Message::Resized(b.size())));
        }
        let at = cursor.position_in(b);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                held.down = true;
                let at = at?;
                Some(Action::publish(Message::Press(self.scene.at(at).map(|h| h.id), at)).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if held.down => {
                held.down = false;
                let at = cursor.position_from(b.position()).unwrap_or(Point::new(-1.0, -1.0));
                Some(Action::publish(Message::Release(self.scene.at(at).map(|h| h.id))))
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let y = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (x + y) * 60.0,
                    mouse::ScrollDelta::Pixels { x, y } => x + y,
                };
                Some(Action::publish(Message::Wheel(at?, y)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if held.down => cursor.position_from(b.position()).map(|p| Action::publish(Message::Drag(self.scene.at(p).map(|h| h.id), p))),
            Event::Mouse(_) | Event::Window(window::Event::RedrawRequested(_)) => {
                let over = at.and_then(|p| self.scene.at(p)).map(|h| h.id);
                (over != held.over).then(|| {
                    held.over.clone_from(&over);
                    Action::publish(Message::Hover(over))
                })
            }
            _ => None,
        }
    }

    fn draw(&self, _: &Held, _: &Renderer, _: &Theme, _: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        Vec::new()
    }

    fn mouse_interaction(&self, _: &Held, b: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if self.dragging {
            return mouse::Interaction::Grabbing;
        }
        cursor.position_in(b).and_then(|p| self.scene.at(p)).map_or(mouse::Interaction::default(), |h| h.cursor)
    }
}
