//! The window: what it remembers and what each click, drag and key does. `scene` draws it.

mod draw;
mod gpu;
mod intro;
mod motion;
mod scene;
mod stage;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::keyboard::key::{Code as Physical, Named, Physical as Where};
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{canvas, container, pin, space, stack, text_input};
use iced::{Color, Element, Event, Fill, Point, Rectangle, Size, Subscription, Task, Theme, event, window};

use crate::codes::{self, Code};
use crate::memory::{LightBytes, Memory, light_bytes};
use crate::model::{Act, DOUBLE, Doc, Fx, Game, Light, MAX_PROFILES, Macro, NAME, OFF, Play, RATES, Step, TAP, dpi_from, hsv_of, rgb_of, short};
use crate::picture::Picture;
use crate::settings::{Menu, SIZES, Settings, State, VERSION};
use crate::worker::{self, News, Order, Orders, WHOLE};
use crate::{apps, follow, setup, watch};
use draw::{BODY, Hands, LAYERS, Scene, Sheet};
use intro::Intro;
use motion::Motion;
use stage::Beat;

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
const PAGE: Size = Size::new(520.0, 356.0);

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
    /// Takes the next key or shortcut for the chosen button.
    Capture,
    AllLabels,
    Zone(usize),
    Fx(usize),
    Board,
    Hue,
    /// The colour's code, and its red, green and blue.
    Hex,
    Rgb(usize),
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
    Accent(usize),
    Ground(usize),
    Size(usize),
    Animate,
    Bar(Menu),
    Reopen,
    /// The background part: whether it runs, and whether it starts at login.
    Background,
    Login,
    Reset,
    /// The chosen profile as the factory made it, and the whole mouse as it was before this app.
    Factory,
    Original,
    /// Tries to save again.
    Retry,
    /// Copies the command that lets this app use the mouse.
    CopyCommand,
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
    /// The size left for the scene once it is scaled.
    Resized(Size),
    Hover(Option<Id>),
    Press(Option<Id>, Point),
    Drag(Option<Id>, Point),
    Release(Option<Id>),
    Wheel(Point, f32),
    Key(Key, Modifiers, bool, Option<Physical>),
    KeyUp(Physical),
    Search(String),
    Name(String),
    /// A DPI value or a colour's code being typed.
    Typed(String),
    Named,
    /// The profile in this place on the mouse goes to a file, or comes from one. None if no file was chosen.
    Wrote(Option<Result<(), String>>),
    Loaded(usize, Option<Result<String, String>>),
    /// Starting at login was turned on or off.
    AtLogin(bool, Result<(), String>),
    News(News),
    Close,
}

/// Whether the mouse is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Looking,
    On,
    Gone,
    Locked,
}

/// What the next key is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Take {
    Button,
    Step,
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
    /// What this button should start, from the apps that are installed.
    Run(u8, Vec<(String, String)>),
    /// What was chosen only works with the background part.
    Background,
}

impl Popup {
    /// Has a text field.
    pub fn named(&self) -> bool {
        matches!(self, Popup::Profile | Popup::Macro | Popup::Run(..))
    }
}

/// How many apps the list shows at once.
pub const APPS: usize = 7;

/// The settings tab with the changelog.
pub const NEWS_TAB: usize = 3;
const UDEV: &str = include_str!("../../assets/70-g502.rules");

/// What a macro can do besides keys.
const STEP_CHOICES: [(&str, Step); 6] = [
    ("Wait", Step::Wait(50)),
    ("Left click", Step::Press(codes::LEFT, TAP)),
    ("Right click", Step::Press([0x80, 1, 0, 2], TAP)),
    ("Wheel click", Step::Press([0x80, 1, 0, 4], TAP)),
    ("Scroll up", Step::Press([0x90, 0x11, 0xff, 0xff], 0)),
    ("Scroll down", Step::Press([0x90, 0x10, 0xff, 0xff], 0)),
];

pub struct App {
    pub doc: Doc,
    pub cur: usize,
    pub bank: usize,
    /// The chosen button.
    pub sel: Option<u8>,
    /// 0 both lights, 1 the logo, 2 the DPI lights.
    pub zone: usize,
    /// The chosen DPI level. The mouse uses it too, and moves it with its own buttons.
    pub level: usize,
    pub mac: usize,
    pub step: Option<usize>,
    pub fold: Option<usize>,
    /// With the profile and the macro that were chosen.
    pub undo: Vec<(Doc, usize, usize)>,
    pub redo: Vec<(Doc, usize, usize)>,
    pub set: Settings,
    pub search: String,
    pub name: String,
    pub over: Option<Id>,
    pub focus: Option<Id>,
    press: Option<(Id, Point)>,
    /// An action on its way to a button, and where the pointer is.
    pub drag: Option<(Act, Point)>,
    /// This press already made its undo step.
    changed: bool,
    /// This press chose its DPI level, so it doesn't open it for typing too.
    picked: bool,
    pub popup: Option<Popup>,
    /// What's typed so far, for a DPI level or the colour's code.
    pub typing: Option<(Id, String)>,
    /// The open settings tab.
    pub page: Option<usize>,
    pub tab: usize,
    pub scroll: HashMap<Id, f32>,
    pub recording: Option<Instant>,
    pub capture: Option<Take>,
    /// No real mouse, and nothing kept.
    demo: bool,
    pub link: Link,
    /// How much of the mouse is read.
    load: usize,
    orders: Option<Orders>,
    /// What's on the mouse. None until it was read once.
    mem: Option<Arc<Memory>>,
    pub firmware: String,
    pub backup: bool,
    /// The profile and the lights the mouse shows now.
    live: Option<(usize, [LightBytes; 2])>,
    /// The DPI level the mouse uses, by its place in the stored profile. None when it has to be told.
    at: Option<usize>,
    /// When something last changed that isn't on the mouse yet.
    dirty: Option<Instant>,
    saving: bool,
    /// The plug was pulled while saving.
    broken: bool,
    /// The next reading replaces what's here.
    reload: bool,
    pub trouble: Option<String>,
    closing: bool,
    /// Restoring everything takes a second click.
    pub sure: bool,
    /// Where to go back to when a game is left.
    home: Option<usize>,
    kept: State,
    pub toast: Option<(String, Instant)>,
    /// The window in its own points, and how much bigger than those everything is drawn.
    window: Size,
    scale: f32,
    pub size: Size,
    pub intro: Intro,
    pub motion: Motion,
    pub beat: Beat,
    /// What was last pressed, where and when.
    tapped: Option<(Id, Point, Instant)>,
    /// Where the pointer last did something.
    hand: Point,
    pub pic: Picture,
    scene: Rc<Scene>,
}

pub fn run(demo: bool) -> Result<(), String> {
    // Two windows would undo each other's changes.
    let only = if demo { None } else { watch::only("window") };
    if !demo && only.is_none() {
        eprintln!("g502: the window is already open");
        watch::raise();
        return Ok(());
    }
    let set = Settings::load();
    if set.background
        && !demo
        && let Err(e) = watch::start()
    {
        eprintln!("g502: the background part didn't start: {e}");
    }
    let (w, h) = (1240.0, 760.0);
    let app = iced::application(move || App::new(set.clone(), Size::new(w, h), demo), App::update, App::view)
        .title("G502 Configurator")
        .theme(|_: &App| Theme::custom("G502", iced::theme::Palette { background: GROUNDS[0].1[0], text: GROUNDS[0].1[5], primary: ACCENTS[0].1, success: ACCENTS[3].1, warning: ACCENTS[0].1, danger: ACCENTS[1].1 }))
        .subscription(App::subscription)
        .scale_factor(|a: &App| a.scale)
        .default_font(BODY)
        .antialiasing(true)
        .window(window::Settings { size: Size::new(w, h), min_size: Some(Size::new(660.0, 408.0)), exit_on_close_request: false, platform_specific: window::settings::PlatformSpecific { application_id: "g502".into(), ..Default::default() }, ..Default::default() });
    FONTS.into_iter().fold(app, |a, f| a.font(f)).run().map_err(|e| e.to_string())
}

/// The room the menus leave, and how big the 648 by 540 frame around the mouse gets in it.
pub fn frame(size: Size, open: &[Menu]) -> (Rectangle, f32) {
    let area = area(size);
    let l = if open.contains(&Menu::Buttons) { 270.0 } else { 0.0 };
    let r = if open.contains(&Menu::Lights) { 298.0 } else { 0.0 };
    let free = Rectangle { x: area.x + l, width: area.width - l - r, height: area.height - if open.iter().any(|m| m.at_bottom()) { 120.0 } else { 0.0 }, ..area };
    let f = (free.width / 648.0).min(free.height / 540.0).min(1.75);
    (Rectangle { x: free.x + (free.width - 648.0 * f) / 2.0, y: free.y + (free.height - 540.0 * f) / 2.0, width: 648.0 * f, height: 540.0 * f }, f)
}

pub fn area(size: Size) -> Rectangle {
    Rectangle { x: 10.0, y: 71.0, width: size.width - 20.0, height: size.height - 134.0 }
}

impl App {
    pub fn new(set: Settings, size: Size, demo: bool) -> App {
        let kept = if demo { State::default() } else { State::load() };
        let plain = Doc { macros: kept.macros.clone(), games: kept.games.clone(), by_game: kept.by_game, ..Doc::plain() };
        let mut app = App {
            doc: if demo { Doc::sample() } else { plain },
            cur: 0,
            bank: 0,
            sel: Some(4),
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
            picked: false,
            popup: None,
            typing: None,
            page: None,
            tab: 0,
            scroll: HashMap::new(),
            recording: None,
            capture: None,
            demo,
            link: Link::Looking,
            load: 0,
            orders: None,
            mem: None,
            firmware: String::new(),
            backup: false,
            live: None,
            at: None,
            dirty: None,
            saving: false,
            broken: false,
            reload: false,
            trouble: None,
            closing: false,
            sure: false,
            home: None,
            kept,
            toast: None,
            window: size,
            scale: 1.0,
            size,
            intro: Intro::default(),
            motion: Motion::new(),
            beat: Beat::default(),
            tapped: None,
            hand: Point::ORIGIN,
            pic: Picture::new(),
            scene: Rc::default(),
        };
        app.rescale();
        app.motion.still.set(app.still());
        app.scene = Rc::new(app.build());
        app
    }

    fn subscription(&self) -> Subscription<Message> {
        let keys = event::listen_with(|e, status, _| match e {
            Event::Keyboard(keyboard::Event::KeyReleased { physical_key: Where::Code(k), .. }) => Some(Message::KeyUp(k)),
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, repeat, physical_key, .. }) => {
                // A text field keeps what it uses, except the keys that lead out of it.
                let ours = status == event::Status::Ignored || matches!(key, Key::Named(Named::Escape | Named::Tab));
                let place = if let Where::Code(k) = physical_key { Some(k) } else { None };
                ours.then_some(Message::Key(key, modifiers, repeat, place))
            }
            _ => None,
        });
        let mouse = if self.demo { Subscription::run(worker::demo) } else { Subscription::run(worker::real) };
        let mut all = vec![keys, mouse.map(Message::News), window::close_requests().map(|_| Message::Close)];
        // The background part does it otherwise.
        if self.doc.by_game && !self.set.background {
            all.push(Subscription::run(worker::front).map(Message::News));
        }
        if self.plays() || self.motion.moving.get() {
            all.push(window::frames().map(Message::Frame));
        }
        if self.toast.is_some() || self.dirty.is_some() {
            all.push(iced::time::every(Duration::from_millis(200)).map(|_| Message::Tick));
        }
        Subscription::batch(all)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let mut now = Instant::now().max(self.motion.now.get());
        self.motion.now.set(now);
        let (before, cur, level) = (self.set.clone(), self.cur, self.level);
        let mut jump = false;
        let mut task = Task::none();
        match message {
            Message::Frame(t) => now = now.max(t),
            // Whoever is in a hurry sees no more than what's really read.
            Message::Press(..) | Message::Key(..) if self.film() => self.intro.skip = true,
            Message::Tick => {
                self.toast = self.toast.take().filter(|t| t.1.elapsed() < Duration::from_secs(4));
                self.autosave(false);
            }
            Message::News(n) => task = self.news(n),
            Message::Close => {
                self.stop_recording();
                self.press = None;
                self.finish_typing();
                self.autosave(true);
                // A second try to close it doesn't wait for the mouse.
                if !self.saving || self.closing {
                    return iced::exit();
                }
                self.closing = true;
            }
            Message::Resized(size) => {
                // iced's sizes are already divided by our own scale.
                let was = self.scale;
                self.window = size * was;
                self.rescale();
                self.size = if self.scale == was { size } else { self.window * (1.0 / self.scale) };
                self.make_room();
                jump = true;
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
            Message::Key(key, mods, repeat, place) => task = self.key(&key, mods, repeat, place),
            Message::KeyUp(k) => self.key_up(k),
            Message::Search(s) => {
                self.search = s;
                self.scroll.remove(&LIST);
            }
            Message::Name(s) => self.name = short(&s, if matches!(self.popup, Some(Popup::Run(..))) { 400 } else { NAME }),
            Message::Typed(s) => self.typed(&s),
            Message::Named => {
                self.finish_typing();
                if matches!(self.popup, Some(Popup::Run(..))) {
                    task = self.pick_row(0);
                } else {
                    self.close_popup();
                }
            }
            Message::Wrote(done) => match done {
                Some(Ok(())) => self.say("Saved to the file"),
                Some(Err(e)) => self.say(format!("The file isn't saved: {e}")),
                None => {}
            },
            Message::Loaded(slot, Some(text)) => self.load_profile(slot, text),
            Message::Loaded(_, None) => {}
            Message::AtLogin(on, done) => {
                if let Err(e) = done {
                    self.set.login = !on;
                    self.say(format!("Start at login didn't change: {e}"));
                }
            }
        }
        if self.set.size != before.size {
            self.rescale();
        }
        if self.set != before
            && !self.demo
            && let Err(e) = self.set.save()
        {
            self.say(format!("Settings aren't saved: {e}"));
        }
        self.sync();
        self.play(now);
        if self.ready() && self.cur != cur {
            self.beat.profile = Some(now);
        } else if self.ready() && self.level != level && !matches!(self.press, Some((Id::Level(_), _)) if self.changed) {
            self.beat.level = Some(now);
        }
        self.motion.now.set(now);
        self.motion.moving.set(false);
        self.motion.still.set(jump || self.still());
        self.scene = Rc::new(self.build());
        task
    }

    pub fn ready(&self) -> bool {
        self.intro.ready()
    }

    fn stuck(&self) -> bool {
        matches!(self.link, Link::Gone | Link::Locked)
    }

    /// The loading screen hides everything else.
    fn film(&self) -> bool {
        !self.ready() && !self.stuck() && !self.still()
    }

    /// No animations, because it's set here or for the whole desktop.
    fn still(&self) -> bool {
        !self.set.animate || intro::still()
    }

    /// The loading screen is still there, if only on its way out.
    fn plays(&self) -> bool {
        self.film() || (self.ready() && !self.intro.done())
    }

    fn play(&mut self, now: Instant) {
        if !self.ready() && self.stuck() {
            self.intro = Intro::default();
        } else if !self.intro.done() {
            self.intro.skip |= self.still();
            self.intro.step(now, self.load as f32 / WHOLE as f32, self.mem.is_some());
        }
    }

    /// A word on how the mouse is doing, and whether it's bad news.
    pub fn status(&self) -> (&'static str, bool) {
        match self.link {
            Link::Looking => ("Reading", false),
            Link::Gone => ("Unplugged", true),
            Link::Locked => ("No access", true),
            Link::On if !self.ready() => ("Reading", false),
            Link::On if self.trouble.is_some() => ("Not saved", true),
            Link::On if self.saving || self.dirty.is_some() => ("Saving", false),
            Link::On => ("Saved", false),
        }
    }

    /// The command that lets this app use the mouse.
    pub fn command() -> String {
        format!("echo '{}' | sudo tee /etc/udev/rules.d/70-g502.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw", UDEV.trim())
    }

    fn order(&self, o: Order) {
        if let Some(line) = &self.orders {
            line.send(o);
        }
    }

    fn news(&mut self, n: News) -> Task<Message> {
        match n {
            News::Ready(orders) => self.orders = Some(orders),
            News::Locked => (self.link, self.load) = (Link::Locked, 0),
            News::Read(n) => {
                self.load = n;
                if !self.ready() {
                    self.link = Link::Looking;
                }
            }
            News::Gone => {
                (self.link, self.load) = (Link::Gone, 0);
                if std::mem::take(&mut self.saving) {
                    (self.broken, self.dirty) = (true, Some(Instant::now()));
                }
            }
            News::Found { memory, slot, level, firmware, backup } => {
                self.load = WHOLE;
                // Changes made while it was unplugged stay, unless something else changed the mouse.
                let reload = std::mem::take(&mut self.reload);
                let keep = !reload && (std::mem::take(&mut self.broken) || self.mem.as_ref() == Some(&memory));
                if !keep {
                    let mut doc = memory.read(&self.doc.macros);
                    // After everything was put back, what this app added is gone as well.
                    if !reload {
                        self.kept.dress(&mut doc);
                    }
                    self.doc = Doc { games: std::mem::take(&mut self.doc.games), by_game: self.doc.by_game, ..doc };
                    self.undo.clear();
                    self.redo.clear();
                    (self.dirty, self.popup, self.typing) = ((reload && self.kept.has_extras()).then(Instant::now), None, None);
                    self.cur = self.doc.in_slot(slot).unwrap_or(0);
                    self.settle();
                }
                self.live = Some((slot, memory.lights(slot)));
                (self.link, self.mem, self.firmware, self.backup) = (Link::On, Some(memory), firmware, backup);
                (self.saving, self.trouble, self.at) = (false, None, Some(level));
                self.follow();
            }
            News::Slot(slot, level) => {
                if self.live.is_none_or(|l| l.0 != slot) {
                    self.live = self.mem.as_ref().map(|m| (slot, m.lights(slot)));
                    self.home = None;
                    self.show_slot(slot);
                }
                self.at = Some(level);
                self.follow();
            }
            News::Level(level) => {
                self.at = Some(level);
                self.follow();
            }
            News::Saved(memory) => {
                // Its levels may stand in other places now.
                self.at = self.at.filter(|_| self.live.zip(self.mem.as_ref()).is_some_and(|(l, m)| m.levels(l.0) == memory.levels(l.0)));
                // The mouse now shows what was stored.
                self.live = self.live.map(|l| (l.0, memory.lights(l.0))).filter(|l| memory.on(l.0));
                (self.mem, self.saving, self.trouble, self.backup) = (Some(memory), false, None, true);
                self.beat.saved = Some(self.motion.now.get());
            }
            News::Failed(why) => {
                (self.saving, self.closing, self.reload, self.trouble) = (false, false, false, Some(why.clone()));
                self.say(why);
            }
            News::Front(class) => {
                if !self.doc.by_game || class.is_empty() || class == "g502" {
                    return Task::none();
                }
                let now = self.doc.profiles[self.cur].slot;
                if let Some(slot) = self.doc.games.iter().find(|g| g.class == class).map(|g| g.slot) {
                    if slot != now {
                        self.home.get_or_insert(now);
                        self.show_slot(slot);
                    }
                } else if let Some(slot) = self.home.take() {
                    self.show_slot(slot);
                }
            }
        }
        if self.closing && !self.saving { iced::exit() } else { Task::none() }
    }

    fn show_slot(&mut self, slot: usize) {
        if let Some(i) = self.doc.in_slot(slot).filter(|&i| i != self.cur) {
            (self.popup, self.typing) = (None, None);
            self.go(i);
        }
    }

    /// Shows another profile, at the level the mouse starts it with.
    fn go(&mut self, profile: usize) {
        (self.cur, self.level) = (profile, self.doc.profiles[profile].start);
        self.settle();
    }

    /// Chooses the level the mouse uses, unless that one is just being changed here.
    fn follow(&mut self) {
        let (Some(mem), Some((slot, _)), Some(at)) = (&self.mem, self.live, self.at) else { return };
        let p = &self.doc.profiles[self.cur];
        if p.slot != slot || matches!(self.press, Some((Id::Level(_), _))) {
            return;
        }
        let now = mem.levels(slot).get(at).and_then(|v| p.dpi.iter().position(|d| d == v));
        if let Some(level) = now.filter(|&l| l != self.level) {
            self.level = level;
            self.typing = self.typing.take().filter(|t| t.0 == Id::Hex);
        }
    }

    /// A second after the last change, and never in the middle of one, everything new goes to the mouse.
    fn autosave(&mut self, now: bool) {
        let busy = self.saving || self.press.is_some() || self.recording.is_some();
        if busy || !self.dirty.is_some_and(|d| now || d.elapsed() >= Duration::from_secs(1)) {
            return;
        }
        let keep = State::of(&self.doc);
        if !self.demo && keep != self.kept {
            if let Err(e) = keep.save() {
                self.say(format!("Macros and games aren't saved: {e}"));
            }
            self.kept = keep;
        }
        let (Link::On, Some(mem)) = (self.link, &self.mem) else { return };
        self.dirty = None;
        self.trouble = None;
        match mem.with(&self.doc) {
            Ok(new) if new == **mem => {}
            Ok(new) => {
                self.saving = true;
                self.order(Order::Save(Arc::new(new)));
            }
            Err(why) => {
                self.trouble = Some(why.clone());
                self.say(format!("Not saved: {why}"));
            }
        }
    }

    /// Has the mouse use the chosen profile and DPI level, and show its lights as they are here.
    fn sync(&mut self) {
        let (Link::On, Some(mem)) = (self.link, &self.mem) else { return };
        let p = &self.doc.profiles[self.cur];
        // While it's saving, the mouse chooses the profile by itself. One that's new isn't on it yet.
        if self.live.is_none_or(|l| l.0 != p.slot) && !self.saving && mem.on(p.slot) {
            self.live = Some((p.slot, mem.lights(p.slot)));
            self.at = None;
            self.order(Order::Select(p.slot));
        }
        // A level that isn't stored yet follows once it is.
        let level = mem.levels(p.slot).iter().position(|&v| v == p.dpi[self.level]);
        if level.is_some() && level != self.at && !self.saving && self.live.is_some_and(|l| l.0 == p.slot) {
            self.at = level;
            level.into_iter().for_each(|l| self.order(Order::Level(l)));
        }
        let lights = p.light.map(light_bytes);
        if self.live.is_some_and(|l| l.0 == p.slot && l.1 != lights) {
            self.live = Some((p.slot, lights));
            self.order(Order::Light(lights));
        }
    }

    /// Draws at the chosen size, or smaller where the window has no room for it.
    fn rescale(&mut self) {
        let most = (self.window.width / SMALLEST.width).min(self.window.height / SMALLEST.height);
        self.scale = ((f32::from(self.set.size) / 100.0).min(most) * 100.0 + 0.001).floor().max(10.0) / 100.0;
    }

    fn say(&mut self, what: impl Into<String>) {
        self.motion.forget("toast");
        self.toast = Some((what.into(), Instant::now()));
    }

    /// Changes what's edited, as one undo step for each click or drag.
    fn edit(&mut self, change: impl FnOnce(&mut Doc, usize)) {
        let before = (self.doc.clone(), self.cur, self.mac);
        change(&mut self.doc, self.cur);
        if self.doc != before.0 {
            if !self.changed || (self.press.is_none() && self.recording.is_none()) {
                self.undo.push(before);
                if self.undo.len() > 100 {
                    self.undo.remove(0);
                }
            }
            self.changed = true;
            self.dirty = Some(Instant::now());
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
        if let Some((doc, cur, mac)) = from.pop() {
            to.push((std::mem::replace(&mut self.doc, doc), self.cur, self.mac));
            (self.cur, self.mac) = (cur, mac);
            self.popup = None;
            self.typing = None;
            self.dirty = Some(Instant::now());
            self.settle();
        }
    }

    /// Everything a button can do, by group.
    pub fn groups(&self) -> Vec<(&'static str, Vec<Act>)> {
        let mut g: Vec<_> = codes::NAMED.iter().map(|(n, all)| (*n, all.iter().map(|c| Act::Code(c.1)).collect::<Vec<_>>())).collect();
        g[0].1.insert(5, Act::Macro(DOUBLE.into()));
        g.splice(4..4, codes::key_groups().map(|(n, all)| (n, all.into_iter().map(Act::Code).collect())));
        g.push(("Macros", self.doc.macros.iter().map(|m| Act::Macro(m.name.clone())).collect()));
        let mut runs: Vec<Act> = Vec::new();
        for a in self.doc.profiles.iter().flat_map(|p| &p.binds).flatten() {
            if matches!(a, Act::Run(..)) && !runs.contains(a) {
                runs.push(a.clone());
            }
        }
        // This one stands for any other.
        runs.push(Act::Run(String::new(), String::new()));
        g.push(("Apps and commands", runs));
        g.push((OFF, vec![Act::Code(codes::OFF)]));
        g
    }

    fn bind(&mut self, button: Option<u8>, act: Act) -> Task<Message> {
        let Some(button) = button else {
            self.say("Choose a button first");
            return Task::none();
        };
        let (bank, b) = (self.bank, button as usize);
        let mut test = self.doc.clone();
        test.bind(self.cur, bank, b, act.clone());
        if !test.profiles[self.cur].can_click() {
            self.say("One button has to stay Left click");
            return Task::none();
        }
        self.sel = Some(button);
        if act == Act::Run(String::new(), String::new()) {
            return self.show_popup(Popup::Run(button, apps::installed()));
        }
        let runs = matches!(act, Act::Run(..));
        let new = self.doc.profiles[self.cur].binds[bank][b] != act;
        self.edit(|d, p| d.bind(p, bank, b, act));
        if new {
            self.beat.bound = Some((button, self.hand, self.motion.now.get()));
        }
        if runs { self.needs_background() } else { Task::none() }
    }

    /// Asks for the background part if what was just chosen can't work without it.
    fn needs_background(&mut self) -> Task<Message> {
        if self.set.background { Task::none() } else { self.show_popup(Popup::Background) }
    }

    /// Turns the background part on or off. It sees the settings change and quits by itself.
    fn keep_running(&mut self, on: bool) -> Task<Message> {
        self.set.background = on;
        if on && !self.demo {
            // It reads them when it starts.
            if let Err(e) = self.set.save().and_then(|()| watch::start()) {
                self.set.background = false;
                self.say(format!("It didn't start: {e}"));
            }
        }
        if !on && self.set.login { self.start_at_login(false) } else { Task::none() }
    }
    fn start_at_login(&mut self, on: bool) -> Task<Message> {
        self.set.login = on;
        if self.demo {
            return Task::none();
        }
        Task::perform(async move { watch::at_login(on) }, move |done| Message::AtLogin(on, done))
    }

    fn save_profile(&self) -> Task<Message> {
        let (text, name) = (setup::write(&self.doc, self.cur), format!("{}.json", self.doc.profiles[self.cur].name.replace('/', "-")));
        let ask = rfd::AsyncFileDialog::new().set_title("Save profile").set_file_name(name).add_filter("G502 profile", &["json"]);
        Task::perform(async move { Some(std::fs::write(ask.save_file().await?.path(), text).map_err(|e| e.to_string())) }, Message::Wrote)
    }
    fn find_profile(&self) -> Task<Message> {
        let slot = self.doc.profiles[self.cur].slot;
        let ask = rfd::AsyncFileDialog::new().set_title("Load profile").add_filter("G502 profile", &["json"]);
        let read = |path: &std::path::Path| match std::fs::metadata(path) {
            Ok(m) if m.len() > 1_000_000 => Err("That file is too big for a profile".into()),
            _ => std::fs::read_to_string(path).map_err(|e| format!("The file can't be read: {e}")),
        };
        Task::perform(async move { Some(read(ask.pick_file().await?.path())) }, move |text| Message::Loaded(slot, text))
    }
    fn load_profile(&mut self, slot: usize, text: Result<String, String>) {
        let Some(i) = self.doc.in_slot(slot) else { return };
        let mut new = self.doc.clone();
        match text.and_then(|t| setup::read(&t, &mut new, i)) {
            Ok(left) => {
                self.edit(|d, _| *d = new);
                self.go(i);
                self.say(if left > 0 { "Loaded, without the commands in it" } else { "Loaded" });
            }
            Err(why) => self.say(why),
        }
    }

    /// The key or shortcut that was asked for.
    fn taken(&mut self, code: Code) {
        match self.capture.take() {
            Some(Take::Button) => drop(self.bind(self.sel, Act::Code(code))),
            Some(Take::Step) => self.add_step(Step::Press(code, TAP)),
            None => {}
        }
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
    /// Gives the chosen lights one colour, made from the one they show now.
    fn tint(&mut self, change: impl FnOnce([f32; 3]) -> [f32; 3]) {
        let hsv = change(self.light().hsv);
        self.relight(|l| l.hsv = hsv);
    }
    fn paint(&mut self, c: [u8; 3]) {
        if self.zones().iter().all(|&z| rgb_of(self.doc.profiles[self.cur].light[z].hsv) == c) {
            return;
        }
        // Grey has no hue and black no strength either, so the board stays where it was.
        self.tint(|old| match hsv_of(c) {
            [_, _, 0.0] => [old[0], old[1], 0.0],
            [_, 0.0, v] => [old[0], 0.0, v],
            new => new,
        });
    }
    fn mix(&mut self, part: usize, change: impl FnOnce(u8) -> u8) {
        let mut c = rgb_of(self.light().hsv);
        c[part] = change(c[part]);
        self.paint(c);
    }

    fn open(&mut self, m: Menu, on: bool) {
        self.set.open.retain(|&o| o != m && !(on && m.at_bottom() && o.at_bottom()));
        if on {
            self.page = None;
            // The levels don't come from where they were when it was last open.
            if m == Menu::Dpi {
                self.motion.forget_levels(0);
            }
            self.set.open.push(m);
            self.make_room();
        }
        if m == Menu::Buttons && !on {
            self.search.clear();
        }
        if m == Menu::Macros && !on {
            self.stop_recording();
        }
        self.capture = None;
    }

    /// In a small window, the menu opened first makes room for the newest.
    fn make_room(&mut self) {
        while self.set.open.len() > 1 && frame(self.size, &self.set.open).1 < 0.7 {
            self.set.open.remove(0);
        }
    }

    fn choose(&mut self, button: u8) {
        self.sel = Some(button);
        let now = &self.doc.profiles[self.cur].binds[self.bank][button as usize];
        self.fold = self.groups().iter().position(|g| g.1.contains(now));
        self.search.clear();
        self.scroll.remove(&LIST);
        self.open(Menu::Buttons, true);
    }

    fn close_popup(&mut self) {
        let name = self.name.trim().to_string();
        match self.popup.take() {
            Some(Popup::Profile) if !name.is_empty() => self.edit(|d, p| d.profiles[p].name = name),
            Some(Popup::Macro) if !name.is_empty() && self.doc.find_macro(&name).is_none() => {
                let i = self.mac;
                self.edit(|d, _| {
                    let old = std::mem::replace(&mut d.macros[i].name, name.clone());
                    d.profiles.iter_mut().flat_map(|p| &mut p.binds).flatten().filter(|b| **b == Act::Macro(old.clone())).for_each(|b| *b = Act::Macro(name.clone()));
                });
            }
            _ => {}
        }
    }

    fn show_popup(&mut self, p: Popup) -> Task<Message> {
        let named = p.named();
        self.name = match p {
            Popup::Profile => self.doc.profiles[self.cur].name.clone(),
            Popup::Macro => self.doc.macros[self.mac].name.clone(),
            _ => String::new(),
        };
        self.popup = Some(p);
        if named { iced::widget::operation::focus("name").chain(iced::widget::operation::select_all("name")) } else { Task::none() }
    }

    fn type_in(&mut self, id: Id, now: String) -> Task<Message> {
        self.typing = Some((id, now));
        iced::widget::operation::focus("typed").chain(iced::widget::operation::select_all("typed"))
    }

    fn typed(&mut self, s: &str) {
        let Some((id, now)) = &mut self.typing else { return };
        if *id != Id::Hex {
            *now = s.chars().filter(char::is_ascii_digit).take(5).collect();
            return;
        }
        *now = s.chars().filter(char::is_ascii_hexdigit).take(6).collect::<String>().to_ascii_uppercase();
        if let Some(c) = colour(now).filter(|_| now.len() == 6) {
            self.paint(c);
        }
    }

    /// Uses what was typed.
    fn finish_typing(&mut self) {
        let Some((id, typed)) = self.typing.take() else { return };
        if id == Id::Hex {
            return match colour(&typed) {
                Some(c) => self.paint(c),
                None if typed.is_empty() => {}
                None => self.say("A hex code has 6 characters"),
            };
        }
        let Some(v) = typed.parse::<f32>().ok().map(crate::model::step_dpi) else { return };
        let i = self.level;
        if self.doc.profiles[self.cur].dpi.iter().enumerate().any(|(j, &d)| j != i && d == v) {
            return self.say(format!("There is already a level at {v}"));
        }
        let mut to = i;
        self.edit(|d, p| to = d.profiles[p].move_level(i, v));
        self.level = to;
    }

    fn pressed(&mut self, mut id: Option<Id>, at: Point) {
        (self.press, self.picked, self.hand) = (None, false, at);
        self.tapped = id.map(|id| (id, at, self.motion.now.get()));
        self.capture = None;
        self.sure &= id == Some(Id::Original);
        let dpi = |a: &App, i: usize| a.doc.profiles[a.cur].dpi.get(i).copied();
        let meant = if let Some(Id::Level(i)) = id { dpi(self, i) } else { None };
        self.finish_typing();
        // What was typed may have moved past the level that's pressed.
        if meant.is_some() {
            id = (0..).map_while(|i| dpi(self, i)).position(|v| Some(v) == meant).map(Id::Level);
        }
        self.focus = None;
        self.changed = false;
        if self.page.is_some() && !self.page_at().contains(at) {
            // The press only closed the settings.
            self.page = None;
            return;
        }
        if self.popup.is_some() && !matches!(id, Some(Id::Row(_) | Id::Panel(9))) {
            self.close_popup();
            // The press only closed the list.
            self.press = None;
            return;
        }
        self.press = id.map(|id| (id, at));
        // The background lets go of what's chosen.
        if id.is_none() {
            self.step = None;
            if self.set.open.contains(&Menu::Buttons) {
                self.sel = None;
            }
        }
        if id == Some(Id::Rail) {
            let v = dpi_from(self.along(Id::Rail, at));
            let mut new = None;
            self.edit(|d, p| new = d.profiles[p].insert_level(v));
            let near = |l: &Vec<u16>| (0..l.len()).min_by_key(|&i| l[i].abs_diff(v)).unwrap_or(0);
            self.level = new.unwrap_or_else(|| near(&self.doc.profiles[self.cur].dpi));
            self.press = Some((Id::Level(self.level), at));
        } else if let Some(Id::Level(i)) = id {
            self.picked = i != self.level;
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
                self.tint(|h| [h[0], t, v]);
            }
            Id::Hue => self.tint(|h| [t.min(0.9999), h[1], h[2]]),
            Id::Rgb(i) => self.mix(i, |_| (t * 255.0).round() as u8),
            Id::Speed => self.relight(|l| l.tenths = 200 - (t * 190.0).round() as u16),
            Id::Bright => self.relight(|l| l.bright = (t * 100.0).round().max(1.0) as u8),
            _ => {}
        }
    }

    fn dragged(&mut self, over: Option<Id>, at: Point) {
        (self.over, self.hand) = (over, at);
        let Some((id, from)) = self.press else { return };
        match id {
            Id::Act(g, i) if self.drag.is_some() || from.distance(at) > 5.0 => {
                // It would slide over the message.
                self.toast = None;
                self.drag = Some((self.groups()[g].1[i].clone(), at));
            }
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
        // Pulled away and back again, nothing changed after all.
        if self.changed && self.undo.last().is_some_and(|u| u.0 == self.doc) {
            self.undo.pop();
        }
        if let Some((action, _)) = self.drag.take() {
            if let Some(Id::Button(b) | Id::Tag(b)) = over {
                return self.bind(Some(b), action);
            }
            return Task::none();
        }
        match (press, over) {
            // A press that moved, added or chose the level isn't a click on it.
            (Some((Id::Level(_), _)), _) if self.changed || self.picked => Task::none(),
            (Some((a, _)), Some(b)) if a == b => self.click(a),
            _ => Task::none(),
        }
    }

    pub fn click(&mut self, id: Id) -> Task<Message> {
        match id {
            Id::Profile(i) if i == self.cur => return self.show_popup(Popup::Profile),
            Id::Profile(i) => {
                self.home = None;
                self.go(i);
            }
            Id::AddProfile => {
                let mut at = None;
                self.edit(|d, p| at = d.copy_profile(p, None));
                self.cur = at.unwrap_or(self.cur);
                return self.show_popup(Popup::Profile);
            }
            Id::Undo => self.back(false),
            Id::Redo => self.back(true),
            Id::Gear if self.page.is_some() => self.page = None,
            Id::Gear => {
                self.popup = None;
                if self.set.seen != VERSION {
                    self.tab = NEWS_TAB;
                }
                self.page = Some(self.tab);
                self.looked();
            }
            Id::Tab(t) => {
                self.tab = t;
                self.page = Some(t);
                self.scroll.remove(&NEWS);
                self.looked();
            }
            Id::Menu(m) => self.open(m, !self.set.open.contains(&m)),
            Id::Close(m) => self.open(m, false),
            Id::Button(b) | Id::Tag(b) => self.choose(b),
            Id::Lamp(z) => {
                self.zone = z + 1;
                self.open(Menu::Lights, true);
            }
            Id::Bank(b) => self.bank = b,
            Id::Fold(f) => self.fold = if self.fold == Some(f) { None } else { Some(f) },
            Id::Act(g, i) => {
                let action = self.groups()[g].1[i].clone();
                return self.bind(self.sel, action);
            }
            Id::Capture => self.capture = Some(Take::Button),
            Id::AllLabels => self.set.all_labels = !self.set.all_labels,
            Id::Zone(z) => self.zone = z,
            Id::Fx(f) => {
                let (fx, (program, package)) = (Fx::ALL[f], follow::needs(Fx::ALL[f]));
                if fx.follows() && !follow::has(program) {
                    self.say(format!("Install {package} for that"));
                    return Task::none();
                }
                self.relight(|l| l.fx = fx);
                if fx.follows() {
                    return self.needs_background();
                }
            }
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
            Id::Macro(i) => {
                self.stop_recording();
                (self.mac, self.step) = (i, None);
            }
            Id::NewMacro => {
                self.stop_recording();
                self.changed = false;
                self.edit(|d, _| {
                    let name = d.free_name("Macro", |d, n| d.find_macro(n).is_some());
                    d.macros.push(Macro { name, play: Play::Once, steps: Vec::new() });
                });
                (self.mac, self.step) = (self.doc.macros.len() - 1, None);
            }
            Id::Play(i) => self.edit_macro(|m, _| m.play = [Play::Once, Play::Held, Play::Toggle][i]),
            Id::Record if self.recording.is_some() => self.stop_recording(),
            Id::Record => (self.recording, self.changed, self.step) = (Some(Instant::now()), false, None),
            Id::Step(i) => self.step = if self.step == Some(i) { None } else { Some(i) },
            Id::AddStep => return self.show_popup(Popup::AddStep),
            Id::DropStep => self.edit_macro(|m, s| {
                if let Some(s) = s {
                    m.steps.remove(s);
                }
            }),
            Id::Shorter => self.change_wait(-10),
            Id::Longer => self.change_wait(10),
            Id::Game(i) => return self.show_popup(Popup::Game(i)),
            Id::AddGame => return self.show_popup(Popup::AddGame(open_windows())),
            Id::ByGame => {
                self.edit(|d, _| d.by_game = !d.by_game);
                if self.doc.by_game {
                    return self.needs_background();
                }
            }
            Id::Accent(a) => self.set.accent = a,
            Id::Ground(g) => self.set.ground = g,
            Id::Size(s) => self.set.size = SIZES[s],
            Id::Animate => self.set.animate = !self.set.animate,
            Id::Bar(m) => {
                self.set.bar[m as usize] = !self.set.bar[m as usize];
                self.set.open.retain(|&o| o != m);
            }
            Id::Reopen => self.set.reopen = !self.set.reopen,
            Id::Background => return self.keep_running(!self.set.background),
            Id::Login => return self.start_at_login(!self.set.login),
            // How the app looks, not what it does.
            Id::Reset => self.set = Settings { background: self.set.background, login: self.set.login, ..Settings::default() },
            Id::Factory => {
                if let Some(m) = self.mem.clone() {
                    self.edit(|d, p| d.profiles[p] = m.factory_profile(d.profiles[p].slot));
                }
            }
            Id::Original if self.sure => {
                (self.sure, self.reload, self.dirty, self.saving) = (false, true, None, true);
                self.order(Order::Restore);
            }
            Id::Original => self.sure = true,
            Id::Retry => self.dirty = Instant::now().checked_sub(Duration::from_secs(1)),
            Id::CopyCommand => {
                self.say("Copied");
                return iced::clipboard::write(App::command());
            }
            Id::Row(i) => return self.pick_row(i),
            Id::Level(i) if i != self.level => self.level = i,
            Id::Level(i) => {
                return self.type_in(id, self.doc.profiles[self.cur].dpi[i].to_string());
            }
            Id::Hex => return self.type_in(id, scene::hex_code(rgb_of(self.light().hsv))),
            Id::Rail | Id::Board | Id::Hue | Id::Rgb(_) | Id::Speed | Id::Bright | Id::Panel(_) => {}
        }
        Task::none()
    }

    fn looked(&mut self) {
        if self.tab == NEWS_TAB {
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
            if let Some(ms) = s.and_then(|s| m.steps.get_mut(s)).and_then(Step::ms) {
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
                r.extend(["Save to a file".to_string(), "Load from a file".into()]);
                if self.doc.profiles.len() > 1 {
                    r.push("Delete profile".to_string());
                }
                r
            }
            Some(Popup::Macro) => vec!["Delete macro".into()],
            Some(Popup::AddStep) => std::iter::once("Press a key").chain(STEP_CHOICES.iter().map(|c| c.0)).map(String::from).collect(),
            Some(Popup::AddGame(w)) if w.is_empty() => vec!["No windows are open".into()],
            Some(Popup::AddGame(w)) => w.iter().map(|w| w.1.clone()).collect(),
            Some(Popup::Game(_)) => self.doc.profiles.iter().map(|p| p.name.clone()).chain(["Remove game".into()]).collect(),
            Some(Popup::Run(_, all)) => {
                let (typed, find) = (self.name.trim(), self.name.trim().to_lowercase());
                let line = (!typed.is_empty()).then(|| format!("Run “{typed}”"));
                all.iter().filter(|a| a.0.to_lowercase().contains(&find)).map(|a| a.0.clone()).take(APPS - usize::from(line.is_some())).chain(line).collect()
            }
            Some(Popup::Background) => vec!["Keep it running".into(), "Not now".into()],
            None => Vec::new(),
        }
    }

    fn pick_row(&mut self, i: usize) -> Task<Message> {
        let row = self.rows().get(i).cloned().unwrap_or_default();
        match self.popup.clone() {
            Some(Popup::Profile) if row.starts_with("Copy") => {
                self.close_popup();
                let mut at = None;
                self.edit(|d, p| {
                    let name = d.free_name(&d.profiles[p].name.clone(), |d, n| d.profiles.iter().any(|p| p.name == n));
                    at = d.copy_profile(p, Some(name));
                });
                self.cur = at.unwrap_or(self.cur);
            }
            Some(Popup::Profile) if row.ends_with("a file") => {
                self.close_popup();
                return if row.starts_with("Save") { self.save_profile() } else { self.find_profile() };
            }
            Some(Popup::Run(button, all)) => {
                let typed = self.name.trim().to_string();
                // The last row is what was typed.
                let act = match all.iter().find(|a| a.0 == row).filter(|_| typed.is_empty() || i + 1 < self.rows().len()) {
                    Some((name, run)) => Act::Run(name.clone(), run.clone()),
                    None if typed.is_empty() => return Task::none(),
                    None => Act::Run(typed.clone(), typed),
                };
                self.popup = None;
                return self.bind(Some(button), act);
            }
            Some(Popup::Background) => {
                self.popup = None;
                return if i == 0 { self.keep_running(true) } else { Task::none() };
            }
            Some(Popup::Profile) => self.edit(|d, p| d.remove_profile(p)),
            Some(Popup::Macro) => {
                let m = self.mac;
                self.edit(|d, _| d.remove_macro(m));
            }
            Some(Popup::AddStep) if i == 0 => self.capture = Some(Take::Step),
            Some(Popup::AddStep) => self.add_step(STEP_CHOICES[i - 1].1.clone()),
            Some(Popup::AddGame(w)) => {
                if let Some((class, name)) = w.get(i).cloned() {
                    self.edit(|d, profile| {
                        if !d.games.iter().any(|g| g.class == class) {
                            let slot = d.profiles[profile].slot;
                            d.games.push(Game { name, class, slot });
                        }
                    });
                }
            }
            Some(Popup::Game(g)) if i < self.doc.profiles.len() => self.edit(|d, _| d.games[g].slot = d.profiles[i].slot),
            Some(Popup::Game(g)) => self.edit(|d, _| drop(d.games.remove(g))),
            None => {}
        }
        self.popup = None;
        Task::none()
    }

    /// Keeps a key going down or up, and how long it took since the last.
    fn record(&mut self, code: Code, down: bool) {
        let Some(last) = self.recording else { return };
        let ms = last.elapsed().as_millis().clamp(2, 65_535) as u16;
        let steps = self.doc.macros.get(self.mac).map_or(&[][..], |m| &m.steps);
        let count = |s: Step| steps.iter().filter(|x| **x == s).count();
        // Letting go of a key that went down before the recording isn't part of it.
        if !down && count(Step::Down(code)) <= count(Step::Up(code)) {
            return;
        }
        self.recording = Some(Instant::now());
        self.edit_macro(|m, _| match m.steps.last() {
            Some(Step::Down(c)) if !down && *c == code => {
                m.steps.pop();
                m.steps.push(Step::Press(code, ms));
            }
            last => {
                if last.is_some() {
                    m.steps.push(Step::Wait(ms));
                }
                m.steps.push(if down { Step::Down(code) } else { Step::Up(code) });
            }
        });
        self.scroll.insert(STEPS, f32::MAX);
    }

    /// Ends the recording. What's still held is let go, or it would stay down.
    fn stop_recording(&mut self) {
        if self.recording.is_none() {
            return;
        }
        let down: Vec<Code> = self.doc.macros.get(self.mac).map_or(&[][..], |m| &m.steps).iter().filter_map(|s| if let Step::Down(c) = s { Some(*c) } else { None }).collect();
        down.into_iter().for_each(|c| self.record(c, false));
        self.recording = None;
    }

    fn key_up(&mut self, k: Physical) {
        let Some(code) = codes::pressed(k) else { return };
        self.record(code, false);
        // Ctrl and the like count on their own once they're let go without another key.
        if code[3] == 0 {
            self.taken(code);
        }
    }

    fn key(&mut self, key: &Key, mods: Modifiers, repeat: bool, place: Option<Physical>) -> Task<Message> {
        let named = if let Key::Named(n) = key { Some(*n) } else { None };
        let code = place.and_then(codes::pressed).filter(|_| !repeat);
        if self.capture.is_some() {
            if named == Some(Named::Escape) {
                self.capture = None;
            } else if let Some(c) = code.filter(|c| c[3] != 0) {
                self.taken(codes::key(codes::mods(mods), c[3]));
            }
            return Task::none();
        }
        if self.recording.is_some() {
            if named == Some(Named::Escape) {
                self.stop_recording();
            } else if let Some(c) = code {
                self.record(c, true);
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
            Some(Id::Board) => self.tint(|h| [h[0], (h[1] + x * 0.02).clamp(0.0, 1.0), (h[2] + y * 0.02).clamp(0.0, 1.0)]),
            Some(Id::Hue) => self.tint(|h| [(h[0] + by * 0.01).rem_euclid(1.0), h[1], h[2]]),
            Some(Id::Rgb(i)) => self.mix(i, |v| if by > 0.0 { v.saturating_add(1) } else { v.saturating_sub(1) }),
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
        all.insert(2, if self.film() { space().into() } else { iced::widget::shader(self.stage()).width(Fill).height(Fill).into() });
        // Over everything but its own words, which are on the last layer.
        all.insert(LAYERS, if self.plays() { iced::widget::shader(self.shot()).width(Fill).height(Fill).into() } else { space().into() });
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
        all.push(field(self.name_at(), "name", if matches!(self.popup, Some(Popup::Run(..))) { "App or command" } else { "Name" }, &self.name, Message::Name, false));
        all.push(field(self.typing_at(), "typed", "", self.typing.as_ref().map_or("", |t| &t.1), Message::Typed, true));
        stack(all).width(Fill).height(Fill).into()
    }
}

/// The colour of a hex code with 6 characters, or 3 as on the web.
fn colour(code: &str) -> Option<[u8; 3]> {
    let long = if code.len() == 3 { code.chars().flat_map(|c| [c, c]).collect() } else { code.to_string() };
    let n = u32::from_str_radix(&long, 16).ok().filter(|_| long.len() == 6)?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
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
