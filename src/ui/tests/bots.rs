//! Two testers that use the whole window by themselves, with the same messages a pointer and a keyboard make.
//! `person` does what people do, at a person's pace, and looks whether it did what it says.
//! `breaker` does everything nobody should. `BOT_SEEDS=2000 cargo test breaker` lets it try for longer.
//! What either did can be played in the real window: `BOT_SCRIPT=file` writes it down.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Receiver;

use iced::Color;

use super::*;
use crate::ui::draw::{Op, Side, bounds};
use crate::ui::scene::OFF_INK;

const NASTY: [&str; 14] = [
    "", " ", "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWW", "iiiiiiiiiiiiiiiiiiiiiiii", "🐭🐭🐭🐭🐭🐭🐭🐭🐭🐭🐭🐭🐭", "Tiếng Việt có dấu đây nhé", "雪風雪風雪風雪風雪風雪風雪風雪風", "\u{202e}abc",
    "a\nb\tc", "'; rm -rf ~; '", "\\\"{}%s%n", "99999999999999999999", "-1", "0",
];
const SIZES: [(f32, f32); 9] = [(1240.0, 760.0), (900.0, 560.0), (660.0, 408.0), (1920.0, 1080.0), (1100.0, 680.0), (3000.0, 700.0), (700.0, 1400.0), (300.0, 200.0), (1241.0, 761.0)];

struct Bot {
    a: App,
    heard: Receiver<Order>,
    _ear: std::os::unix::net::UnixStream,
    /// What the mouse will answer, and after how many more pictures.
    answers: VecDeque<(u32, News)>,
    now: Instant,
    window: Size,
    at: Point,
    over: Option<Id>,
    down: bool,
    dice: u64,
    /// The last things done, and all of it for the real window.
    trail: VecDeque<String>,
    script: String,
    /// How long words lie on each other already.
    crossing: BTreeMap<(String, String, usize), f32>,
    /// Looks at every picture, not only at rest.
    close: bool,
    /// This may change things without an undo step: Undo itself, or another program.
    free: bool,
    /// Milliseconds not written down yet.
    rest: f32,
    flaws: BTreeMap<String, String>,
}

impl Bot {
    fn new(seed: u64) -> Bot {
        let (a, heard, ear) = wired();
        let now = a.motion.now.get();
        Bot {
            a,
            heard,
            _ear: ear,
            answers: VecDeque::new(),
            now,
            window: USUAL,
            at: Point::new(20.0, 700.0),
            over: None,
            down: false,
            dice: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            trail: VecDeque::new(),
            script: String::new(),
            rest: 0.0,
            crossing: BTreeMap::new(),
            close: false,
            free: false,
            flaws: BTreeMap::new(),
        }
    }
    fn roll(&mut self, n: usize) -> usize {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice >> 20) as usize % n.max(1)
    }
    fn flaw(&mut self, what: impl Into<String>) {
        let trail = self.trail.iter().cloned().collect::<Vec<_>>().join(" › ");
        let at = format!("[{}×{} at {:.0}%, open {:?}{}] ", self.window.width, self.window.height, self.a.scale * 100.0, self.a.set.open, if self.a.page.is_some() { ", settings" } else { "" });
        self.flaws.entry(what.into()).or_insert(at + &trail);
    }
    fn expect(&mut self, ok: bool, what: &str) {
        if !ok {
            self.flaw(what);
        }
    }
    fn did(&mut self, what: String) {
        self.trail.push_back(what);
        if self.trail.len() > 14 {
            self.trail.pop_front();
        }
    }
    fn play(&mut self, line: &str) {
        if self.rest >= 1.0 {
            let _ = writeln!(self.script, "w {}", self.rest as u32);
            self.rest = 0.0;
        }
        let _ = writeln!(self.script, "{line}");
    }
    /// Takes a picture in the real window.
    fn look(&mut self, name: &str) {
        self.play(&format!("p {name}"));
        self.still_fine();
    }
    /// Comes to rest, as it should, and can be read.
    fn still_fine(&mut self) {
        for _ in 0..200 {
            if !self.a.motion.moving.get() && self.answers.is_empty() {
                break;
            }
            self.frame(10.0);
        }
        if self.a.motion.moving.get() && self.a.status().0 != "Saving" {
            self.flaw("something never comes to rest");
        }
        self.ends_where_it_should();
        self.reads_well();
    }

    fn send(&mut self, m: Message) {
        let _ = self.a.update(m);
        self.sound();
    }
    /// What the window itself does before each picture.
    fn frame(&mut self, ms: f32) {
        self.now += Duration::from_secs_f32(ms / 1000.0);
        self.rest += ms;
        for _ in 0..3 {
            let size = self.window * (1.0 / self.a.scale);
            if (self.a.size.width - size.width).abs() + (self.a.size.height - size.height).abs() < 0.01 {
                break;
            }
            self.send(Message::Resized(size));
        }
        if self.a.plays() || self.a.motion.moving.get() {
            self.send(Message::Frame(self.now));
        } else {
            self.a.motion.now.set(self.now);
        }
        if self.close && self.a.motion.moving.get() {
            self.moves_well(ms);
        }
        self.serve();
        let over = self.under();
        if !self.down && over != self.over {
            self.over = over;
            self.send(Message::Hover(over));
        }
    }
    fn wait(&mut self, ms: u32) {
        (0..ms.div_ceil(10)).for_each(|_| self.frame(10.0));
    }
    /// The mouse does what it's told, a little later.
    fn serve(&mut self) {
        while let Ok(o) = self.heard.try_recv() {
            let late = 3 + self.roll(40) as u32;
            match o {
                Order::Save(m) => self.answers.push_back((late, News::Saved(m))),
                Order::Restore => self.answers.push_back((late, News::Found { memory: Arc::new(crate::mouse::fake::memory()), slot: 0, level: 0, firmware: "U1".into(), backup: true })),
                Order::Light(_) | Order::Select(_) | Order::Level(_) => {}
            }
        }
        if let Some((late, _)) = self.answers.front_mut() {
            *late = late.saturating_sub(1);
            if *late == 0 {
                let news = self.answers.pop_front().unwrap().1;
                self.send(Message::News(news));
            }
        }
    }
    /// The clock on the wall goes on too: things get saved, messages go away.
    fn second(&mut self) {
        self.a.dirty = self.a.dirty.and_then(|d| d.checked_sub(Duration::from_secs(1)));
        if let Some(t) = &mut self.a.toast {
            t.1 = t.1.checked_sub(Duration::from_secs(1)).unwrap_or(t.1);
        }
        // The window has no clock running otherwise.
        if self.a.toast.is_some() || self.a.dirty.is_some() {
            self.send(Message::Tick);
        }
    }

    fn under(&self) -> Option<Id> {
        self.a.at(self.at)
    }
    /// The text field the pointer is on. It takes the click for itself.
    fn field(&self) -> Option<Rectangle> {
        [self.a.typing_at(), self.a.name_at(), self.a.search_at()].into_iter().flatten().map(|r| Rectangle { height: r.height.max(30.0), ..r }).find(|r| r.contains(self.at))
    }
    fn point(&mut self, p: Point) {
        self.at = p;
        let on = Point::new(p.x * self.a.scale, p.y * self.a.scale);
        self.play(&format!("m {:.1} {:.1}", on.x, on.y));
        let over = self.under();
        if self.down {
            self.send(Message::Drag(over, p));
        } else if over != self.over {
            self.over = over;
            self.send(Message::Hover(over));
        }
    }
    fn press(&mut self) {
        self.play("d");
        if self.field().is_none() {
            self.down = true;
            let on = self.under();
            self.free |= matches!(on, Some(Id::Undo | Id::Redo));
            self.send(Message::Press(on, self.at));
        }
    }
    fn release(&mut self) {
        self.play("u");
        if std::mem::take(&mut self.down) {
            self.send(Message::Release(self.under()));
        }
    }
    fn key(&mut self, k: Named, mods: Modifiers) {
        self.free |= matches!(self.a.focus, Some(Id::Undo | Id::Redo));
        self.did(format!("{k:?}{}", if mods.is_empty() { "" } else { "+" }));
        let name = match k {
            Named::Escape => "Escape",
            Named::Enter => "Return",
            Named::Tab => "Tab",
            Named::Delete => "Delete",
            Named::ArrowLeft => "Left",
            Named::ArrowRight => "Right",
            Named::ArrowUp => "Up",
            Named::ArrowDown => "Down",
            _ => "space",
        };
        self.play(&format!("k {}{name}", if mods.shift() { "-M shift -k " } else { "-k " }));
        let in_field = self.a.typing.is_some() || self.a.popup.as_ref().is_some_and(Popup::named);
        if k == Named::Enter && in_field { self.send(Message::Named) } else { self.send(Message::Key(Key::Named(k), mods, false, None)) }
    }
    fn letter(&mut self, c: char, mods: Modifiers) {
        self.free |= mods.control();
        self.did(format!("{c}{}", if mods.is_empty() { "" } else { "+" }));
        self.play(&format!("k {}{c}{}", if mods.control() { "-M ctrl " } else { "" }, if mods.control() { " -m ctrl" } else { "" }));
        let place = match c {
            'a' => iced::keyboard::key::Code::KeyA,
            'h' => iced::keyboard::key::Code::KeyH,
            'i' => iced::keyboard::key::Code::KeyI,
            'y' => iced::keyboard::key::Code::KeyY,
            _ => iced::keyboard::key::Code::KeyZ,
        };
        self.send(Message::Key(Key::Character(c.to_string().into()), mods, false, Some(place)));
        self.wait(40);
        self.send(Message::KeyUp(place));
    }
    /// Types over what's in the open text field.
    fn write(&mut self, s: &str) {
        self.did(format!("types “{s}”"));
        self.play(&format!("t {s}"));
        if self.a.typing.is_some() {
            self.send(Message::Typed(s.into()));
        } else if self.a.name_at().is_some() {
            self.send(Message::Name(s.into()));
        } else if self.a.search_at().is_some() {
            self.send(Message::Search(s.into()));
        }
    }

    /// What must be true after everything, whatever was done.
    fn sound(&mut self) {
        let mut bad: Vec<String> = Vec::new();
        {
            let a = &self.a;
            let d = &a.doc;
            let p = &d.profiles[a.cur.min(d.profiles.len() - 1)];
            if a.cur >= d.profiles.len() || a.level >= p.dpi.len() || (!d.macros.is_empty() && a.mac >= d.macros.len()) {
                bad.push("something chosen isn't there any more".into());
            }
            for p in &d.profiles {
                if !p.dpi.windows(2).all(|w| w[0] < w[1]) || p.dpi.iter().any(|v| !(100..=25_600).contains(v)) || p.start >= p.dpi.len() || p.shift >= p.dpi.len() {
                    bad.push(format!("broken DPI levels: {:?}, start {}, shift {}", p.dpi, p.start, p.shift));
                }
                if !p.can_click() {
                    bad.push("a profile without a left click".into());
                }
            }
            if a.set.open.iter().filter(|m| m.at_bottom()).count() > 1 {
                bad.push("two bottom menus at once".into());
            }
            let fine = |p: &Point| p.x.is_finite() && p.y.is_finite();
            let paint = |c: &Color| [c.r, c.g, c.b, c.a].iter().all(|v| (-0.001..=1.001).contains(v));
            for (_, op) in a.scene.layers.iter().flatten() {
                let ok = match op {
                    Op::Fill(s, c) | Op::Line(s, _, c, _) => s.iter().all(fine) && paint(c),
                    Op::Slope(s, a, b, stops) => s.iter().chain([a, b]).all(fine) && stops.iter().all(|s| paint(&s.1)),
                    Op::Dot(p, r, c) => fine(p) && r.is_finite() && paint(c),
                    Op::Words(w) => fine(&w.at) && w.size > 0.0 && paint(&w.color),
                    Op::Image(_, r, a) => r.width.is_finite() && a.is_finite(),
                };
                if !ok {
                    bad.push(format!("can't be drawn: {}", if let Op::Words(w) = op { w.s.clone() } else { show(op) }));
                }
            }
        }
        bad.into_iter().for_each(|b| self.flaw(b));
    }

    /// Lets everything come to rest, then looks at the window closely.
    fn settle(&mut self) {
        if self.down {
            self.release();
        }
        // The first Escape ends waiting for a key, the second a recording.
        for _ in 0..2 {
            if self.a.capture.is_some() || self.a.recording.is_some() {
                self.key(Named::Escape, Modifiers::empty());
            }
        }
        for _ in 0..5 {
            self.wait(300);
            self.second();
        }
        self.wait(600);
        if self.a.mem.is_none() || !self.a.ready() {
            return;
        }
        if self.a.motion.moving.get() && self.a.status().0 != "Saving" {
            self.flaw("something never comes to rest");
        }
        if self.a.status().0 == "Saving" && self.answers.is_empty() {
            self.flaw("it says Saving for ever");
        }
        self.ends_where_it_should();
        self.reads_well();
        self.undoes();
        self.stores();
    }
    /// After every animation the window looks as if there had been none.
    fn ends_where_it_should(&mut self) {
        if self.a.status().0 == "Saving" {
            return;
        }
        let now = Motion::new();
        now.now.set(self.a.motion.now.get());
        now.still.set(true);
        let real = std::mem::replace(&mut self.a.motion, now);
        let still = self.a.build();
        self.a.motion = real;
        // Nothing asks for a new picture any more, so this is what stays on the screen.
        for (l, (a, b)) in self.a.scene.layers.iter().zip(&still.layers).enumerate() {
            let at = a.iter().zip(b).position(|(x, y)| !same(&x.1, &y.1));
            if a.len() != b.len() || at.is_some() {
                let show = |s: &[(Option<Rectangle>, Op)]| at.or(Some(a.len().min(b.len()))).and_then(|i| s.get(i)).map_or("nothing".into(), |o| show(&o.1));
                let words = |s: &[(Option<Rectangle>, Op)]| s.iter().filter_map(|o| if let Op::Words(w) = &o.1 { Some(w.s.clone()) } else { None }).collect::<Vec<_>>();
                let (x, y) = (words(a), words(b));
                let near = x.iter().zip(&y).find(|(p, q)| p != q).map(|(p, q)| format!(" near “{p}” / “{q}”")).unwrap_or_default();
                let what = format!("layer {l} stays wrong after an animation{near} ({} / {} things)\n      has   {}\n      wants {}", a.len(), b.len(), show(a), show(b));
                return self.flaw(what);
            }
        }
    }
    /// No words over other words, none cut off by the window, and nothing buried.
    fn reads_well(&mut self) {
        let (mut bad, piles) = self.piles(0.2);
        bad.extend(self.a.scene.layers.iter().flatten().filter_map(|(_, op)| if let Op::Words(w) = op { (w.color.a < 0.97 && w.color.a != OFF_INK).then(|| format!("“{}” stays half faded", w.s)) } else { None }));
        bad.extend(piles.into_iter().map(|(s, t, l)| format!("“{s}” and “{t}” lie on each other (layer {l})")));
        let a = &self.a;
        if a.popup.is_none() && a.page.is_none() {
            for h in a.scene.hits.iter().filter(|h| !matches!(h.id, Id::Panel(_))) {
                let b = bounds(&h.shape);
                let seen = h.clip.map_or(Some(b), |c| c.intersection(&b)).is_some_and(|b| b.width > 4.0 && b.height > 8.0);
                let free = (1..24).flat_map(|x| (1..12).map(move |y| Point::new(b.x + b.width * x as f32 / 24.0, b.y + b.height * y as f32 / 12.0))).any(|p| a.at(p) == Some(h.id));
                if seen && !free {
                    bad.push(format!("{:?} is buried", h.id));
                }
            }
        }
        bad.into_iter().for_each(|b| self.flaw(b));
    }
    /// Words outside the window, and words on other words, that can be seen this well.
    fn piles(&self, seen: f32) -> (Vec<String>, Vec<(String, String, usize)>) {
        let (mut out, mut piles) = (Vec::new(), Vec::new());
        let a = &self.a;
        for (l, layer) in a.scene.layers.iter().enumerate() {
            let words: Vec<(Rectangle, &str)> = layer
                .iter()
                .filter_map(|(clip, op)| {
                    let Op::Words(w) = op else { return None };
                    let long = draw::width(&w.s, w.size, w.font);
                    let x = w.at.x - match w.side { Side::Left => 0.0, Side::Middle => long / 2.0, Side::Right => long };
                    let r = Rectangle { x, y: w.at.y - w.size * 0.36, width: long, height: w.size * 0.72 };
                    let r = clip.map_or(Some(r), |c| c.intersection(&r))?;
                    (w.color.a > seen && !w.s.trim().is_empty()).then_some((r, w.s.as_str()))
                })
                .collect();
            for (i, (r, s)) in words.iter().enumerate() {
                if r.x < -0.5 || r.x + r.width > a.size.width + 0.5 || r.y < -0.5 || r.y + r.height > a.size.height + 0.5 {
                    out.push(format!("“{s}” leaves the window"));
                }
                for (q, t) in &words[i + 1..] {
                    if r.intersection(q).is_some_and(|x| x.width > 1.5 && x.height > 1.5) {
                        piles.push((s.to_string(), t.to_string(), l));
                    }
                }
            }
        }
        (out, piles)
    }
    /// Words may cross for a moment while things move, but not long enough to be read as a mess.
    fn moves_well(&mut self, ms: f32) {
        let most = std::env::var("BOT_MOST").ok().and_then(|v| v.parse().ok()).unwrap_or(35.0);
        let now = self.piles(0.5).1;
        self.crossing.retain(|k, _| now.contains(k));
        for k in now {
            let t = self.crossing.entry(k.clone()).or_default();
            *t += ms;
            if *t > most {
                self.flaw(format!("“{}” and “{}” lie on each other while they move (layer {})", k.0, k.1, k.2));
            }
        }
    }
    /// Every step back changes something, and all the way back and forth is where it was.
    fn undoes(&mut self) {
        let was = (self.a.doc.clone(), self.a.cur);
        let mut n = 0;
        while !self.a.undo.is_empty() {
            let before = self.a.doc.clone();
            self.a.back(false);
            n += 1;
            if before == self.a.doc {
                self.flaw("an undo step that does nothing");
            }
        }
        (0..n).for_each(|_| self.a.back(true));
        if (&self.a.doc, self.a.cur) != (&was.0, was.1) {
            self.flaw("undo and redo don't lead back");
        }
        // Looking at it changed nothing.
        self.a.dirty = None;
        (self.a.doc, self.a.cur) = was;
        self.send(Message::Tick);
    }
    /// What the mouse would keep is what's shown.
    fn stores(&mut self) {
        let Some(mem) = self.a.mem.clone() else { return };
        match mem.with(&self.a.doc) {
            Err(why) => {
                if !why.contains("room") && !why.contains("acro") {
                    self.flaw(format!("can't be saved: {why}"));
                }
            }
            Ok(new) => {
                let back = new.read(&self.a.doc.macros);
                let mut bad = Vec::new();
                for (p, q) in self.a.doc.profiles.iter().zip(&back.profiles) {
                    if p.name != q.name {
                        bad.push(format!("the name “{}” comes back as “{}”", p.name, q.name));
                    }
                    if (&p.dpi, p.start, p.shift, p.rate) != (&q.dpi, q.start, q.shift, q.rate) {
                        bad.push(format!("DPI {:?}/{}/{} comes back as {:?}/{}/{}", p.dpi, p.start, p.shift, q.dpi, q.start, q.shift));
                    }
                    for (x, y) in p.binds.iter().flatten().zip(q.binds.iter().flatten()) {
                        if matches!(x, Act::Code(_)) && x != y {
                            bad.push(format!("“{}” comes back as “{}”", x.name(), y.name()));
                        }
                    }
                }
                if back.profiles.len() != self.a.doc.profiles.len() {
                    bad.push(format!("{} profiles come back as {}", self.a.doc.profiles.len(), back.profiles.len()));
                }
                bad.into_iter().for_each(|b| self.flaw(b));
            }
        }
    }
}

fn show(op: &Op) -> String {
    let all = |s: &[Point]| { let b = bounds(s); format!("{} points at {:.1},{:.1} {:.1}×{:.1}", s.len(), b.x, b.y, b.width, b.height) };
    let c = |c: &Color| format!("rgba {:.2} {:.2} {:.2} {:.2}", c.r, c.g, c.b, c.a);
    match op {
        Op::Fill(s, p) => format!("fill {} {}", all(s), c(p)),
        Op::Line(s, w, p, _) => format!("line {} {} {w}", all(s), c(p)),
        Op::Slope(s, ..) => format!("slope {}", all(s)),
        Op::Dot(p, r, k) => format!("dot {:.1},{:.1} {r:.1} {}", p.x, p.y, c(k)),
        Op::Words(w) => format!("words “{}” at {:.1},{:.1} {}", w.s, w.at.x, w.at.y, c(&w.color)),
        Op::Image(..) => "image".into(),
    }
}
fn same(a: &Op, b: &Op) -> bool {
    let near = |p: &Point, q: &Point| (p.x - q.x).abs() < 0.6 && (p.y - q.y).abs() < 0.6;
    let all = |s: &[Point], t: &[Point]| s.len() == t.len() && s.iter().zip(t).all(|(p, q)| near(p, q));
    let paint = |c: &Color, d: &Color| [c.r - d.r, c.g - d.g, c.b - d.b, c.a - d.a].iter().all(|v| v.abs() < 0.02);
    match (a, b) {
        (Op::Fill(s, c), Op::Fill(t, d)) => all(s, t) && paint(c, d),
        (Op::Line(s, w, c, _), Op::Line(t, x, d, _)) => all(s, t) && paint(c, d) && (w - x).abs() < 0.1,
        (Op::Slope(s, ..), Op::Slope(t, ..)) => all(s, t),
        (Op::Dot(p, r, c), Op::Dot(q, s, d)) => near(p, q) && paint(c, d) && (r - s).abs() < 0.1,
        (Op::Words(w), Op::Words(x)) => w.s == x.s && near(&w.at, &x.at) && paint(&w.color, &x.color),
        (Op::Image(..), Op::Image(..)) => true,
        _ => false,
    }
}

/// How a person moves and clicks.
impl Bot {
    fn go_to(&mut self, p: Point) {
        let from = self.at;
        let n = (8.0 + from.distance(p) / 32.0) as usize;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let t = t * t * (3.0 - 2.0 * t);
            self.point(from + (p - from) * t);
            self.frame(10.0);
        }
    }
    fn aim(&mut self, id: Id) -> bool {
        self.did(format!("{id:?}"));
        if self.a.scene.hit(&id).is_none() {
            self.flaw(format!("{id:?} isn't there when it's wanted"));
            return false;
        }
        let p = self.a.middle(id);
        self.go_to(p);
        self.wait(120);
        if self.under() != Some(id) {
            // Its place moved while the hand was on its way: a person looks again.
            if self.a.scene.hit(&id).is_none() {
                self.flaw(format!("{id:?} goes away before it can be clicked"));
                return false;
            }
            let p = self.a.middle(id);
            self.go_to(p);
            self.wait(80);
            let ok = self.under() == Some(id);
            self.expect(ok, &format!("{id:?} can't be reached"));
        }
        true
    }
    fn click(&mut self, id: Id) {
        if self.aim(id) {
            self.press();
            self.wait(70);
            self.release();
            self.wait(450);
        }
    }
    /// A click that changes something: one undo step, and Undo and Redo lead there and back.
    fn change(&mut self, id: Id) {
        let (was, steps) = (self.a.doc.clone(), self.a.undo.len());
        self.click(id);
        self.one_step(&format!("{id:?}"), &was, steps);
    }
    fn one_step(&mut self, what: &str, was: &Doc, steps: usize) {
        let now = self.a.doc.clone();
        self.expect(now != *was, &format!("{what} changes nothing"));
        self.expect(self.a.undo.len() == steps + 1, &format!("{what} isn't one undo step"));
        self.click(Id::Undo);
        self.expect(self.a.doc == *was, &format!("Undo doesn't take {what} back"));
        self.click(Id::Redo);
        self.expect(self.a.doc == now, &format!("Redo doesn't bring {what} back"));
    }
    fn pull_to(&mut self, id: Id, x: f32, y: f32) {
        let (was, steps) = (self.a.doc.clone(), self.a.undo.len());
        let to = self.part(id, x, y);
        self.drag(id, to);
        self.one_step(&format!("dragging {id:?}"), &was, steps);
    }
    fn drag(&mut self, from: Id, to: Point) {
        if self.aim(from) {
            self.press();
            self.wait(90);
            self.go_to(to);
            self.wait(150);
            self.release();
            self.wait(450);
        }
    }
    fn part(&self, id: Id, x: f32, y: f32) -> Point {
        let b = bounds(&self.a.scene.hit(&id).unwrap_or_else(|| panic!("{id:?} isn't there")).shape);
        Point::new(b.x + b.width * x, b.y + b.height * y)
    }
    fn says(&self, s: &str) -> bool {
        self.a.words().iter().any(|w| w.contains(s))
    }
    /// The action with this name in the open list.
    fn action(&self, name: &str) -> Option<Id> {
        self.a.scene.hits.iter().map(|h| h.id).find(|id| if let Id::Act(g, i) = id { self.a.groups()[*g].1[*i].name() == name } else { false })
    }
    fn row(&self, name: &str) -> Id {
        Id::Row(self.a.rows().iter().position(|r| r.starts_with(name)).unwrap_or_else(|| panic!("no row {name}")))
    }
    fn dpi(&self) -> Vec<u16> {
        self.a.doc.profiles[self.a.cur].dpi.clone()
    }

    fn chores(&mut self) {
        let none = Modifiers::empty();
        self.wait(600);
        self.look("start");

        // A thumb button copies: click it, search, choose.
        self.click(Id::Button(4));
        self.look("thumb");
        let search = self.a.search_at().map(|r| r.center());
        self.expect(search.is_some(), "the search field isn't there after the menu opened");
        if let Some(p) = search {
            self.go_to(p);
            self.press();
            self.release();
            self.write("cut");
            self.wait(500);
            self.look("search");
            match self.action("Cut") {
                Some(id) => self.click(id),
                None => self.flaw("searching for “cut” doesn't find Cut"),
            }
            let ok = self.a.bound(4) == "Cut";
            self.expect(ok, "clicking Cut didn't put it on the button");
        }
        self.look("bound");
        self.click(Id::Undo);
        let ok = self.a.bound(4) != "Cut";
        self.expect(ok, "Undo didn't take Cut away");
        self.click(Id::Redo);
        // Drag one onto another button.
        if let Some(id) = self.action("Cut") {
            let to = self.a.middle(Id::Button(6));
            self.drag(id, to);
            let ok = self.a.bound(6) == "Cut";
            self.expect(ok, "dragging Cut onto a button didn't work");
        }
        self.click(Id::Bank(1));
        self.look("gshift");
        self.click(Id::Bank(0));
        self.click(Id::AllLabels);
        self.look("labels");
        self.click(Id::AllLabels);
        self.click(Id::Close(Menu::Buttons));

        // DPI: use another level, then type in it, add one, drag it, take it away.
        self.click(Id::Menu(Menu::Dpi));
        let other = usize::from(self.a.level == 0);
        self.click(Id::Level(other));
        let ok = self.a.level == other && self.a.typing.is_none();
        self.expect(ok, "the first click on a level should only use it");
        self.look("level");
        self.click(Id::Level(other));
        let ok = self.a.typing.is_some();
        self.expect(ok, "the second click on a level should open it");
        self.look("typing");
        self.write("2600");
        self.wait(300);
        self.key(Named::Enter, none);
        self.wait(500);
        let ok = self.dpi().contains(&2600) && self.a.typing.is_none();
        self.expect(ok, "2600 wasn't taken");
        self.change(Id::AddLevel);
        let n = self.dpi().len();
        let to = self.part(Id::Rail, 0.95, 0.5);
        self.drag(Id::Level(self.a.level), to);
        let ok = self.dpi().len() == n && self.dpi().last().is_some_and(|v| *v > 12_000);
        self.expect(ok, "dragging a level didn't move it");
        self.look("dragged");
        self.change(Id::StartLevel);
        self.change(Id::ShiftLevel);
        self.change(Id::DropLevel);
        self.change(Id::Rate(2));
        let ok = self.a.doc.profiles[self.a.cur].rate == RATES[2];
        self.expect(ok, "the reports per second didn't change");
        self.second();
        self.wait(700);

        // Lights.
        self.click(Id::Menu(Menu::Lights));
        self.click(Id::Zone(1));
        self.change(Id::Fx(2));
        self.look("breathe");
        self.pull_to(Id::Board, 0.9, 0.1);
        self.pull_to(Id::Hue, 0.33, 0.5);
        self.click(Id::Hex);
        self.write("FF8800");
        self.wait(300);
        self.key(Named::Enter, none);
        let ok = rgb_of(self.a.light().hsv) == [0xFF, 0x88, 0];
        self.expect(ok, "the typed colour isn't the light's");
        self.pull_to(Id::Rgb(2), 0.8, 0.5);
        self.pull_to(Id::Speed, 0.3, 0.5);
        self.pull_to(Id::Bright, 0.4, 0.5);
        self.look("lights");
        self.change(Id::Fx(1));
        self.click(Id::Zone(0));

        // A macro: record two keys, change a pause, rename it, put it on a button.
        self.click(Id::Menu(Menu::Macros));
        self.look("macros");
        self.change(Id::NewMacro);
        self.click(Id::Record);
        self.letter('h', none);
        self.wait(120);
        self.letter('i', none);
        self.wait(200);
        self.look("recording");
        self.click(Id::Record);
        let steps = self.a.doc.macros[self.a.mac].steps.len();
        self.expect(steps >= 3, "the recording doesn't have both keys");
        self.click(Id::Step(1));
        self.change(Id::Longer);
        self.change(Id::Shorter);
        self.look("step");
        self.change(Id::DropStep);
        self.change(Id::Play(1));
        self.click(Id::Macro(self.a.mac));
        self.write("Say hi");
        self.wait(300);
        self.look("rename");
        self.key(Named::Enter, none);
        self.wait(400);
        let ok = self.a.doc.find_macro("Say hi").is_some();
        self.expect(ok, "the macro wasn't renamed");
        self.click(Id::Close(Menu::Lights));
        self.click(Id::Button(3));
        if let Some(p) = self.a.search_at().map(|r| r.center()) {
            self.go_to(p);
            self.press();
            self.release();
            self.write("say");
            self.wait(400);
            match self.action("Say hi") {
                Some(id) => self.click(id),
                None => self.flaw("the new macro isn't in the list of actions"),
            }
            let ok = self.a.bound(3) == "Say hi";
            self.expect(ok, "the macro didn't go on the button");
        }
        self.look("macro");
        self.second();
        self.wait(700);

        // Profiles.
        self.click(Id::Close(Menu::Buttons));
        self.click(Id::Close(Menu::Macros));
        self.click(Id::Profile(1));
        self.look("profile");
        self.click(Id::Profile(1));
        self.write("Shooter");
        self.wait(300);
        self.look("named");
        self.key(Named::Enter, none);
        self.wait(400);
        let ok = self.a.doc.profiles[1].name == "Shooter";
        self.expect(ok, "the profile wasn't renamed");
        self.click(Id::AddProfile);
        self.look("added");
        self.key(Named::Enter, none);
        self.wait(400);
        self.click(Id::Profile(self.a.cur));
        self.click(self.row("Delete"));
        self.look("deleted");
        self.click(Id::Profile(0));

        // Games and settings.
        self.click(Id::Menu(Menu::Games));
        self.click(Id::Game(0));
        self.look("game");
        self.click(self.row("Everyday"));
        self.click(Id::Gear);
        self.look("settings");
        self.click(Id::Accent(2));
        self.click(Id::Ground(2));
        for t in 1..5 {
            self.click(Id::Tab(t));
            self.look(&format!("tab{t}"));
        }
        self.click(Id::Tab(0));
        self.click(Id::Size(2));
        self.wait(400);
        self.look("bigger");
        self.click(Id::Size(1));
        self.wait(400);
        self.click(Id::Animate);
        self.click(Id::Animate);
        // Clicking beside it closes it.
        self.go_to(Point::new(120.0, 200.0));
        self.press();
        self.release();
        self.wait(500);
        let ok = self.a.page.is_none();
        self.expect(ok, "a click beside the settings doesn't close them");
        self.key(Named::Escape, none);
        self.wait(500);
        self.look("end");
        let ok = self.a.set.open.is_empty() && self.says("Everyday");
        self.expect(ok, "it doesn't end with just the mouse");
        self.settle();
    }
}

/// What nobody should do.
impl Bot {
    fn anywhere(&mut self) -> Point {
        let (w, h) = (self.a.size.width, self.a.size.height);
        Point::new(self.roll(1100) as f32 / 1000.0 * w - w * 0.05, self.roll(1100) as f32 / 1000.0 * h - h * 0.05)
    }
    /// Somewhere on something that can be used.
    fn something(&mut self) -> Point {
        let n = self.a.scene.hits.len();
        if n == 0 || self.roll(8) == 0 {
            return self.anywhere();
        }
        let i = self.roll(n);
        let b = bounds(&self.a.scene.hits[i].shape);
        Point::new(b.x + b.width * self.roll(100) as f32 / 100.0, b.y + b.height * self.roll(100) as f32 / 100.0)
    }
    fn hurry(&mut self) {
        let ms = [0.0, 0.0, 4.0, 10.0, 16.0, 40.0, 120.0][self.roll(7)];
        if ms > 0.0 {
            self.frame(ms);
        }
    }
    fn mischief(&mut self, real: bool) {
        match self.roll(100) {
            0..46 => {
                let p = self.something();
                self.point(p);
                self.hurry();
                for _ in 0..1 + self.roll(3) {
                    let on = self.under();
                    self.did(format!("click {on:?}"));
                    self.press();
                    self.hurry();
                    self.release();
                    self.hurry();
                }
            }
            46..62 => {
                let p = self.something();
                self.point(p);
                self.did(format!("drag {:?}", self.under()));
                self.press();
                for _ in 0..self.roll(8) {
                    let p = self.something();
                    self.point(p);
                    self.hurry();
                }
                if self.roll(6) == 0 {
                    self.key(Named::Escape, Modifiers::empty());
                }
                self.did(format!("drop on {:?}", self.under()));
                self.release();
            }
            62..74 => {
                let k = [Named::Tab, Named::Tab, Named::Enter, Named::Space, Named::Escape, Named::ArrowLeft, Named::ArrowRight, Named::ArrowUp, Named::ArrowDown, Named::Delete][self.roll(10)];
                let shift = k == Named::Tab && self.roll(3) == 0;
                for _ in 0..1 + self.roll(4) {
                    self.key(k, if shift { Modifiers::SHIFT } else { Modifiers::empty() });
                    self.hurry();
                }
            }
            74..79 => {
                let c = ['a', 'z', 'y', 'z', 'h'][self.roll(5)];
                let ctrl = matches!(c, 'z' | 'y') && self.roll(4) > 0;
                self.letter(c, if ctrl { Modifiers::CTRL } else { Modifiers::empty() });
            }
            79..85 => {
                let s = NASTY[self.roll(NASTY.len())];
                if !real || s.chars().all(|c| c.is_alphanumeric() || c == ' ') {
                    self.write(s);
                }
            }
            85..89 => {
                let n = self.roll(9) as f32 - 4.0;
                self.did(format!("wheel {n}"));
                self.play(&format!("s {n}"));
                self.send(Message::Wheel(self.at, -n * 60.0));
            }
            89..91 if !real => {
                let (w, h) = SIZES[self.roll(SIZES.len())];
                self.did(format!("window {w}×{h}"));
                self.window = Size::new(w, h);
                self.frame(10.0);
            }
            91..96 if !real => self.trouble(),
            _ => {
                self.wait(150);
                self.second();
            }
        }
    }
    /// The mouse, the games and files do as they like.
    fn trouble(&mut self) {
        let n = self.roll(9);
        self.free = true;
        self.did(format!("trouble {n}"));
        let memory = self.a.mem.clone().unwrap_or_else(|| Arc::new(crate::mouse::fake::memory()));
        let (slot, level) = (self.roll(5), self.roll(6));
        let m = match n {
            0 => {
                self.answers.clear();
                Message::News(News::Gone)
            }
            1 | 2 => Message::News(News::Found { memory, slot: self.a.doc.profiles[self.a.cur].slot, level: level % 2, firmware: "U1".into(), backup: true }),
            3 => Message::News(News::Level(level)),
            4 => Message::News(News::Slot(slot, level)),
            5 => {
                self.answers.clear();
                Message::News(News::Failed("The mouse didn't answer".into()))
            }
            6 => Message::News(News::Front(["Minecraft", "firefox", "", "g502", "wuwa"][level % 5].into())),
            7 => {
                let text = if level == 0 { Ok("{ not a profile".into()) } else { Ok(setup::write(&self.a.doc, self.a.cur)) };
                Message::Loaded(slot, Some(text))
            }
            _ => {
                let many = NASTY.iter().filter(|s| !s.trim().is_empty()).take(8).map(|s| (s.to_string(), s.to_string())).collect();
                self.a.popup = Some(Popup::AddGame(many));
                Message::Hover(self.over)
            }
        };
        self.send(m);
        if n == 0 && self.roll(2) == 0 {
            self.frame(16.0);
            let memory = self.a.mem.clone().unwrap_or_else(|| Arc::new(crate::mouse::fake::memory()));
            self.send(Message::News(News::Found { memory, slot: 0, level: 0, firmware: "U1".into(), backup: true }));
        }
    }
}

fn keep(script: &str) {
    if let Ok(file) = std::env::var("BOT_SCRIPT") {
        std::fs::write(file, script).unwrap();
    }
}
fn report(flaws: &BTreeMap<String, String>) {
    for (i, (what, trail)) in flaws.iter().enumerate() {
        println!("{:3}. {what}\n      after {trail}", i + 1);
    }
    assert!(flaws.is_empty(), "{} flaws", flaws.len());
}

const WINDOWS: [Size; 6] = [USUAL, SMALLEST, Size::new(300.0, 200.0), Size::new(660.0, 408.0), Size::new(947.0, 1026.0), Size::new(1894.0, 1026.0)];

fn at(size: Size) -> Bot {
    let mut b = Bot::new(1);
    (b.window, b.close) = (size, true);
    b.wait(400);
    b
}
#[test]
fn person() {
    let mut flaws = BTreeMap::new();
    for size in WINDOWS {
        let mut b = at(size);
        b.chores();
        if size == USUAL {
            keep(&b.script);
        }
        flaws.append(&mut b.flaws);
    }
    report(&flaws);
}

/// Every menu with every other, every settings tab and every list over them, in every window.
#[test]
fn every_corner() {
    let mut flaws = BTreeMap::new();
    for size in WINDOWS {
        for side in 0..4 {
            for bottom in [None, Some(Menu::Dpi), Some(Menu::Macros), Some(Menu::Games)] {
                let mut b = at(size);
                for m in [(side & 1 > 0).then_some(Menu::Buttons), (side & 2 > 0).then_some(Menu::Lights), bottom].into_iter().flatten() {
                    b.click(Id::Menu(m));
                }
                b.still_fine();
                b.click(Id::Gear);
                for t in 0..5 {
                    b.click(Id::Tab(t));
                    b.still_fine();
                }
                b.click(Id::Gear);
                let lists = [Id::Profile(b.a.cur), Id::Macro(b.a.mac), Id::AddStep, Id::Game(0), Id::Level(b.a.level), Id::Hex];
                for id in lists {
                    if b.a.scene.hit(&id).is_some() {
                        b.click(id);
                        b.still_fine();
                        b.key(Named::Escape, Modifiers::empty());
                        b.wait(400);
                    }
                }
                flaws.append(&mut b.flaws);
            }
        }
    }
    report(&flaws);
}

#[test]
fn breaker() {
    let number = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (first, seeds, steps) = (number("BOT_FIRST", 1), number("BOT_SEEDS", 24), number("BOT_STEPS", 160));
    let real = std::env::var("BOT_SCRIPT").is_ok();
    let next = std::sync::atomic::AtomicU64::new(first);
    let all = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..if real { 1 } else { 6 } {
            s.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if seed >= first + seeds {
                        return;
                    }
                    let mut b = Bot::new(seed);
                    b.close = true;
                    let went = catch_unwind(AssertUnwindSafe(|| {
                        for i in 1..=steps {
                            let (was, steps, recorded) = (b.a.doc.clone(), b.a.undo.len(), b.a.recording.is_some());
                            b.free = false;
                            b.mischief(real);
                            if !b.free && !recorded && b.a.recording.is_none() && b.a.doc != was && steps < 90 && !b.a.undo.iter().any(|u| u.0 == was) {
                                b.flaw("a change that Undo can't take back");
                            }
                            if i % 20 == 0 {
                                b.settle();
                            }
                        }
                    }));
                    if let Err(e) = went {
                        let why = e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                        b.flaw(format!("it crashes: {why}"));
                    }
                    if real {
                        keep(&b.script);
                    }
                    all.lock().unwrap().extend(b.flaws.into_iter().map(|(w, t)| (w, format!("[{seed}] {t}"))));
                }
            });
        }
    });
    report(&all.into_inner().unwrap());
}
