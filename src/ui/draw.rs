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

/// Draws into a scene. What it draws can be moved, faded and clipped as a whole.
pub struct Pen {
    pub scene: Scene,
    pub layer: usize,
    shift: Vector,
    alpha: f32,
    /// How strong words are on top of that.
    ink: f32,
    clip: Option<Rectangle>,
    /// Whether what's drawn can be used: not while it leaves.
    live: bool,
}

impl Pen {
    pub fn new(size: Size) -> Pen {
        Pen { scene: Scene { size, ..Scene::default() }, layer: 0, shift: Vector::ZERO, alpha: 1.0, ink: 1.0, clip: None, live: true }
    }

    pub fn moved(&mut self, by: Vector, alpha: f32, ink: f32, live: bool, draw: impl FnOnce(&mut Pen)) {
        if alpha <= 0.003 {
            return;
        }
        let old = (self.shift, self.alpha, self.ink, self.live);
        (self.shift, self.alpha, self.ink, self.live) = (old.0 + by, old.1 * alpha, old.2 * ink, old.3 && live);
        draw(self);
        (self.shift, self.alpha, self.ink, self.live) = old;
    }

    pub fn clipped(&mut self, to: Rectangle, draw: impl FnOnce(&mut Pen)) {
        let old = self.clip;
        let to = to + self.shift;
        let Some(new) = old.map_or(Some(to), |o| o.intersection(&to)) else { return };
        self.clip = Some(new);
        draw(self);
        self.clip = old;
    }

    fn put(&mut self, op: Op) {
        self.scene.layers[self.layer].push((self.clip, op));
    }
    fn faded(&self, c: Color) -> Color {
        Color { a: c.a * self.alpha, ..c }
    }
    fn placed(&self, shape: impl IntoIterator<Item = Point>) -> Vec<Point> {
        shape.into_iter().map(|p| p + self.shift).collect()
    }

    pub fn fill(&mut self, shape: Vec<Point>, color: Color) {
        let (shape, color) = (self.placed(shape), self.faded(color));
        if color.a > 0.003 {
            self.put(Op::Fill(shape, color));
        }
    }
    pub fn slope(&mut self, shape: Vec<Point>, from: Point, to: Point, stops: &[(f32, Color)]) {
        let stops = stops.iter().map(|&(t, c)| (t, self.faded(c))).collect();
        let op = Op::Slope(self.placed(shape), from + self.shift, to + self.shift, stops);
        self.put(op);
    }
    pub fn line(&mut self, points: Vec<Point>, width: f32, color: Color) {
        let op = Op::Line(self.placed(points), width, self.faded(color), false);
        self.put(op);
    }
    pub fn ring(&mut self, points: Vec<Point>, width: f32, color: Color) {
        let op = Op::Line(self.placed(points), width, self.faded(color), true);
        self.put(op);
    }
    pub fn dot(&mut self, at: Point, r: f32, color: Color) {
        let op = Op::Dot(at + self.shift, r, self.faded(color));
        self.put(op);
    }
    pub fn image(&mut self, piece: &Piece, at: Rectangle, alpha: f32) {
        let a = alpha * self.alpha;
        if a > 0.003 {
            let op = Op::Image(piece.handle.clone(), at + self.shift, a);
            self.put(op);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn words(&mut self, s: impl Into<String>, x: f32, y: f32, size: f32, font: Font, color: Color, side: Side) {
        let color = self.faded(Color { a: color.a * self.ink, ..color });
        if color.a > 0.003 {
            let at = Point::new(x, y) + self.shift;
            self.put(Op::Words(Words { s: s.into(), at, size, font, color, side }));
        }
    }
    pub fn hit(&mut self, id: Id, shape: Vec<Point>, cursor: mouse::Interaction) {
        if self.live {
            let shape = self.placed(shape);
            self.scene.hits.push(Hit { id, shape, clip: self.clip, cursor });
        }
    }
    pub fn scroll(&mut self, id: Id, area: Rectangle, most: f32) {
        if self.live {
            self.scene.scrolls.push(Scroll { id, area: area + self.shift, most });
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
        self.scene.layers[self.layer]
            .chunk_by(|a, b| a.0 == b.0)
            .map(|run| {
                let mut f = Frame::with_bounds(renderer, run[0].0.unwrap_or(Rectangle::with_size(b.size())));
                run.iter().for_each(|o| paint(&mut f, &o.1));
                f.into_geometry()
            })
            .collect()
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
