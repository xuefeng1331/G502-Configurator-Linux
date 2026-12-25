//! The window: what it remembers and what each click, drag and key does. `scene` draws it.

mod draw;
mod motion;
mod scene;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::{canvas, container, pin, space, stack, text_input};
use iced::{Color, Element, Event, Fill, Point, Rectangle, Size, Subscription, Task, Theme, event, window};

use crate::model::{ACTIONS, Doc, Fx, Game, Light, MAX_PROFILES, Macro, OFF, Play, RATES, Step, dpi_from};
use crate::picture::Picture;
use crate::settings::{Menu, Moves, SIZES, Settings, VERSION};
use draw::{BODY, Hands, LAYERS, Scene, Sheet};
use motion::Motion;

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// The highlight colours. One more choice follows the mouse's lights.
pub const ACCENTS: [(&str, Color); 5] = [("Yellow", hex(0xFFCB2E)), ("Coral", hex(0xFF7F6B)), ("Cyan", hex(0x4FD8E8)), ("Green", hex(0x93DE5C)), ("White", hex(0xF2F4F6))];
/// Ground, three plates, well, words, quiet words, and the steel behind the mouse.
pub const GROUNDS: [(&str, [Color; 9]); 3] = [
    ("Gunmetal", [hex(0x24282E), hex(0x323840), hex(0x3F464F), hex(0x535B66), hex(0x1B1E23), hex(0xF2F4F6), hex(0xB0B8C2), hex(0xA3ACB7), hex(0x6D7783)]),
    ("Black", [hex(0x0C0D0F), hex(0x1B1D21), hex(0x2B2E34), hex(0x40454D), hex(0x050607), hex(0xF4F5F6), hex(0xA9B0B9), hex(0x7C848E), hex(0x464C55)]),
    ("Midnight", [hex(0x141A2B), hex(0x212A43), hex(0x2F3B5A), hex(0x45547C), hex(0x0D1220), hex(0xF0F3FA), hex(0xAAB5CF), hex(0x9DABCB), hex(0x5F6D91)]),
];
const FONTS: [&[u8]; 3] = [include_bytes!("../../assets/fonts/ChakraPetch-Regular.ttf"), include_bytes!("../../assets/fonts/ChakraPetch-Medium.ttf"), include_bytes!("../../assets/fonts/ChakraPetch-SemiBold.ttf")];
/// Everything fits from here up. A smaller window shows it all smaller.
const SMALLEST: Size = Size::new(1100.0, 680.0);
/// How wide the settings are.
const PAGE: f32 = 664.0;

/// Everything that can be pointed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Id {
    Profile(usize),
    AddProfile,
    Undo,
    Redo,
    Gear,
    Menu(Menu),
    Close(Menu),
    /// A button on the mouse, one of its lights, a label.
    Button(u8),
    Lamp(usize),
    Tag(u8),
    Bank(usize),
    Fold(usize),
    /// An action: its group and its place there.
    Act(usize, usize),
    AllLabels,
    Zone(usize),
    Fx(usize),
    Board,
    Hue,
    Speed,
    Bright,
    Rail,
    Level(usize),
    Rate(usize),
    AddLevel,
    StartLevel,
    ShiftLevel,
    DropLevel,
    Macro(usize),
    NewMacro,
    Play(usize),
    Record,
    Step(usize),
    AddStep,
    DropStep,
    Shorter,
    Longer,
    Game(usize),
    AddGame,
    ByGame,
    Tab(usize),
    Back,
    Accent(usize),
    Ground(usize),
    Size(usize),
    Moves(usize),
    Bar(Menu),
    Reopen,
    Reset,
    Row(usize),
    /// A panel's own surface: what's under it can't be reached. Also names what scrolls.
    Panel(u8),
}

pub const LIST: Id = Id::Panel(0);
pub const STEPS: Id = Id::Panel(1);
pub const NEWS: Id = Id::Panel(2);

#[derive(Debug, Clone)]
pub enum Message {
    Frame(Instant),
    Tick,
    /// The window's size, and the size left for the scene once it is scaled.
    Window(Size),
    Resized(Size),
    Hover(Option<Id>),
    Press(Option<Id>, Point),
    Drag(Option<Id>, Point),
    Release(Option<Id>),
    Wheel(Point, f32),
    Key(Key, Modifiers, bool),
    Search(String),
    Name(String),
    /// A DPI value being typed.
    Dpi(String),
    Named,
}

/// A small list that opens beside what was clicked.
#[derive(Debug, Clone, PartialEq)]
pub enum Popup {
    Profile,
    AddStep,
    /// Windows open now: their class and name.
    AddGame(Vec<(String, String)>),
    Game(usize),
    Macro,
}

pub const STEP_CHOICES: [&str; 8] = ["Left click", "Right click", "Wheel click", "Scroll up", "Scroll down", "Enter", "Space", "Wait"];

pub struct App {
    pub doc: Doc,
    pub cur: usize,
    pub bank: usize,
    /// The chosen button.
    pub sel: u8,
    /// 0 both lights, 1 the logo, 2 the DPI lights.
    pub zone: usize,
    pub level: usize,
    pub mac: usize,
    pub step: Option<usize>,
    pub fold: Option<usize>,
    pub undo: Vec<(Doc, usize)>,
    pub redo: Vec<(Doc, usize)>,
    pub set: Settings,
    pub search: String,
    pub name: String,
    pub over: Option<Id>,
    pub focus: Option<Id>,
    press: Option<(Id, Point)>,
    /// An action on its way to a button, and where the pointer is.
    pub drag: Option<(String, Point)>,
    /// This press already made its undo step.
    changed: bool,
    pub popup: Option<Popup>,
    /// What's typed so far for the chosen DPI level.
    pub typing: Option<String>,
    /// The open settings tab.
    pub page: Option<usize>,
    pub tab: usize,
    pub scroll: HashMap<Id, f32>,
    pub recording: Option<Instant>,
    pub toast: Option<(String, Instant)>,
    /// The window in its own points, and how much bigger than those everything is drawn.
    window: Size,
    scale: f32,
    pub size: Size,
    pub motion: Motion,
    pub pic: Picture,
    pub born: Instant,
    scene: Rc<Scene>,
}

pub fn run() -> iced::Result {
    let set = Settings::load();
    let (w, h) = (1240.0, 760.0);
    let app = iced::application(move || App::new(set.clone(), Size::new(w, h)), App::update, App::view)
        .title("G502 Configurator")
        .theme(|_: &App| Theme::custom("G502", iced::theme::Palette { background: GROUNDS[0].1[0], text: GROUNDS[0].1[5], primary: ACCENTS[0].1, success: ACCENTS[3].1, warning: ACCENTS[0].1, danger: ACCENTS[1].1 }))
        .subscription(App::subscription)
        .scale_factor(|a: &App| a.scale)
        .default_font(BODY)
        .antialiasing(true)
        .window(window::Settings { size: Size::new(w, h), min_size: Some(Size::new(660.0, 408.0)), platform_specific: window::settings::PlatformSpecific { application_id: "g502".into(), ..Default::default() }, ..Default::default() });
    FONTS.into_iter().fold(app, |a, f| a.font(f)).run()
}

/// The room the menus leave, and how big the 648 by 540 frame around the mouse gets in it.
pub fn frame(size: Size, open: &[Menu], page: bool) -> (Rectangle, f32) {
    let area = area(size);
    let open = if page { &[] } else { open };
    let l = if page { PAGE + 8.0 } else if open.contains(&Menu::Buttons) { 270.0 } else { 0.0 };
    let r = if page { 14.0 } else if open.contains(&Menu::Lights) { 298.0 } else { 0.0 };
    let free = Rectangle { x: area.x + l, width: area.width - l - r, height: area.height - if open.iter().any(|m| m.at_bottom()) { 120.0 } else { 0.0 }, ..area };
    let f = (free.width / 648.0).min(free.height / 540.0).min(1.75);
    (Rectangle { x: free.x + (free.width - 648.0 * f) / 2.0, y: free.y + (free.height - 540.0 * f) / 2.0, width: 648.0 * f, height: 540.0 * f }, f)
}

pub fn area(size: Size) -> Rectangle {
    Rectangle { x: 10.0, y: 71.0, width: size.width - 20.0, height: size.height - 134.0 }
}

impl App {
    pub fn new(set: Settings, size: Size) -> App {
        let mut app = App {
            doc: Doc::sample(),
            cur: 0,
            bank: 0,
            sel: 4,
            zone: 0,
            level: 0,
            mac: 0,
            step: None,
            fold: Some(3),
            undo: Vec::new(),
            redo: Vec::new(),
            set,
            search: String::new(),
            name: String::new(),
            over: None,
            focus: None,
            press: None,
            drag: None,
            changed: false,
            popup: None,
            typing: None,
            page: None,
            tab: 0,
            scroll: HashMap::new(),
            recording: None,
            toast: None,
            window: size,
            scale: 1.0,
            size,
            motion: Motion::new(),
            pic: Picture::new(),
            born: Instant::now(),
            scene: Rc::default(),
        };
        app.rescale();
        app.redraw(app.born);
        app
    }

    fn still(&self) -> bool {
        match self.set.moves {
            Moves::System => motion::system_still(),
            Moves::Full => false,
            Moves::Less => true,
        }
    }

    fn redraw(&mut self, now: Instant) {
        self.motion.now.set(now);
        self.motion.moving.set(false);
        self.motion.slow.set(false);
        self.motion.still.set(self.still());
        self.scene = Rc::new(self.build());
        self.motion.jump.set(false);
    }

    fn subscription(&self) -> Subscription<Message> {
        let keys = event::listen_with(|e, status, _| match e {
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, repeat, .. }) => {
                // A text field keeps what it uses, except the keys that lead out of it.
                let ours = status == event::Status::Ignored || matches!(key, Key::Named(Named::Escape | Named::Tab));
                ours.then_some(Message::Key(key, modifiers, repeat))
            }
            _ => None,
        });
        let mut all = vec![keys];
        if self.motion.moving.get() {
            all.push(window::frames().map(Message::Frame));
        } else if self.motion.slow.get() {
            all.push(iced::time::every(Duration::from_millis(33)).map(Message::Frame));
        }
        if self.toast.is_some() {
            all.push(iced::time::every(Duration::from_millis(200)).map(|_| Message::Tick));
        }
        Subscription::batch(all)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let mut now = Instant::now().max(self.motion.now.get());
        let before = self.set.clone();
        let mut task = Task::none();
        match message {
            Message::Frame(t) => now = now.max(t),
            Message::Tick => self.toast = self.toast.take().filter(|t| t.1.elapsed() < Duration::from_secs(4)),
            Message::Window(size) => {
                self.window = size;
                self.rescale();
            }
            Message::Resized(size) => {
                self.size = size;
                self.make_room();
                self.motion.jump.set(true);
                task = window::latest().and_then(window::size).map(Message::Window);
            }
            Message::Hover(id) => self.over = id,
            Message::Press(id, at) => self.pressed(id, at),
            Message::Drag(over, at) => self.dragged(over, at),
            Message::Release(over) => task = self.released(over),
            Message::Wheel(at, by) => {
                if let Some(s) = self.scene.scrolls.iter().rev().find(|s| s.area.contains(at)) {
                    let y = self.scroll.entry(s.id).or_default();
                    *y = (*y - by).clamp(0.0, s.most);
                }
            }
            Message::Key(key, mods, repeat) => task = self.key(&key, mods, repeat),
            Message::Search(s) => {
                self.search = s;
                self.scroll.remove(&LIST);
            }
            Message::Name(s) => self.name = s.chars().take(24).collect(),
            Message::Dpi(s) => self.typing = Some(s.chars().filter(char::is_ascii_digit).take(5).collect()),
            Message::Named => {
                self.finish_typing();
                self.close_popup();
            }
        }
        if self.set.size != before.size {
            self.rescale();
        }
        if self.set != before
            && let Err(e) = self.set.save()
        {
            self.say(format!("Settings aren't saved: {e}"));
        }
        self.redraw(now);
        task
    }

    /// Draws at the chosen size, or smaller where the window has no room for it.
    fn rescale(&mut self) {
        let most = (self.window.width / SMALLEST.width).min(self.window.height / SMALLEST.height);
        self.scale = ((f32::from(self.set.size) / 100.0).min(most) * 100.0).floor().max(40.0) / 100.0;
    }

    fn say(&mut self, what: impl Into<String>) {
        self.motion.forget("toast");
        self.toast = Some((what.into(), Instant::now()));
    }

    /// Changes what's edited, as one undo step for each click or drag.
    fn edit(&mut self, change: impl FnOnce(&mut Doc, usize)) {
        let before = (self.doc.clone(), self.cur);
        change(&mut self.doc, self.cur);
        if self.doc != before.0 {
            if self.press.is_none() || !self.changed {
                self.undo.push(before);
                if self.undo.len() > 100 {
                    self.undo.remove(0);
                }
            }
            self.changed = true;
            self.redo.clear();
        }
        self.settle();
    }

    /// Nothing may point past the end of a list that got shorter.
    fn settle(&mut self) {
        self.cur = self.cur.min(self.doc.profiles.len() - 1);
        self.level = self.level.min(self.doc.profiles[self.cur].dpi.len() - 1);
        self.mac = self.mac.min(self.doc.macros.len().saturating_sub(1));
        let steps = self.doc.macros.get(self.mac).map_or(0, |m| m.steps.len());
        self.step = self.step.filter(|&s| s < steps);
    }

    fn back(&mut self, forward: bool) {
        let (from, to) = if forward { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some((doc, cur)) = from.pop() {
            to.push((std::mem::replace(&mut self.doc, doc), self.cur));
            self.cur = cur;
            self.popup = None;
            self.typing = None;
            self.settle();
        }
    }

    pub fn groups(&self) -> Vec<(String, Vec<(String, String)>)> {
        let own = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        let mut g: Vec<_> = ACTIONS.iter().map(|(n, a)| (n.to_string(), own(a))).collect();
        g.insert(6, ("Macros".into(), self.doc.macros.iter().map(|m| (m.name.clone(), String::new())).collect()));
        g.push((OFF.into(), vec![(OFF.into(), String::new())]));
        g
    }

    fn bind(&mut self, button: u8, action: String) {
        let bank = self.bank;
        let mut test = self.doc.profiles[self.cur].clone();
        test.binds[bank][button as usize].clone_from(&action);
        if !test.can_click() {
            return self.say("One button has to stay Left click");
        }
        self.sel = button;
        self.edit(|d, p| d.profiles[p].binds[bank][button as usize] = action);
    }

    pub fn zones(&self) -> Vec<usize> {
        if self.zone == 0 { vec![0, 1] } else { vec![self.zone - 1] }
    }
    pub fn light(&self) -> Light {
        self.doc.profiles[self.cur].light[self.zones()[0]]
    }
    fn relight(&mut self, change: impl Fn(&mut Light)) {
        let zones = self.zones();
        self.edit(|d, p| zones.iter().for_each(|&z| change(&mut d.profiles[p].light[z])));
    }

    fn open(&mut self, m: Menu, on: bool) {
        self.set.open.retain(|&o| o != m && !(on && m.at_bottom() && o.at_bottom()));
        if on {
            self.page = None;
            self.set.open.push(m);
            self.make_room();
        }
        if m == Menu::Buttons && !on {
            self.search.clear();
        }
        if m == Menu::Macros && !on {
            self.recording = None;
        }
    }

    /// In a small window, the menu opened first makes room for the newest.
    fn make_room(&mut self) {
        while self.set.open.len() > 1 && frame(self.size, &self.set.open, false).1 < 0.7 {
            self.set.open.remove(0);
        }
    }

    fn choose(&mut self, button: u8) {
        self.sel = button;
        let now = &self.doc.profiles[self.cur].binds[self.bank][button as usize];
        self.fold = self.groups().iter().position(|g| g.1.iter().any(|a| a.0 == *now));
        self.search.clear();
        self.scroll.remove(&LIST);
        self.open(Menu::Buttons, true);
    }

    fn close_popup(&mut self) {
        let name = self.name.trim().to_string();
        match self.popup.take() {
            Some(Popup::Profile) if !name.is_empty() => self.edit(|d, p| d.profiles[p].name = name),
            Some(Popup::Macro) if !name.is_empty() && !self.doc.macros.iter().any(|m| m.name == name) => {
                let i = self.mac;
                self.edit(|d, _| {
                    let old = std::mem::replace(&mut d.macros[i].name, name.clone());
                    d.profiles.iter_mut().flat_map(|p| &mut p.binds).flatten().filter(|b| **b == old).for_each(|b| b.clone_from(&name));
                });
            }
            _ => {}
        }
        self.motion.forget("popup");
    }

    fn show_popup(&mut self, p: Popup) -> Task<Message> {
        self.motion.forget("popup");
        let named = matches!(p, Popup::Profile | Popup::Macro);
        self.name = match p {
            Popup::Profile => self.doc.profiles[self.cur].name.clone(),
            Popup::Macro => self.doc.macros[self.mac].name.clone(),
            _ => String::new(),
        };
        self.popup = Some(p);
        if named { iced::widget::operation::focus("name").chain(iced::widget::operation::select_all("name")) } else { Task::none() }
    }

    /// Sets the chosen level to what was typed.
    fn finish_typing(&mut self) {
        let Some(v) = self.typing.take().and_then(|s| s.parse::<f32>().ok()).map(crate::model::step_dpi) else { return };
        let i = self.level;
        if self.doc.profiles[self.cur].dpi.iter().enumerate().any(|(j, &d)| j != i && d == v) {
            return self.say(format!("There is already a level at {v}"));
        }
        let mut to = i;
        self.edit(|d, p| to = d.profiles[p].move_level(i, v));
        self.level = to;
    }

    fn pressed(&mut self, id: Option<Id>, at: Point) {
        self.press = None;
        self.finish_typing();
        self.focus = None;
        self.changed = false;
        if self.popup.is_some() && !matches!(id, Some(Id::Row(_) | Id::Panel(9))) {
            self.close_popup();
            // The press only closed the list.
            self.press = None;
            return;
        }
        self.press = id.map(|id| (id, at));
        if id == Some(Id::Rail) {
            let v = dpi_from(self.along(Id::Rail, at));
            let mut new = None;
            self.edit(|d, p| new = d.profiles[p].insert_level(v));
            let near = |l: &Vec<u16>| (0..l.len()).min_by_key(|&i| l[i].abs_diff(v)).unwrap_or(0);
            self.level = new.unwrap_or_else(|| near(&self.doc.profiles[self.cur].dpi));
            self.press = Some((Id::Level(self.level), at));
        } else if let Some(Id::Level(i)) = id {
            self.level = i;
        } else if let Some(id) = id {
            self.pull(id, at);
        }
    }

    /// How far along something a point is, 0 to 1.
    fn along(&self, id: Id, at: Point) -> f32 {
        self.scene.hit(&id).map_or(0.0, |h| {
            let b = draw::bounds(&h.shape);
            ((at.x - b.x) / b.width).clamp(0.0, 1.0)
        })
    }

    /// Follows the pointer on a slider or the colour board.
    fn pull(&mut self, id: Id, at: Point) {
        let t = self.along(id, at);
        match id {
            Id::Board => {
                let Some(b) = self.scene.hit(&id).map(|h| draw::bounds(&h.shape)) else { return };
                let v = 1.0 - ((at.y - b.y) / b.height).clamp(0.0, 1.0);
                self.relight(|l| (l.hsv[1], l.hsv[2]) = (t, v));
            }
            Id::Hue => self.relight(|l| l.hsv[0] = t.min(0.9999)),
            Id::Speed => self.relight(|l| l.tenths = 200 - (t * 190.0).round() as u16),
            Id::Bright => self.relight(|l| l.bright = (t * 100.0).round().max(1.0) as u8),
            _ => {}
        }
    }

    fn dragged(&mut self, over: Option<Id>, at: Point) {
        self.over = over;
        let Some((id, from)) = self.press else { return };
        match id {
            Id::Act(g, i) if self.drag.is_some() || from.distance(at) > 5.0 => self.drag = Some((self.groups()[g].1[i].0.clone(), at)),
            Id::Level(_) if from.distance(at) > 2.0 || self.changed => {
                let (v, i) = (dpi_from(self.along(Id::Rail, at)), self.level);
                let mut to = i;
                self.edit(|d, p| to = d.profiles[p].move_level(i, v));
                self.level = to;
            }
            _ => self.pull(id, at),
        }
    }

    fn released(&mut self, over: Option<Id>) -> Task<Message> {
        let press = self.press.take();
        self.over = over;
        if let Some((action, _)) = self.drag.take() {
            if let Some(Id::Button(b) | Id::Tag(b)) = over {
                self.bind(b, action);
            }
            return Task::none();
        }
        match (press, over) {
            // A press that moved or added the level isn't a click on it.
            (Some((Id::Level(_), _)), _) if self.changed => Task::none(),
            (Some((a, _)), Some(b)) if a == b => self.click(a),
            _ => Task::none(),
        }
    }

    pub fn click(&mut self, id: Id) -> Task<Message> {
        match id {
            Id::Profile(i) if i == self.cur => return self.show_popup(Popup::Profile),
            Id::Profile(i) => {
                self.cur = i;
                self.settle();
            }
            Id::AddProfile => {
                self.edit(|d, p| {
                    if d.profiles.len() < MAX_PROFILES {
                        let name = d.free_name("Profile", |d, n| d.profiles.iter().any(|p| p.name == n));
                        d.profiles.push(crate::model::Profile { name, ..d.profiles[p].clone() });
                    }
                });
                self.cur = self.doc.profiles.len() - 1;
                return self.show_popup(Popup::Profile);
            }
            Id::Undo => self.back(false),
            Id::Redo => self.back(true),
            Id::Gear if self.page.is_some() => self.page = None,
            Id::Gear => {
                self.popup = None;
                if self.set.seen != VERSION {
                    self.tab = 2;
                }
                self.page = Some(self.tab);
                self.looked();
            }
            Id::Back => self.page = None,
            Id::Tab(t) => {
                self.tab = t;
                self.page = Some(t);
                self.scroll.remove(&NEWS);
                self.looked();
            }
            Id::Menu(m) => self.open(m, self.page.is_some() || !self.set.open.contains(&m)),
            Id::Close(m) => self.open(m, false),
            Id::Button(b) | Id::Tag(b) => self.choose(b),
            Id::Lamp(z) => {
                self.zone = z + 1;
                self.open(Menu::Lights, true);
            }
            Id::Bank(b) => self.bank = b,
            Id::Fold(f) => self.fold = if self.fold == Some(f) { None } else { Some(f) },
            Id::Act(g, i) => {
                let action = self.groups()[g].1[i].0.clone();
                self.bind(self.sel, action);
            }
            Id::AllLabels => self.set.all_labels = !self.set.all_labels,
            Id::Zone(z) => self.zone = z,
            Id::Fx(f) => self.relight(|l| l.fx = Fx::ALL[f]),
            Id::Rate(r) => self.edit(|d, p| d.profiles[p].rate = RATES[r]),
            Id::AddLevel => {
                let mut new = None;
                self.edit(|d, p| new = d.profiles[p].add_level());
                self.level = new.unwrap_or(self.level);
            }
            Id::StartLevel => self.edit_level(|p, l| p.start = l),
            Id::ShiftLevel => self.edit_level(|p, l| p.shift = l),
            Id::DropLevel => self.edit_level(|p, l| p.remove_level(l)),
            Id::Macro(i) if i == self.mac => return self.show_popup(Popup::Macro),
            Id::Macro(i) => (self.mac, self.step, self.recording) = (i, None, None),
            Id::NewMacro => {
                self.edit(|d, _| {
                    let name = d.free_name("Macro", |d, n| d.macros.iter().any(|m| m.name == n));
                    d.macros.push(Macro { name, play: Play::Once, steps: Vec::new() });
                });
                (self.mac, self.step, self.recording) = (self.doc.macros.len() - 1, None, None);
            }
            Id::Play(i) => self.edit_macro(|m, _| m.play = [Play::Once, Play::Held, Play::Toggle][i]),
            Id::Record => self.recording = if self.recording.is_some() { None } else { Some(Instant::now()) },
            Id::Step(i) => self.step = if self.step == Some(i) { None } else { Some(i) },
            Id::AddStep => return self.show_popup(Popup::AddStep),
            Id::DropStep => self.edit_macro(|m, s| drop(s.map(|s| m.steps.remove(s)))),
            Id::Shorter => self.change_wait(-10),
            Id::Longer => self.change_wait(10),
            Id::Game(i) => return self.show_popup(Popup::Game(i)),
            Id::AddGame => return self.show_popup(Popup::AddGame(open_windows())),
            Id::ByGame => self.edit(|d, _| d.by_game = !d.by_game),
            Id::Accent(a) => self.set.accent = a,
            Id::Ground(g) => self.set.ground = g,
            Id::Size(s) => self.set.size = SIZES[s],
            Id::Moves(m) => self.set.moves = [Moves::System, Moves::Full, Moves::Less][m],
            Id::Bar(m) => {
                self.set.bar[m as usize] = !self.set.bar[m as usize];
                self.set.open.retain(|&o| o != m);
            }
            Id::Reopen => self.set.reopen = !self.set.reopen,
            Id::Reset => self.set = Settings::default(),
            Id::Row(i) => self.pick_row(i),
            Id::Level(i) => {
                self.level = i;
                self.typing = Some(self.doc.profiles[self.cur].dpi[i].to_string());
                return iced::widget::operation::focus("dpi").chain(iced::widget::operation::select_all("dpi"));
            }
            Id::Rail | Id::Board | Id::Hue | Id::Speed | Id::Bright | Id::Panel(_) => {}
        }
        Task::none()
    }

    fn looked(&mut self) {
        if self.tab == 2 {
            self.set.seen = VERSION.into();
        }
    }

    fn edit_level(&mut self, change: impl FnOnce(&mut crate::model::Profile, usize)) {
        let l = self.level;
        self.edit(|d, p| change(&mut d.profiles[p], l));
    }
    fn edit_macro(&mut self, change: impl FnOnce(&mut Macro, Option<usize>)) {
        let (i, s) = (self.mac, self.step);
        if i < self.doc.macros.len() {
            self.edit(|d, _| change(&mut d.macros[i], s));
        }
    }
    fn change_wait(&mut self, by: i32) {
        self.edit_macro(|m, s| {
            if let Some(Step::Wait(ms)) = s.and_then(|s| m.steps.get_mut(s)) {
                *ms = (i32::from(*ms) + by).clamp(2, 65_535) as u16;
            }
        });
    }
    /// Puts a step after the chosen one, or at the end.
    fn add_step(&mut self, step: Step) {
        let at = self.step.map_or(usize::MAX, |s| s + 1);
        self.edit_macro(|m, _| m.steps.insert(at.min(m.steps.len()), step));
        self.step = self.step.map(|s| s + 1);
    }

    pub fn rows(&self) -> Vec<String> {
        match &self.popup {
            Some(Popup::Profile) => {
                let mut r = Vec::new();
                if self.doc.profiles.len() < MAX_PROFILES {
                    r.push("Copy profile".to_string());
                }
                if self.doc.profiles.len() > 1 {
                    r.push("Delete profile".to_string());
                }
                r
            }
            Some(Popup::Macro) => vec!["Delete macro".into()],
            Some(Popup::AddStep) => STEP_CHOICES.map(String::from).to_vec(),
            Some(Popup::AddGame(w)) if w.is_empty() => vec!["No windows are open".into()],
            Some(Popup::AddGame(w)) => w.iter().map(|w| w.1.clone()).collect(),
            Some(Popup::Game(_)) => self.doc.profiles.iter().map(|p| p.name.clone()).chain(["Remove game".into()]).collect(),
            None => Vec::new(),
        }
    }

    fn pick_row(&mut self, i: usize) {
        let row = self.rows().get(i).cloned().unwrap_or_default();
        match self.popup.clone() {
            Some(Popup::Profile) if row.starts_with("Copy") => {
                self.close_popup();
                self.edit(|d, p| {
                    let mut copy = d.profiles[p].clone();
                    copy.name = d.free_name(&copy.name, |d, n| d.profiles.iter().any(|p| p.name == n));
                    d.profiles.push(copy);
                });
                self.cur = self.doc.profiles.len() - 1;
            }
            Some(Popup::Profile) => self.edit(|d, p| d.remove_profile(p)),
            Some(Popup::Macro) => {
                let m = self.mac;
                self.edit(|d, _| d.remove_macro(m));
            }
            Some(Popup::AddStep) => self.add_step(if row == "Wait" { Step::Wait(50) } else { Step::Press(row) }),
            Some(Popup::AddGame(w)) => {
                if let Some((class, name)) = w.get(i).cloned() {
                    self.edit(|d, profile| {
                        if !d.games.iter().any(|g| g.class == class) {
                            d.games.push(Game { name, class, profile });
                        }
                    });
                }
            }
            Some(Popup::Game(g)) if i < self.doc.profiles.len() => self.edit(|d, _| d.games[g].profile = i),
            Some(Popup::Game(g)) => self.edit(|d, _| drop(d.games.remove(g))),
            None => {}
        }
        self.popup = None;
    }

    fn key(&mut self, key: &Key, mods: Modifiers, repeat: bool) -> Task<Message> {
        let named = if let Key::Named(n) = key { Some(*n) } else { None };
        if let Some(last) = self.recording {
            if named == Some(Named::Escape) {
                self.recording = None;
            } else if !repeat {
                let wait = last.elapsed().as_millis().clamp(2, 65_535) as u16;
                self.recording = Some(Instant::now());
                let name = match key {
                    Key::Character(c) => c.to_uppercase(),
                    Key::Named(n) => format!("{n:?}"),
                    Key::Unidentified => return Task::none(),
                };
                self.edit_macro(|m, _| {
                    if !m.steps.is_empty() {
                        m.steps.push(Step::Wait(wait));
                    }
                    m.steps.push(Step::Press(name));
                });
                self.scroll.insert(STEPS, f32::MAX);
            }
            return Task::none();
        }
        let letter = |c: &str| matches!(key.as_ref(), Key::Character(k) if k.eq_ignore_ascii_case(c)) && mods.command();
        if letter("z") {
            self.back(mods.shift());
        } else if letter("y") {
            self.back(true);
        }
        match named {
            Some(Named::Escape) => {
                if self.typing.take().is_some() || self.popup.take().is_some() || self.drag.take().is_some() {
                    self.press = None;
                    self.motion.forget("popup");
                } else if self.page.is_some() {
                    self.page = None;
                } else if !self.search.is_empty() {
                    self.search.clear();
                } else if let Some(&last) = self.set.open.last() {
                    self.open(last, false);
                }
                self.focus = None;
            }
            Some(Named::Tab) => {
                self.finish_typing();
                self.next(mods.shift());
                return iced::widget::operation::focus("nothing");
            }
            Some(Named::Enter | Named::Space) if !repeat => {
                if let Some(id) = self.focus {
                    return self.click(id);
                }
            }
            Some(Named::Delete | Named::Backspace) if self.set.open.contains(&Menu::Macros) && self.step.is_some() => return self.click(Id::DropStep),
            Some(n @ (Named::ArrowLeft | Named::ArrowRight | Named::ArrowUp | Named::ArrowDown)) => self.nudge(n),
            _ => {}
        }
        Task::none()
    }

    /// The next thing the keyboard can use.
    fn next(&mut self, back: bool) {
        let all: Vec<Id> = self.scene.hits.iter().map(|h| h.id).filter(|id| !matches!(id, Id::Panel(_) | Id::Tag(_) | Id::Rail)).collect();
        if all.is_empty() {
            return;
        }
        let n = all.len();
        let at = self.focus.and_then(|f| all.iter().position(|&i| i == f));
        self.focus = Some(all[match (at, back) {
            (None, false) => 0,
            (None, true) => n - 1,
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
        }]);
    }

    fn nudge(&mut self, key: Named) {
        let (x, y) = match key {
            Named::ArrowLeft => (-1.0, 0.0),
            Named::ArrowRight => (1.0, 0.0),
            Named::ArrowUp => (0.0, 1.0),
            _ => (0.0, -1.0),
        };
        let by = x + y;
        match self.focus {
            Some(Id::Board) => self.relight(|l| (l.hsv[1], l.hsv[2]) = ((l.hsv[1] + x * 0.02).clamp(0.0, 1.0), (l.hsv[2] + y * 0.02).clamp(0.0, 1.0))),
            Some(Id::Hue) => self.relight(|l| l.hsv[0] = (l.hsv[0] + by * 0.01).rem_euclid(1.0)),
            Some(Id::Speed) => self.relight(|l| l.tenths = (f32::from(l.tenths) - by * 5.0).clamp(10.0, 200.0) as u16),
            Some(Id::Bright) => self.relight(|l| l.bright = (f32::from(l.bright) + by * 5.0).clamp(1.0, 100.0) as u8),
            Some(Id::Level(i)) => {
                let mut to = i;
                self.edit(|d, p| to = {
                    let v = crate::model::step_dpi(f32::from(d.profiles[p].dpi[i]) + by * 50.0);
                    d.profiles[p].move_level(i, v)
                });
                (self.level, self.focus) = (to, Some(Id::Level(to)));
            }
            _ => {}
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        let sheet = |layer| canvas(Sheet { scene: self.scene.clone(), layer }).width(Fill).height(Fill).into();
        let mut all: Vec<Element<'_, Message>> = (0..LAYERS).map(sheet).collect();
        all.push(canvas(Hands { scene: self.scene.clone(), dragging: self.drag.is_some() }).width(Fill).height(Fill).into());
        // Real text fields, so the input method, selecting and pasting work in them.
        let field = |at: Option<Rectangle>, id: &'static str, hint: &'static str, value: &str, change: fn(String) -> Message, tight: bool| -> Element<'_, Message> {
            let Some(r) = at else { return space().into() };
            let k = GROUNDS[self.set.ground].1;
            let accent = self.accent();
            let input = text_input(hint, value).id(id).on_input(change).on_submit(Message::Named).size(15).font(BODY).padding(if tight { [5, 4] } else { [9, 12] }).align_x(if tight { iced::Alignment::Center } else { iced::Alignment::Start }).width(r.width).style(move |_, status| text_input::Style {
                background: k[4].into(),
                border: iced::Border { color: if matches!(status, text_input::Status::Focused { .. }) { accent } else { k[4] }, width: 2.0, radius: 0.0.into() },
                icon: k[6],
                placeholder: k[6],
                value: k[5],
                selection: Color { a: 0.4, ..accent },
            });
            pin(container(input).width(r.width)).x(r.x).y(r.y).into()
        };
        all.push(field(self.search_at(), "search", "Search actions", &self.search, Message::Search, false));
        all.push(field(self.name_at(), "name", "Name", &self.name, Message::Name, false));
        all.push(field(self.typing_at(), "dpi", "", self.typing.as_deref().unwrap_or_default(), Message::Dpi, true));
        stack(all).width(Fill).height(Fill).into()
    }
}

/// The windows open now, from Hyprland. Empty on other desktops.
fn open_windows() -> Vec<(String, String)> {
    let Ok(out) = std::process::Command::new("hyprctl").args(["clients", "-j"]).output() else { return Vec::new() };
    let all: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let mut seen: Vec<(String, String)> = Vec::new();
    for w in all {
        let text = |k: &str| w[k].as_str().unwrap_or_default().to_string();
        let (class, title) = (text("class"), text("title"));
        if !class.is_empty() && class != "g502" && !seen.iter().any(|s| s.0 == class) {
            seen.push((class.clone(), if title.is_empty() { class } else { title }));
        }
    }
    seen.truncate(8);
    seen
}
