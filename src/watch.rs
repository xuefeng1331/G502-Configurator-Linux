//! The background part: `g502 --watch`. It has no window. It gives each game its profile, starts what buttons start,
//! lets the lights follow the screen or the music, and shows an icon in the bar.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::codes::G_SHIFT;
use crate::follow::{self, Source};
use crate::memory::{LightBytes, Memory};
use crate::model::{Act, Doc, Fx, Profile, rgb_of};
use crate::mouse::{Fail, Mouse, WATCH, fake, wait};
use crate::settings::{Settings, State, folder};
use crate::tray;
use crate::worker::{self, Line};

/// What the background part hears.
#[derive(Debug, Clone)]
pub enum Said {
    /// The window with this class is in front now.
    Front(String),
    /// The window wrote its files.
    Files,
    Screen([u8; 3]),
    /// How loud the music is, 0 to 1.
    Loud(f32),
    /// The sound can't be heard any more.
    Deaf,
    /// From the icon in the bar.
    Open,
    Pick(usize),
    Pause,
    Quit,
}

/// A window has to stay in front this long, and a DPI level has to stay, before anything is made of it.
const QUIET: Duration = Duration::from_millis(150);

/// Decides what happens. It knows no mouse and no desktop.
pub struct Brain {
    pub doc: Doc,
    pub slot: usize,
    /// Where to go back to when a game is left.
    home: Option<usize>,
    /// The window in front, and one that only just came there.
    class: String,
    next: Option<(String, Instant)>,
    /// What to show in a moment.
    word: Option<(String, Instant)>,
    /// The buttons that are down.
    down: u16,
    pub paused: bool,
}

impl Brain {
    pub fn new(doc: Doc, slot: usize) -> Brain {
        Brain { doc, slot, home: None, class: String::new(), next: None, word: None, down: 0, paused: false }
    }

    fn profile(&self) -> Option<&Profile> {
        self.doc.in_slot(self.slot).map(|i| &self.doc.profiles[i])
    }

    pub fn focus(&mut self, class: String, now: Instant) {
        // Without a class it's the desktop or a menu, and the app's own window changes nothing either.
        self.next = Some((class, now)).filter(|n| !n.0.is_empty());
    }

    /// What a moment's quiet brings: a profile to choose, and a word to show.
    pub fn tick(&mut self, now: Instant) -> (Option<usize>, Option<String>) {
        let ripe = |t: &Instant| now.saturating_duration_since(*t) >= QUIET;
        let to = self.next.take_if(|n| ripe(&n.1)).and_then(|(class, _)| {
            self.class = class;
            self.wanted()
        });
        (to, self.word.take_if(|w| ripe(&w.1)).map(|w| w.0))
    }
    /// How long until `tick` has something to do.
    pub fn rest(&self, now: Instant) -> Option<Duration> {
        [&self.next, &self.word].into_iter().flatten().map(|x| (x.1 + QUIET).saturating_duration_since(now)).min()
    }

    /// The profile the window in front should have, if it isn't in use yet.
    pub fn wanted(&mut self) -> Option<usize> {
        if self.paused || !self.doc.by_game || self.class == "g502" {
            return None;
        }
        let game = self.doc.games.iter().find(|g| g.class == self.class).map(|g| g.slot).filter(|&s| self.doc.in_slot(s).is_some());
        let to = match game {
            Some(slot) if slot != self.slot => {
                self.home.get_or_insert(self.slot);
                slot
            }
            Some(_) => return None,
            None => self.home.take()?,
        };
        (to != self.slot && self.doc.in_slot(to).is_some()).then_some(to)
    }

    /// This part chose a profile for a game.
    pub fn chose(&mut self, slot: usize, now: Instant) {
        self.slot = slot;
        self.say_profile(now);
    }
    /// The mouse uses another profile than this part chose, so someone else did: it stays when the game is left.
    pub fn moved(&mut self, slot: usize, now: Instant) {
        if slot != self.slot {
            (self.slot, self.home) = (slot, None);
            self.say_profile(now);
        }
    }
    fn say_profile(&mut self, now: Instant) {
        if let Some(name) = self.profile().map(|p| p.name.clone()) {
            self.say(name, now);
        }
    }
    pub fn say(&mut self, what: String, now: Instant) {
        // The app's own window already shows it.
        if self.class != "g502" {
            self.word = Some((what, now));
        }
    }
    /// The mouse uses another DPI level. A new profile brings one too, but that's not worth a word of its own.
    pub fn stepped(&mut self, dpi: u16, now: Instant) {
        if self.word.as_ref().is_none_or(|w| w.0.starts_with("DPI ")) {
            self.say(format!("DPI {dpi}"), now);
        }
    }

    /// Takes in which buttons are down, and says what to start.
    pub fn buttons(&mut self, down: u16) -> Vec<String> {
        let new = down & !std::mem::replace(&mut self.down, down);
        let Some(p) = self.profile().filter(|_| !self.paused) else { return Vec::new() };
        let is = |mask: u16, b: usize| mask >> b & 1 == 1;
        let bank = usize::from((0..11).any(|b| is(down, b) && p.binds[0][b] == Act::Code(G_SHIFT)));
        p.binds[bank].iter().enumerate().filter(|(b, _)| is(new, *b)).filter_map(|(_, a)| if let Act::Run(_, line) = a { Some(line.clone()) } else { None }).collect()
    }
    pub fn has_commands(&self) -> bool {
        self.doc.profiles.iter().flat_map(|p| &p.binds).flatten().any(|a| matches!(a, Act::Run(..)))
    }

    /// What each light follows, and its colour.
    pub fn follows(&self) -> [Option<(Fx, [f32; 3])>; 2] {
        self.profile().filter(|_| !self.paused).map_or([None; 2], |p| p.light.map(|l| l.fx.follows().then_some((l.fx, l.hsv))))
    }
}

/// Holds a place that only one can have. None if someone else has it.
pub fn only(name: &str) -> Option<File> {
    let mut f = File::options().read(true).write(true).create(true).truncate(false).open(place(name)).ok()?;
    // SAFETY: the descriptor is ours and open.
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return None;
    }
    let _ = f.set_len(0).and_then(|()| write!(f, "{}", std::process::id()));
    Some(f)
}
fn place(name: &str) -> PathBuf {
    dirs::runtime_dir().unwrap_or_else(std::env::temp_dir).join(format!("g502-{name}.lock"))
}

/// This program's file. After an update the old one is gone, and Linux says so in its name.
fn me() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let name = exe.as_os_str().as_bytes();
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(name.strip_suffix(b" (deleted)").unwrap_or(name))))
}

/// Starts something that goes on without this program.
fn detached(args: &[&std::ffi::OsStr]) -> std::io::Result<()> {
    let mut c = Command::new("setsid");
    c.arg("-f").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    c.current_dir(dirs::home_dir().unwrap_or_else(|| "/".into())).status().map(drop)
}

/// Starts the background part, unless it runs. One from before an update makes room for the new one.
pub fn start() -> Result<(), String> {
    if only("watch").is_none() {
        let pid: i32 = std::fs::read_to_string(place("watch")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let old = pid > 1 && std::fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|p| p.as_os_str().as_bytes().ends_with(b"/g502 (deleted)"));
        if !old {
            return Ok(());
        }
        // SAFETY: only sends a signal, to the program that holds our lock.
        unsafe { libc::kill(pid, libc::SIGTERM) };
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(50));
            if only("watch").is_some() {
                break;
            }
        }
    }
    let exe = me().ok_or("the app can't find itself")?;
    detached(&[exe.as_os_str(), "--watch".as_ref()]).map_err(|e| e.to_string())
}

const UNIT: &str = "g502.service";
fn unit(exe: &str) -> String {
    // In a unit file these three mean something.
    let exe = exe.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%");
    format!("[Unit]\nDescription=G502 Configurator in the background\nPartOf=graphical-session.target\nAfter=graphical-session.target\n\n[Service]\nExecStart=\"{exe}\" --watch\nKillMode=process\n\n[Install]\nWantedBy=graphical-session.target\n")
}
/// Has systemd start the background part at login, or not any more.
pub fn at_login(on: bool) -> Result<(), String> {
    let file = dirs::config_dir().ok_or("no home folder")?.join("systemd/user").join(UNIT);
    let systemctl = |args: &[&str]| match Command::new("systemctl").arg("--user").args(args).stdin(Stdio::null()).output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => Err(e.to_string()),
    };
    if on {
        let exe = me().ok_or("the app can't find itself")?;
        std::fs::create_dir_all(file.parent().ok_or("no home folder")?).and_then(|()| std::fs::write(&file, unit(&exe.to_string_lossy()))).map_err(|e| e.to_string())?;
        systemctl(&["daemon-reload"])?;
        systemctl(&["enable", UNIT])
    } else if file.exists() {
        systemctl(&["disable", UNIT])?;
        std::fs::remove_file(&file).map_err(|e| e.to_string())?;
        systemctl(&["daemon-reload"])
    } else {
        Ok(())
    }
}

/// Brings the app's window to the front, on Hyprland.
pub fn raise() {
    let ask = |args: &[&str]| Command::new("hyprctl").arg("dispatch").args(args).stdin(Stdio::null()).output().is_ok_and(|o| o.stdout.starts_with(b"ok"));
    // Versions with Lua settings want it said differently.
    if !ask(&["hl.dsp.focus({ window = \"class:^(g502)$\" })"]) {
        ask(&["focuswindow", "class:^(g502)$"]);
    }
}

/// Quits cleanly when Linux asks it to.
fn on_signals(line: Line<Said>) {
    // SAFETY: a zeroed set is filled by sigemptyset, and both outlive the calls. Threads started later block these too, so only `sigwait` gets them.
    let set = unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut set, s);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };
    std::thread::spawn(move || {
        let mut s = 0;
        // SAFETY: as above.
        unsafe { libc::sigwait(&set, &mut s) };
        line.send(Said::Quit);
    });
}

/// Tells when the window has written its files.
fn on_files(line: Line<Said>) -> Option<()> {
    let dir = folder()?;
    std::fs::create_dir_all(&dir).ok()?;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    // SAFETY: the path ends in a zero, and the new descriptor gets exactly one owner.
    let mut f = unsafe {
        let fd = libc::inotify_init1(libc::IN_CLOEXEC);
        if fd < 0 {
            return None;
        }
        let f = <File as std::os::fd::FromRawFd>::from_raw_fd(fd);
        if libc::inotify_add_watch(fd, path.as_ptr(), libc::IN_MOVED_TO) < 0 {
            return None;
        }
        f
    };
    std::thread::spawn(move || {
        let mut b = [0; 4096];
        while f.read(&mut b).is_ok() && line.send(Said::Files) {}
    });
    Some(())
}

/// Shows words for a moment. A new one takes the place of the last.
fn popups() -> mpsc::Sender<String> {
    let (tx, words) = mpsc::channel::<String>();
    std::thread::spawn(move || {
        let mut last = String::new();
        for w in words {
            let mut c = Command::new("notify-send");
            c.args(["-p", "-e", "-t", "1500", "-a", "G502 Configurator", "-i", "input-mouse"]);
            if !last.is_empty() {
                c.args(["-r", &last]);
            }
            if let Ok(o) = c.args(["--", &w]).stdin(Stdio::null()).stderr(Stdio::null()).output() {
                last = String::from_utf8_lossy(&o.stdout).trim().to_string();
            }
        }
    });
    tx
}

/// The mouse, what's on it, and what this part has it show and tell.
struct Held {
    m: Mouse,
    mem: Memory,
    spying: bool,
    shown: [Option<LightBytes>; 2],
}

struct Watch {
    line: Line<Said>,
    state: State,
    brain: Brain,
    popup: mpsc::Sender<String>,
    icon: Option<tray::Icon>,
    screen: Option<Source>,
    music: Option<Source>,
    colour: Option<[u8; 3]>,
    loud: f32,
}

impl Watch {
    fn dress(&mut self, mem: &Memory) {
        let mut doc = mem.read(&self.state.macros);
        self.state.dress(&mut doc);
        (doc.games, doc.by_game) = (self.state.games.clone(), self.state.by_game);
        self.brain.doc = doc;
    }

    fn found(&mut self, mut m: Mouse) -> Result<Held, Fail> {
        let mem = m.memory(|_| {})?;
        self.dress(&mem);
        let slot = m.slot()?;
        if slot != self.brain.slot {
            (self.brain.slot, self.brain.home) = (slot, None);
        }
        let mut h = Held { m, mem, spying: false, shown: [None; 2] };
        if let Some(to) = self.brain.wanted() {
            self.choose(&mut h, to)?;
        }
        Ok(h)
    }

    fn choose(&mut self, h: &mut Held, slot: usize) -> Result<(), Fail> {
        match h.m.select(slot) {
            Ok(()) => self.brain.chose(slot, Instant::now()),
            Err(e @ (Fail::Gone | Fail::Silent)) => return Err(e),
            Err(_) => {}
        }
        Ok(())
    }

    /// Takes in what the mouse said, and has it do what it should do now.
    fn serve(&mut self, h: &mut Held) -> Result<(), Fail> {
        self.answer(h)?;
        // What it said in the meantime would wait for the next thing to happen.
        while !h.m.presses.is_empty() || h.m.moved || h.m.stepped {
            self.answer(h)?;
        }
        Ok(())
    }

    fn answer(&mut self, h: &mut Held) -> Result<(), Fail> {
        h.m.listen()?;
        for down in std::mem::take(&mut h.m.presses) {
            for run in self.brain.buttons(down) {
                if let Err(e) = detached(&["sh".as_ref(), "-c".as_ref(), run.as_ref()]) {
                    self.brain.say(format!("Didn't start: {e}"), Instant::now());
                }
            }
        }
        if std::mem::take(&mut h.m.moved) {
            // It says so after a save as well.
            h.m.profiles(&mut h.mem)?;
            let mem = h.mem.clone();
            self.dress(&mem);
            self.brain.moved(h.m.slot()?, Instant::now());
            h.shown = [None; 2];
        }
        if std::mem::take(&mut h.m.stepped)
            && let Some(&dpi) = h.mem.levels(self.brain.slot).get(h.m.level()?)
        {
            self.brain.stepped(dpi, Instant::now());
        }
        let spy = self.brain.has_commands() && !self.brain.paused;
        if spy != h.spying {
            match h.m.spy(spy) {
                Err(e @ (Fail::Gone | Fail::Silent)) => return Err(e),
                _ => h.spying = spy,
            }
        }
        self.light(h)
    }

    /// Follows the screen and the music, and puts back what the mouse shows by itself where nothing is followed any more.
    fn light(&mut self, h: &mut Held) -> Result<(), Fail> {
        let follows = self.brain.follows();
        let any = |fx| follows.iter().flatten().any(|f| f.0 == fx);
        match (any(Fx::Screen), self.screen.is_some()) {
            (true, false) => self.screen = Some(follow::screen(self.line.clone())),
            (false, true) => (self.screen, self.colour) = (None, None),
            _ => {}
        }
        match (any(Fx::Music), self.music.is_some()) {
            (true, false) => self.music = follow::music(self.line.clone()),
            (false, true) => (self.music, self.loud) = (None, 0.0),
            _ => {}
        }
        for z in 0..2 {
            let c = match follows[z] {
                Some((Fx::Screen, _)) => self.colour,
                Some((_, hsv)) => Some(rgb_of(hsv).map(|v| (f32::from(v) * self.loud).round() as u8)),
                None => None,
            };
            let want = c.map(|[r, g, b]| [1, r, g, b, 0, 0, 0, 0, 0, 0, 0]);
            if want == h.shown[z] {
                continue;
            }
            // Until a first colour is known, the stored one stays.
            let bytes = want.unwrap_or_else(|| h.mem.lights(self.brain.slot)[z]);
            match h.m.lamp(z, &bytes) {
                Err(e @ (Fail::Gone | Fail::Silent)) => return Err(e),
                _ => h.shown[z] = want,
            }
        }
        Ok(())
    }

    /// False when it's time to quit.
    fn hear(&mut self, s: Said, held: &mut Option<Held>, demo: bool) -> Result<bool, Fail> {
        let (mut pick, by_hand) = (None, matches!(s, Said::Pick(_)));
        match s {
            Said::Front(class) => self.brain.focus(class, Instant::now()),
            Said::Files => {
                if !demo && !Settings::load().background {
                    return Ok(false);
                }
                self.state = State::load();
                if let Some(h) = held {
                    let mem = h.mem.clone();
                    self.dress(&mem);
                }
            }
            Said::Screen(c) => self.colour = Some(c),
            Said::Loud(l) => self.loud = l,
            Said::Deaf => (self.music, self.loud) = (None, 0.0),
            Said::Open => {
                if let Some(exe) = me() {
                    let _ = detached(&[exe.as_os_str(), "--demo".as_ref()][..if demo { 2 } else { 1 }]);
                }
            }
            Said::Pick(slot) => pick = Some(slot),
            Said::Pause => {
                self.brain.paused = !self.brain.paused;
                pick = self.brain.wanted();
            }
            Said::Quit => return Ok(false),
        }
        if let (Some(slot), Some(h)) = (pick, held) {
            self.choose(h, slot)?;
            if by_hand {
                self.brain.home = None;
            }
        }
        Ok(true)
    }

    fn run(&mut self, mut open: impl FnMut() -> Result<Mouse, Fail>, said: &mpsc::Receiver<Said>, ear: &mut std::os::unix::net::UnixStream, demo: bool) {
        let mut held: Option<Held> = None;
        let mut again = Instant::now();
        loop {
            if held.is_none() && Instant::now() >= again {
                held = open().and_then(|m| self.found(m)).ok();
                again = Instant::now() + Duration::from_secs(1);
            }
            let mut done = Ok(true);
            for s in said.try_iter().collect::<Vec<_>>() {
                done = self.hear(s, &mut held, demo);
                if !matches!(done, Ok(true)) {
                    break;
                }
            }
            let (to, word) = self.brain.tick(Instant::now());
            if let Some(h) = &mut held {
                let served = done.clone().and_then(|_| to.map_or(Ok(()), |s| self.choose(h, s))).and_then(|()| self.serve(h));
                if served.is_err() {
                    held = None;
                }
            }
            if let Some(w) = word.filter(|_| !self.brain.paused) {
                let _ = self.popup.send(w);
            }
            if done == Ok(false) {
                break;
            }
            if let Some(i) = &mut self.icon {
                let names = self.brain.doc.profiles.iter().map(|p| (p.slot, p.name.clone())).collect();
                i.show(if held.is_some() { names } else { Vec::new() }, self.brain.slot, self.brain.paused);
            }
            let fd = held.as_ref().map_or(-1, |h| h.m.fd());
            let rest = self.brain.rest(Instant::now()).or((held.is_none()).then_some(Duration::from_secs(1)));
            if wait([fd, ear.as_raw_fd()], rest.map_or(-1, |r| r.as_millis() as i32 + 1))[1] && !worker::heard(ear) {
                break;
            }
        }
        // The mouse goes on by itself.
        self.brain.paused = true;
        if let Some(h) = &mut held {
            let _ = self.serve(h);
        }
    }
}

pub fn run(demo: bool) -> Result<(), String> {
    // The window may only just be looking whether this runs.
    let name = if demo { "watch-demo" } else { "watch" };
    let _only = (0..5).find_map(|_| only(name).or_else(|| {
        std::thread::sleep(Duration::from_millis(100));
        None
    })).ok_or("it already runs in the background")?;
    if !demo && !Settings::load().background {
        return Err("the background part is turned off in the app's settings".into());
    }
    let (line, said, mut ear) = Line::new().map_err(|e| e.to_string())?;
    on_signals(line.clone());
    if on_files(line.clone()).is_none() {
        eprintln!("g502: changes made in the app are only seen after a restart");
    }
    let front = line.clone();
    // After a logout it would be deaf, and in the way of the next login's.
    worker::fronts(true, move |class| front.send(class.map_or(Said::Quit, Said::Front)));
    let mut w = Watch {
        state: State::load(),
        brain: Brain::new(Doc::plain(), 0),
        popup: popups(),
        icon: tray::Icon::new(line.clone()),
        screen: None,
        music: None,
        colour: None,
        loud: 0.0,
        line,
    };
    if demo {
        w.run(|| Mouse::over(fake::plug(fake::memory()).0, WATCH), &said, &mut ear, true);
    } else {
        w.run(|| Mouse::open(WATCH), &said, &mut ear, false);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Game;

    fn brain() -> (Brain, Instant) {
        (Brain::new(Doc::sample(), 0), Instant::now())
    }
    fn front(b: &mut Brain, class: &str, t: &mut Instant) -> Option<usize> {
        b.focus(class.into(), *t);
        *t += QUIET;
        let to = b.tick(*t).0;
        to.into_iter().for_each(|s| b.chose(s, *t));
        to
    }

    #[test]
    fn focus_storm_switches_once() {
        let (mut b, t) = brain();
        for i in 0..20 {
            b.focus(["wuwa", "kitty", "minecraft"][i % 3].into(), t + Duration::from_millis(i as u64 * 20));
            assert_eq!(b.tick(t + Duration::from_millis(i as u64 * 20 + 10)).0, None);
        }
        assert_eq!(b.rest(t + Duration::from_millis(400)), Some(Duration::from_millis(130)));
        assert_eq!(b.tick(t + Duration::from_millis(530)).0, None, "kitty came last");
        b.focus("wuwa".into(), t);
        assert_eq!((b.tick(t + QUIET).0, b.tick(t + QUIET * 9).0), (Some(1), None));
    }

    #[test]
    fn leaving_a_game_goes_home() {
        let (mut b, mut t) = brain();
        assert_eq!(front(&mut b, "wuwa", &mut t), Some(1));
        assert_eq!(front(&mut b, "minecraft", &mut t), Some(2), "straight into another game");
        assert_eq!(front(&mut b, "", &mut t), None, "a menu over the game");
        assert_eq!(front(&mut b, "g502", &mut t), None, "the app's window leaves the game's profile there to be changed");
        assert_eq!(front(&mut b, "kitty", &mut t), Some(0));
        assert_eq!(front(&mut b, "firefox", &mut t), None);
    }

    #[test]
    fn a_profile_chosen_by_hand_stays() {
        let (mut b, mut t) = brain();
        front(&mut b, "wuwa", &mut t);
        b.moved(1, t);
        assert_eq!(b.slot, 1, "the mouse only repeats what it was told");
        b.moved(2, t);
        assert_eq!(front(&mut b, "kitty", &mut t), None);
        assert_eq!(b.slot, 2);
    }

    #[test]
    fn a_game_whose_profile_is_gone_and_a_pause_switch_nothing() {
        let (mut b, mut t) = brain();
        b.doc.games.push(Game { name: "Old".into(), class: "old".into(), slot: 4 });
        assert_eq!(front(&mut b, "old", &mut t), None);
        b.paused = true;
        assert_eq!(front(&mut b, "wuwa", &mut t), None);
        b.paused = false;
        assert_eq!(b.wanted(), Some(1), "what was missed is made up for");
        b.doc.by_game = false;
        assert_eq!(b.wanted(), None);
    }

    #[test]
    fn a_command_runs_once_per_press_on_its_own_layer() {
        let (mut b, _) = brain();
        assert!(!b.has_commands());
        let run = |s: &str| Act::Run(s.into(), s.into());
        (b.doc.profiles[0].binds[0][5], b.doc.profiles[0].binds[1][5]) = (run("a"), run("b"));
        b.doc.profiles[0].binds[0][6] = Act::Code(G_SHIFT);
        assert!(b.has_commands());
        let (five, shift) = (1 << 5, 1 << 6);
        assert_eq!(b.buttons(five), ["a"]);
        assert!(b.buttons(five | 1).is_empty(), "still held while another goes down");
        assert!(b.buttons(0).is_empty());
        assert!(b.buttons(shift).is_empty());
        assert_eq!(b.buttons(shift | five), ["b"]);
        b.buttons(0);
        b.slot = 1;
        assert!(b.buttons(five).is_empty(), "another profile");
        b.buttons(0);
        (b.slot, b.paused) = (0, true);
        assert!(b.buttons(five).is_empty());
        b.paused = false;
        assert!(b.buttons(five).is_empty(), "held since before");
    }

    #[test]
    fn quick_changes_show_one_popup() {
        let (mut b, t) = brain();
        for (i, dpi) in [800, 1200, 1600].into_iter().enumerate() {
            b.stepped(dpi, t + Duration::from_millis(i as u64 * 60));
        }
        assert_eq!(b.tick(t + Duration::from_millis(200)).1, None);
        assert_eq!(b.tick(t + Duration::from_millis(270)).1.as_deref(), Some("DPI 1600"));
        assert_eq!(b.tick(t + Duration::from_secs(9)).1, None);
        b.moved(1, t);
        b.stepped(3200, t);
        assert_eq!(b.tick(t + QUIET).1.as_deref(), Some("WuWa"), "the profile's own level isn't news");
        let mut t = t;
        front(&mut b, "g502", &mut t);
        b.stepped(800, t);
        assert_eq!(b.tick(t + QUIET).1, None, "the window shows it already");
    }

    #[test]
    fn a_second_one_refuses_to_start() {
        let name = format!("test-{}", std::process::id());
        let first = only(&name);
        assert!(first.is_some() && only(&name).is_none());
        assert_eq!(std::fs::read_to_string(place(&name)).unwrap(), std::process::id().to_string());
        drop(first);
        assert!(only(&name).is_some());
        let _ = std::fs::remove_file(place(&name));
    }

    /// The whole loop with a make-believe mouse: games, commands and lights, and everything put back at the end.
    #[test]
    fn the_loop_serves_the_mouse_and_leaves_it_as_it_was() {
        let mark = std::env::temp_dir().join(format!("g502-ran-{}", std::process::id()));
        let mut doc = Doc::sample();
        doc.profiles[1].binds[0][5] = Act::Run("Mark".into(), format!("echo x >> '{}'", mark.display()));
        doc.profiles[1].light[0].fx = Fx::Screen;
        let (line, said, mut ear) = Line::new().unwrap();
        let (io, fake) = fake::plug(fake::memory().with(&doc).unwrap());
        let (popup, words) = mpsc::channel();
        let mut w = Watch { line: line.clone(), state: State::of(&doc), brain: Brain::new(Doc::plain(), 0), popup, icon: None, screen: None, music: None, colour: None, loud: 0.0 };
        let mut io = Some(io);
        let t = std::thread::spawn(move || w.run(|| Mouse::over(io.take().ok_or(Fail::NotFound)?, WATCH), &said, &mut ear, true));
        let until = |what: &str, ok: &dyn Fn(&fake::Fake) -> bool| {
            let end = Instant::now() + Duration::from_secs(3);
            while !ok(&fake.lock().unwrap()) {
                assert!(Instant::now() < end, "{what}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        line.send(Said::Front("wuwa".into()));
        until("the game's profile", &|f| f.slot == 1 && f.spying);
        assert_eq!(words.recv_timeout(Duration::from_secs(1)).unwrap(), "WuWa");
        line.send(Said::Screen([9, 8, 7]));
        until("the screen's colour", &|f| f.lights[0][..4] == [1, 9, 8, 7]);
        // Button 6 goes down, told before the answer to whatever is asked next.
        fake.lock().unwrap().says = Some(std::array::from_fn(|i| *[0x11, 0xff, 13, 0, 0, 1 << 5].get(i).unwrap_or(&0)));
        line.send(Said::Screen([1, 2, 3]));
        let end = Instant::now() + Duration::from_secs(3);
        while !mark.exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(mark.exists(), "the command ran");
        let _ = std::fs::remove_file(&mark);
        line.send(Said::Quit);
        t.join().unwrap();
        let f = fake.lock().unwrap();
        assert!(!f.spying && f.wrote.is_empty());
        assert_eq!(f.lights, f.memory.lights(1));
    }

    #[test]
    fn the_unit_file_survives_strange_folders() {
        assert!(unit("/home/a b/100%/g502").contains("ExecStart=\"/home/a b/100%%/g502\" --watch\n"));
    }
}
