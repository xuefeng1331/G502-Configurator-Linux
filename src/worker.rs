//! The one thread that talks to the mouse. The window sends it orders and hears what became of them.

use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};

use iced::futures::Stream;
use iced::futures::channel::mpsc as news;

use crate::memory::{LightBytes, Memory, SECTORS, SIZE, sealed};
use crate::mouse::{Fail, Mouse, WINDOW, fake, wait};

#[derive(Debug, Clone)]
pub enum Order {
    Save(Arc<Memory>),
    /// Shown at once, not stored.
    Light([LightBytes; 2]),
    Select(usize),
    /// Uses this DPI level, by its place in the profile.
    Level(usize),
    /// Puts back what was on the mouse before this app first wrote to it.
    Restore,
}

#[derive(Debug, Clone)]
pub enum News {
    Ready(Orders),
    Locked,
    Gone,
    /// It was found, and so much of it is read: 1 for finding it and 1 for each sector.
    Read(usize),
    Found { memory: Arc<Memory>, slot: usize, level: usize, firmware: String, backup: bool },
    /// The mouse changed its profile by itself, and uses this DPI level there.
    Slot(usize, usize),
    /// The mouse changed its DPI level by itself.
    Level(usize),
    Saved(Arc<Memory>),
    Failed(String),
    /// The window with this class is in front now.
    Front(String),
}

/// All of it: finding the mouse, its sixteen sectors, and the five the factory filled.
pub const WHOLE: usize = 1 + SECTORS + 5;

/// Where orders go. The other end wakes up for each.
#[derive(Debug, Clone)]
pub struct Line<T> {
    line: mpsc::Sender<T>,
    bell: Arc<UnixStream>,
}
pub type Orders = Line<Order>;

impl<T> Line<T> {
    pub fn new() -> std::io::Result<(Line<T>, mpsc::Receiver<T>, UnixStream)> {
        let (line, orders) = mpsc::channel();
        let (bell, ear) = UnixStream::pair()?;
        for s in [&bell, &ear] {
            s.set_nonblocking(true)?;
        }
        Ok((Line { line, bell: Arc::new(bell) }, orders, ear))
    }
    /// False once nobody listens any more.
    pub fn send(&self, o: T) -> bool {
        let heard = self.line.send(o).is_ok();
        let _ = (&*self.bell).write(&[1]);
        heard
    }
}

/// Quiets the bell. False once the other end is gone.
pub fn heard(ear: &mut UnixStream) -> bool {
    let mut b = [0; 64];
    loop {
        match ear.read(&mut b) {
            Ok(0) => return false,
            Ok(_) => {}
            Err(_) => return true,
        }
    }
}

pub fn backup_file() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("g502/original-memory.bin"))
}

/// Keeps what's on the mouse before the first change. A backup that exists is never touched.
pub fn back_up(file: &Path, m: &Memory) -> Result<(), String> {
    if file.exists() {
        return Ok(());
    }
    let new = file.with_extension("new");
    let write = || {
        std::fs::create_dir_all(file.parent().unwrap_or(file))?;
        let mut f = std::fs::File::create(&new)?;
        f.write_all(&m.sectors.concat())?;
        f.sync_all()?;
        std::fs::rename(&new, file)
    };
    write().map_err(|e: std::io::Error| format!("the backup can't be written: {e}"))
}

fn backup(file: &Path, now: &Memory) -> Result<Memory, String> {
    let all = std::fs::read(file).map_err(|e| format!("the backup can't be read: {e}"))?;
    if all.len() != SECTORS * SIZE {
        return Err("the backup is damaged".into());
    }
    let old = all.chunks(SIZE).map(|c| std::array::from_fn(|i| c[i]));
    // A macro sector without a checksum was never used, so there's nothing in it to put back.
    let sectors = old.enumerate().map(|(n, s)| if n > 5 && !sealed(&s) { now.sectors[n] } else { s }).collect();
    Ok(Memory { sectors, factory: now.factory.clone() })
}

struct Worker<T> {
    tell: T,
    orders: mpsc::Receiver<Order>,
    ear: UnixStream,
    file: PathBuf,
}

impl<T: FnMut(News) -> bool> Worker<T> {
    /// Finds the mouse, serves it until it's gone, and starts over. Ends when the window is.
    fn run(mut self, mut open: impl FnMut() -> Result<Mouse, Fail>) {
        let mut told = None;
        loop {
            let why = match open() {
                Ok(m) => {
                    told = None;
                    match self.serve(m) {
                        Ok(()) => return,
                        Err(e) => e,
                    }
                }
                Err(e) => e,
            };
            // Each second it looks again, and says only what's new.
            let news = if why == Fail::Locked { News::Locked } else { News::Gone };
            let kind = std::mem::discriminant(&news);
            if told != Some(kind) && !(self.tell)(news) {
                return;
            }
            told = Some(kind);
            wait([self.ear.as_raw_fd(), -1], 1000);
            // Orders for a mouse that isn't there are void: the window sends its changes again.
            if !heard(&mut self.ear) {
                return;
            }
            while self.orders.try_recv().is_ok() {}
        }
    }

    fn found(&mut self, m: &mut Mouse) -> Result<Memory, Fail> {
        (self.tell)(News::Read(1));
        let now = m.memory(|n| {
            (self.tell)(News::Read(n + 1));
        })?;
        let news = News::Found { memory: Arc::new(now.clone()), slot: m.slot()?, level: m.level()?, firmware: m.firmware.clone(), backup: self.file.exists() };
        (self.tell)(news);
        Ok(now)
    }

    fn serve(&mut self, mut m: Mouse) -> Result<(), Fail> {
        let mut now = self.found(&mut m)?;
        loop {
            // What the mouse said during the last answers is news already.
            let [_, bell] = wait([m.fd(), self.ear.as_raw_fd()], if m.moved || m.stepped { 0 } else { -1 });
            m.listen()?;
            if bell && !heard(&mut self.ear) {
                return Ok(());
            }
            let mut chosen = None;
            let all: Vec<Order> = self.orders.try_iter().collect();
            for (i, o) in all.iter().enumerate() {
                match o {
                    // Only the last of a row of colours is worth showing.
                    Order::Light(_) if matches!(all.get(i + 1), Some(Order::Light(_))) => {}
                    Order::Light(both) => {
                        if m.light(*both) == Err(Fail::Gone) {
                            return Err(Fail::Gone);
                        }
                    }
                    Order::Select(s) => match m.select(*s) {
                        Err(Fail::Gone) => return Err(Fail::Gone),
                        r => chosen = r.is_ok().then_some(*s),
                    },
                    Order::Level(n) => {
                        if m.step(*n) == Err(Fail::Gone) {
                            return Err(Fail::Gone);
                        }
                    }
                    Order::Save(to) => self.save(&mut m, &mut now, |_| Ok((**to).clone()))?,
                    Order::Restore => {
                        let file = self.file.clone();
                        self.save(&mut m, &mut now, |now| backup(&file, now))?;
                        now = self.found(&mut m)?;
                    }
                }
            }
            if std::mem::take(&mut m.moved) {
                let slot = m.slot()?;
                if chosen != Some(slot) {
                    (self.tell)(News::Slot(slot, m.level()?));
                }
            }
            if std::mem::take(&mut m.stepped) {
                (self.tell)(News::Level(m.level()?));
            }
        }
    }

    fn save(&mut self, m: &mut Mouse, now: &mut Memory, to: impl Fn(&Memory) -> Result<Memory, String>) -> Result<(), Fail> {
        let done = back_up(&self.file, now).and_then(|()| to(now)).and_then(|to| match m.save(now, &to) {
            Ok(()) => Ok(Ok(to)),
            Err(e @ (Fail::Gone | Fail::Changed)) => Ok(Err(e)),
            Err(e) => Err(e.to_string()),
        });
        let news = match done {
            Ok(Ok(to)) => News::Saved(Arc::new(to)),
            Ok(Err(Fail::Changed)) => {
                (self.tell)(News::Failed("Another program changed the mouse, so it was read again".into()));
                *now = self.found(m)?;
                return Ok(());
            }
            Ok(Err(e)) => return Err(e),
            Err(why) => News::Failed(format!("Not saved: {why}")),
        };
        (self.tell)(news);
        // Choosing the profile again made the mouse announce it; that's no news.
        m.listen()?;
        m.moved = false;
        Ok(())
    }
}

fn start(file: Option<PathBuf>, open: impl FnMut() -> Result<Mouse, Fail> + Send + 'static) -> impl Stream<Item = News> {
    let (tx, rx) = news::unbounded();
    match (Orders::new(), file) {
        (Ok((ours, orders, ear)), Some(file)) => {
            let _ = tx.unbounded_send(News::Ready(ours));
            std::thread::spawn(move || Worker { tell: move |n| tx.unbounded_send(n).is_ok(), orders, ear, file }.run(open));
        }
        _ => drop(tx.unbounded_send(News::Failed("There is no home folder for the backup".into()))),
    }
    rx
}

pub fn real() -> impl Stream<Item = News> {
    start(backup_file(), || Mouse::open(WINDOW))
}

/// The same with a make-believe mouse.
pub fn demo() -> impl Stream<Item = News> {
    start(Some(std::env::temp_dir().join(format!("g502-demo-{}.bin", std::process::id()))), move || {
        Mouse::over(fake::plug(fake::memory()).0, WINDOW)
    })
}

/// Tells the class of each window that comes to the front, on Hyprland, and of the one that's there already if wanted. None once the desktop has ended.
pub fn fronts(first: bool, mut tell: impl FnMut(Option<String>) -> bool + Send + 'static) {
    let path = std::env::var("XDG_RUNTIME_DIR").and_then(|run| Ok(format!("{run}/hypr/{}/.socket2.sock", std::env::var("HYPRLAND_INSTANCE_SIGNATURE")?)));
    if let Some(s) = path.ok().and_then(|p| UnixStream::connect(p).ok()) {
        std::thread::spawn(move || {
            use std::io::BufRead;
            if first
                && let Ok(o) = std::process::Command::new("hyprctl").args(["activewindow", "-j"]).output()
                && let Ok(w) = serde_json::from_slice::<serde_json::Value>(&o.stdout)
                && !tell(Some(w["class"].as_str().unwrap_or_default().into()))
            {
                return;
            }
            for line in std::io::BufReader::new(s).lines().map_while(Result::ok) {
                let Some(class) = line.strip_prefix("activewindow>>").and_then(|w| w.split(',').next()) else { continue };
                if !tell(Some(class.into())) {
                    return;
                }
            }
            tell(None);
        });
    }
}
pub fn front() -> impl Stream<Item = News> {
    let (tx, rx) = news::unbounded();
    fronts(false, move |class| class.is_some_and(|c| tx.unbounded_send(News::Front(c)).is_ok()));
    rx
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::memory::original;
    use crate::model::Doc;

    struct Desk {
        orders: Orders,
        news: mpsc::Receiver<News>,
        fake: Arc<std::sync::Mutex<fake::Fake>>,
        file: PathBuf,
    }

    fn desk(name: &str) -> Desk {
        let file = std::env::temp_dir().join(format!("g502-test-{}-{name}/backup.bin", std::process::id()));
        let _ = std::fs::remove_dir_all(file.parent().unwrap());
        let (orders, line, ear) = Orders::new().unwrap();
        let (tx, news) = mpsc::channel();
        let (io, fake) = fake::plug(original());
        let mut io = Some(io);
        let w = Worker { tell: move |n| tx.send(n).is_ok(), orders: line, ear, file: file.clone() };
        std::thread::spawn(move || w.run(|| Mouse::over(io.take().ok_or(Fail::NotFound)?, WINDOW)));
        Desk { orders, news, fake, file }
    }

    impl Desk {
        /// The next news that isn't about how far the reading is.
        fn next(&self) -> News {
            loop {
                let n = self.news.recv_timeout(Duration::from_secs(3)).expect("no news");
                if !matches!(n, News::Read(_)) {
                    return n;
                }
            }
        }
    }

    impl Drop for Desk {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.file.parent().unwrap());
        }
    }

    #[test]
    fn reading_tells_how_far_it_is() {
        let d = desk("read");
        let steps: Vec<usize> = std::iter::from_fn(|| if let News::Read(n) = d.news.recv_timeout(Duration::from_secs(3)).unwrap() { Some(n) } else { None }).collect();
        assert_eq!(steps, (1..=WHOLE).collect::<Vec<_>>());
    }

    #[test]
    fn backs_up_then_saves_then_puts_back() {
        let d = desk("save");
        let News::Found { memory, slot: 0, .. } = d.next() else { panic!() };
        assert!(!d.file.exists(), "looking changes nothing");
        let to = Arc::new(memory.with(&Doc::sample()).unwrap());
        d.orders.send(Order::Save(to.clone()));
        assert!(matches!(d.next(), News::Saved(m) if m == to));
        assert_eq!(std::fs::read(&d.file).unwrap(), original().sectors.concat());
        let mut more = Doc::sample();
        more.profiles[0].rate = 125;
        d.orders.send(Order::Save(Arc::new(to.with(&more).unwrap())));
        assert!(matches!(d.next(), News::Saved(_)));
        assert_eq!(std::fs::read(&d.file).unwrap(), original().sectors.concat(), "the first backup stays");
        d.orders.send(Order::Restore);
        assert!(matches!(d.next(), News::Saved(_)));
        assert!(matches!(d.next(), News::Found { memory, .. } if memory.sectors[..6] == original().sectors[..6]));
        assert!(d.fake.lock().unwrap().memory.sectors[..6] == original().sectors[..6]);
    }

    #[test]
    fn without_a_backup_nothing_is_written() {
        let d = desk("nobackup");
        let News::Found { memory, .. } = d.next() else { panic!() };
        std::fs::write(d.file.parent().unwrap(), "in the way").unwrap();
        d.orders.send(Order::Save(Arc::new(memory.with(&Doc::sample()).unwrap())));
        assert!(matches!(d.next(), News::Failed(why) if why.contains("backup")));
        assert!(d.fake.lock().unwrap().wrote.is_empty());
        std::fs::remove_file(d.file.parent().unwrap()).unwrap();
    }

    #[test]
    fn another_programs_change_is_read_again() {
        let d = desk("changed");
        let News::Found { memory, .. } = d.next() else { panic!() };
        d.fake.lock().unwrap().memory.sectors[1][0] = 2;
        d.orders.send(Order::Save(Arc::new(memory.with(&Doc::sample()).unwrap())));
        assert!(matches!(d.next(), News::Failed(why) if why.contains("Another program")));
        assert!(matches!(d.next(), News::Found { memory, .. } if memory.sectors[1][0] == 2));
    }

    #[test]
    fn the_dpi_level_goes_both_ways() {
        let d = desk("level");
        assert!(matches!(d.next(), News::Found { level: 0, .. }));
        d.orders.send(Order::Level(1));
        // Its own DPI button: it says so, whatever else is going on.
        d.orders.send(Order::Level(4));
        d.fake.lock().unwrap().says = Some(std::array::from_fn(|i| *[0x11, 0xff, 12, 0x10, 1].get(i).unwrap_or(&0)));
        d.orders.send(Order::Level(1));
        assert!(matches!(d.next(), News::Level(1)), "an unused place is refused");
        assert_eq!(d.fake.lock().unwrap().level, 1);
        assert!(d.news.recv_timeout(Duration::from_millis(100)).is_err());
    }

    #[test]
    fn a_pulled_plug_is_told_once() {
        let d = desk("plug");
        d.next();
        d.fake.lock().unwrap().life = Some(0);
        d.orders.send(Order::Select(0));
        assert!(matches!(d.next(), News::Gone));
        assert!(d.news.recv_timeout(Duration::from_millis(1500)).is_err(), "and not every second");
    }
}
