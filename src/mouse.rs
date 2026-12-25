//! Talks to the mouse over its own USB interface (HID++ 2.0). Each question is 20 bytes, and so is each answer.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use crate::memory::{LightBytes, Memory, SECTORS, SIZE, Sector};

/// Marks our questions, so answers meant for other programs aren't taken for ours. The window and the background part each have their own.
pub const WINDOW: u8 = 0x0a;
pub const WATCH: u8 = 0x0c;
const LONG: u8 = 0x11;
const WIRED: u8 = 0xff;
const FIRMWARE: u16 = 0x0003;
const LIGHTS: u16 = 0x8070;
const PROFILES: u16 = 0x8100;
const SPY: u16 = 0x8110;

#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    NotFound,
    /// Linux doesn't let this user open it.
    Locked,
    Gone,
    Silent,
    Refused(u8),
    /// What was read back isn't what was written.
    Damaged,
    /// Its memory isn't what this app last saw.
    Changed,
}

impl std::fmt::Display for Fail {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Fail::NotFound | Fail::Gone => f.write_str("the mouse was unplugged"),
            Fail::Locked => f.write_str("Linux doesn't let this app use the mouse"),
            Fail::Silent => f.write_str("the mouse didn't answer"),
            Fail::Refused(n) => write!(f, "the mouse refused (error {n})"),
            Fail::Damaged => f.write_str("the mouse stored something else"),
            Fail::Changed => f.write_str("another program changed the mouse"),
        }
    }
}

/// While it's there, the app's other half doesn't change the mouse.
struct Alone(RawFd);

impl Drop for Alone {
    fn drop(&mut self) {
        // SAFETY: only lets go of a lock.
        unsafe { libc::flock(self.0, libc::LOCK_UN) };
    }
}

pub struct Mouse {
    io: File,
    ours: u8,
    lights: u8,
    profiles: u8,
    /// Where it tells which buttons are down. 0 if it doesn't.
    spy: u8,
    pub firmware: String,
    /// The mouse said its profile changed.
    pub moved: bool,
    /// The mouse said its DPI level changed.
    pub stepped: bool,
    /// The buttons that were down each time one changed, a bit for each. Only while spying.
    pub presses: Vec<u16>,
}

/// The mouse's control interface among everything that's plugged in.
fn find() -> Option<std::path::PathBuf> {
    std::fs::read_dir("/sys/class/hidraw").ok()?.flatten().find_map(|e| {
        let device = e.path().join("device");
        let ours = std::fs::read_to_string(device.join("uevent")).ok()?.contains("0000046D:0000C08B");
        let vendor = std::fs::read(device.join("report_descriptor")).ok()?.windows(3).any(|w| w == [6, 0, 0xff]);
        (ours && vendor).then(|| std::path::Path::new("/dev").join(e.file_name()))
    })
}

/// Waits until one of these has something to read. True for each that has, or that's gone.
pub fn wait(fds: [RawFd; 2], ms: i32) -> [bool; 2] {
    let mut p = fds.map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
    // SAFETY: `p` is two valid pollfds that outlive the call. A negative fd is skipped.
    unsafe { libc::poll(p.as_mut_ptr(), 2, ms) };
    p.map(|p| p.revents != 0)
}

impl Mouse {
    pub fn open(ours: u8) -> Result<Mouse, Fail> {
        let path = find().ok_or(Fail::NotFound)?;
        let io = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path);
        Mouse::over(io.map_err(|e| if e.kind() == ErrorKind::PermissionDenied { Fail::Locked } else { Fail::NotFound })?, ours)
    }

    pub fn over(io: File, ours: u8) -> Result<Mouse, Fail> {
        let mut m = Mouse { io, ours, lights: 0, profiles: 0, spy: 0, firmware: String::new(), moved: false, stepped: false, presses: Vec::new() };
        let _alone = m.alone();
        let mut feature = |code: u16| {
            let i = m.ask(0, 0, &code.to_be_bytes())?[0];
            if i == 0 { Err(Fail::Refused(9)) } else { Ok(i) }
        };
        let firmware = feature(FIRMWARE)?;
        let (lights, profiles, spy) = (feature(LIGHTS)?, feature(PROFILES)?, feature(SPY));
        (m.lights, m.profiles, m.spy) = (lights, profiles, spy.unwrap_or(0));
        let f = m.ask(firmware, 1, &[0])?;
        m.firmware = format!("{}{:02x}.{:02x}.{}", String::from_utf8_lossy(&f[1..4]).trim(), f[4], f[5], format!("{:02x}{:02x}", f[6], f[7]).trim_start_matches('0'));
        // Its own profiles only work in its own mode; another program may have left the other one on.
        if m.ask(m.profiles, 2, &[])?[0] != 1 {
            m.ask(m.profiles, 1, &[1])?;
        }
        Ok(m)
    }

    pub fn fd(&self) -> RawFd {
        self.io.as_raw_fd()
    }

    /// One waiting message, if there is one.
    fn next(&mut self) -> Result<Option<[u8; 20]>, Fail> {
        let mut r = [0; 64];
        match self.io.read(&mut r) {
            Ok(0) => Err(Fail::Gone),
            Ok(_) => {
                let says = |event: u8| r[1] == WIRED && r[2] == self.profiles && r[3] == event << 4;
                (self.moved, self.stepped) = (self.moved | says(0), self.stepped | says(1));
                if r[1] == WIRED && self.spy > 0 && r[2] == self.spy && r[3] == 0 {
                    self.presses.push(u16::from_be_bytes([r[4], r[5]]));
                }
                Ok(Some(std::array::from_fn(|i| r[i])))
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => Ok(None),
            Err(e) if e.kind() == ErrorKind::Interrupted => Ok(None),
            Err(_) => Err(Fail::Gone),
        }
    }

    /// Takes in what the mouse says by itself.
    pub fn listen(&mut self) -> Result<(), Fail> {
        while self.next()?.is_some() {}
        Ok(())
    }

    fn ask(&mut self, feature: u8, function: u8, with: &[u8]) -> Result<[u8; 16], Fail> {
        let mut q = [0; 20];
        q[..4].copy_from_slice(&[LONG, WIRED, feature, function << 4 | self.ours]);
        q[4..4 + with.len()].copy_from_slice(with);
        self.io.write_all(&q).map_err(|_| Fail::Gone)?;
        let end = Instant::now() + Duration::from_secs(1);
        loop {
            while let Some(r) = self.next()? {
                if r[1] == WIRED && r[2..4] == q[2..4] {
                    return Ok(std::array::from_fn(|i| r[i + 4]));
                }
                if r[1] == WIRED && matches!(r[2], 0xff | 0x8f) && r[3..5] == q[2..4] {
                    return Err(Fail::Refused(r[5]));
                }
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Fail::Silent);
            }
            wait([self.fd(), -1], left.as_millis() as i32 + 1);
        }
    }

    pub fn sector(&mut self, n: usize) -> Result<Sector, Fail> {
        let mut s = [0; SIZE];
        for at in (0..SIZE).step_by(16) {
            let [a, b] = (n as u16).to_be_bytes();
            s[at..at + 16].copy_from_slice(&self.ask(self.profiles, 5, &[a, b, 0, at as u8])?);
        }
        Ok(s)
    }

    /// Reads everything, and says after each sector how many it has.
    pub fn memory(&mut self, mut read: impl FnMut(usize)) -> Result<Memory, Fail> {
        let mut all = Vec::with_capacity(SECTORS + 5);
        for n in (0..SECTORS).chain(0x101..=0x105) {
            all.push(self.sector(n)?);
            read(all.len());
        }
        let factory = all.split_off(SECTORS);
        Ok(Memory { sectors: all, factory })
    }
    /// Reads the profiles again, and leaves the rest as it was.
    pub fn profiles(&mut self, m: &mut Memory) -> Result<(), Fail> {
        let _alone = self.alone();
        for (n, s) in m.sectors.iter_mut().enumerate().take(6) {
            *s = self.sector(n)?;
        }
        Ok(())
    }

    fn alone(&self) -> Alone {
        // SAFETY: the descriptor is ours and open. Where locking isn't possible there's no other half either.
        unsafe { libc::flock(self.fd(), libc::LOCK_EX) };
        Alone(self.fd())
    }

    fn write(&mut self, n: usize, s: &Sector) -> Result<(), Fail> {
        self.ask(self.profiles, 6, &[0, n as u8, 0, 0, 1, 0])?;
        for part in s.chunks(16) {
            self.ask(self.profiles, 7, part)?;
        }
        self.ask(self.profiles, 8, &[])?;
        if self.sector(n)? == *s { Ok(()) } else { Err(Fail::Damaged) }
    }

    /// Writes the sectors that differ, macros first and the list of profiles last. `now` follows what's on the mouse.
    pub fn save(&mut self, now: &mut Memory, to: &Memory) -> Result<(), Fail> {
        let _alone = self.alone();
        let mut wrote = false;
        for n in (6..SECTORS).chain(1..6).chain([0]) {
            if now.sectors[n] == to.sectors[n] {
                continue;
            }
            if self.sector(n)? != now.sectors[n] {
                return Err(Fail::Changed);
            }
            let done = self.write(n, &to.sectors[n]);
            now.sectors[n] = if done.is_ok() { to.sectors[n] } else { self.sector(n)? };
            done?;
            wrote = true;
        }
        if wrote {
            // Choosing the profile again makes the mouse use what was written.
            let slot = self.slot()?;
            self.pick(if to.on(slot) { slot } else { (0..5).find(|&s| to.on(s)).unwrap_or(0) })?;
        }
        Ok(())
    }

    /// The profile in use, from 0.
    pub fn slot(&mut self) -> Result<usize, Fail> {
        Ok((self.ask(self.profiles, 4, &[])?[1] as usize).clamp(1, 5) - 1)
    }
    pub fn select(&mut self, slot: usize) -> Result<(), Fail> {
        let _alone = self.alone();
        self.pick(slot)
    }
    fn pick(&mut self, slot: usize) -> Result<(), Fail> {
        self.ask(self.profiles, 3, &[0, slot as u8 + 1]).map(drop)
    }

    /// The DPI level in use, by its place in the profile.
    pub fn level(&mut self) -> Result<usize, Fail> {
        Ok(self.ask(self.profiles, 11, &[])?[0] as usize)
    }
    pub fn step(&mut self, level: usize) -> Result<(), Fail> {
        let _alone = self.alone();
        self.ask(self.profiles, 12, &[level as u8]).map(drop)
    }

    /// Shows lights at once without storing them. The logo's, then the DPI lights'.
    pub fn light(&mut self, both: [LightBytes; 2]) -> Result<(), Fail> {
        (0..2).try_for_each(|z| self.lamp(z, &both[z]))
    }
    pub fn lamp(&mut self, z: usize, l: &LightBytes) -> Result<(), Fail> {
        // Live effects are named by their place in the mouse's list, and the zones come the other way round.
        let effect = [0, 1, 3, 10].iter().position(|&e| e == l[0]).map_or(0, |p| [0, 1, 3, 2][p]);
        let mut q = [0; 13];
        (q[0], q[1]) = (1 - z as u8, effect);
        q[2..12].copy_from_slice(&l[1..]);
        let _alone = self.alone();
        self.ask(self.lights, 3, &q).map(drop)
    }

    /// Has it tell which buttons are down, or stop that.
    pub fn spy(&mut self, on: bool) -> Result<(), Fail> {
        if self.spy == 0 {
            return Err(Fail::Refused(9));
        }
        self.ask(self.spy, if on { 1 } else { 2 }, &[]).map(drop)
    }
}

/// A mouse made of nothing, for `--demo` and the tests. It answers on the other end of a socket.
pub mod fake {
    use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd};
    use std::sync::{Arc, Mutex};

    use super::*;

    pub struct Fake {
        pub memory: Memory,
        pub slot: usize,
        pub level: usize,
        /// Something it says by itself, before its next answer.
        pub says: Option<[u8; 20]>,
        pub lights: [LightBytes; 2],
        pub spying: bool,
        /// Which sectors were written, in order.
        pub wrote: Vec<usize>,
        /// Loses this data packet, counted from now.
        pub drop: Option<usize>,
        /// Pulls its own plug after so many questions.
        pub life: Option<usize>,
        open: Option<(usize, Vec<u8>)>,
    }

    pub fn plug(memory: Memory) -> (File, Arc<Mutex<Fake>>) {
        let mut ends = [0; 2];
        // SAFETY: `ends` has room for the two descriptors, and each gets exactly one owner.
        let [ours, its] = unsafe {
            assert_eq!(libc::socketpair(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0, ends.as_mut_ptr()), 0, "no socket");
            libc::fcntl(ends[0], libc::F_SETFL, libc::O_NONBLOCK);
            ends.map(|fd| File::from_raw_fd(OwnedFd::from_raw_fd(fd).into_raw_fd()))
        };
        let lights = memory.lights(0);
        let fake = Arc::new(Mutex::new(Fake { memory, slot: 0, level: 0, says: None, lights, spying: false, wrote: Vec::new(), drop: None, life: None, open: None }));
        let shared = fake.clone();
        std::thread::spawn(move || {
            let mut its = its;
            let mut q = [0; 20];
            while matches!(its.read(&mut q), Ok(20)) {
                let Ok(mut f) = shared.lock() else { return };
                if let Some(n) = &mut f.life {
                    if *n == 0 {
                        return;
                    }
                    *n -= 1;
                }
                let a = f.answer(&q);
                let says = f.says.take();
                drop(f);
                if says.is_some_and(|s| its.write_all(&s).is_err()) {
                    return;
                }
                let mut r = [0; 20];
                r[..4].copy_from_slice(&q[..4]);
                match a {
                    Ok(a) => r[4..].copy_from_slice(&a),
                    Err(e) => r[2..6].copy_from_slice(&[0xff, q[2], q[3], e]),
                }
                // Before each answer, one meant for another program.
                let mut other = r;
                (other[3], other[4]) = (q[3] & 0xf0 | 8, 0x77);
                if its.write_all(&other).and_then(|()| its.write_all(&r)).is_err() {
                    return;
                }
            }
        });
        (ours, fake)
    }

    /// A mouse with the sample profiles on it.
    pub fn memory() -> Memory {
        let mut plain = [0xff; SIZE];
        plain[0] = 1;
        let mut m = Memory { sectors: vec![[0xff; SIZE]; SECTORS], factory: vec![plain; 5] };
        let doc = |profiles| crate::model::Doc { profiles, ..crate::model::Doc::plain() };
        if let Ok(made) = m.with(&doc((0..5).map(crate::model::Profile::plain).collect())) {
            m.factory = made.sectors[1..6].to_vec();
        }
        m.with(&crate::model::Doc::sample()).unwrap_or(m)
    }

    impl Fake {
        fn answer(&mut self, q: &[u8; 20]) -> Result<[u8; 16], u8> {
            let mut a = [0; 16];
            let p = &q[4..];
            let sector = (p[0] as usize) << 8 | p[1] as usize;
            match (q[2], q[3] >> 4) {
                (0, 0) => a[0] = [(FIRMWARE, 3), (LIGHTS, 2), (PROFILES, 12), (SPY, 13)].iter().find(|f| f.0.to_be_bytes() == p[..2]).map_or(0, |f| f.1),
                (3, 1) => a[..8].copy_from_slice(b"\0U1 \x27\x03\0\x10"),
                (2, 3) => {
                    let place = [0, 1, 0x0a, 3].get(p[1] as usize).ok_or(2)?;
                    let l = &mut self.lights[1 - p[0] as usize];
                    l[0] = *place;
                    l[1..].copy_from_slice(&p[2..12]);
                }
                (13, on @ (1 | 2)) => self.spying = on == 1,
                (12, 2) => a[0] = 1,
                (12, 3) => {
                    let slot = sector.wrapping_sub(1);
                    if slot >= 5 || !self.memory.on(slot) {
                        return Err(2);
                    }
                    (self.slot, self.level, self.lights) = (slot, 0, self.memory.lights(slot));
                }
                (12, 4) => a[1] = self.slot as u8 + 1,
                (12, 5) => {
                    let at = (p[2] as usize) << 8 | p[3] as usize;
                    let s = if sector > 0x100 { self.memory.factory.get(sector - 0x101) } else { self.memory.sectors.get(sector) };
                    a.copy_from_slice(s.and_then(|s| s.get(at..at + 16)).ok_or(3)?);
                }
                (12, 11) => a[0] = self.level as u8,
                (12, 12) => {
                    if self.memory.levels(self.slot).get(p[0] as usize).is_none_or(|&v| v == 0) {
                        return Err(2);
                    }
                    self.level = p[0] as usize;
                }
                (12, 6) if sector < SECTORS && p[2..6] == [0, 0, 1, 0] => self.open = Some((sector, Vec::new())),
                (12, 7) => {
                    let lost = self.drop == Some(0);
                    self.drop = self.drop.and_then(|n| n.checked_sub(1));
                    self.open.as_mut().ok_or(5)?.1.extend(if lost { &[0; 16] } else { p });
                }
                (12, 8) => {
                    let (n, bytes) = self.open.take().ok_or(5)?;
                    self.memory.sectors[n] = bytes.try_into().map_err(|_| 4)?;
                    self.wrote.push(n);
                }
                _ => return Err(7),
            }
            Ok(a)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::original;
    use crate::model::Doc;

    #[test]
    fn reads_everything_past_answers_meant_for_others() {
        let mut o = original();
        o.sectors[9][0] = 0x42;
        let mut m = Mouse::over(fake::plug(o.clone()).0, WINDOW).unwrap();
        assert_eq!((m.memory(|_| {}).unwrap() == o, m.slot(), m.firmware.as_str()), (true, Ok(0), "U127.03.10"));
        assert_eq!(m.select(3), Err(Fail::Refused(2)), "that one is off");
    }

    #[test]
    fn saves_only_what_changed_and_the_list_last() {
        let (io, fake) = fake::plug(original());
        let mut m = Mouse::over(io, WINDOW).unwrap();
        let mut now = original();
        let to = now.with(&Doc::sample()).unwrap();
        m.save(&mut now, &to).unwrap();
        assert!(now == to && fake.lock().unwrap().memory == to);
        assert_eq!(fake.lock().unwrap().wrote, [6, 1, 2, 3, 0]);
        m.save(&mut now, &to).unwrap();
        assert_eq!(fake.lock().unwrap().wrote.len(), 5);
    }

    #[test]
    fn a_bad_write_and_a_strange_memory_are_noticed() {
        let (io, fake) = fake::plug(original());
        let mut m = Mouse::over(io, WINDOW).unwrap();
        let mut now = original();
        let to = now.with(&Doc::sample()).unwrap();
        fake.lock().unwrap().drop = Some(3);
        assert_eq!(m.save(&mut now, &to), Err(Fail::Damaged));
        m.save(&mut now, &to).unwrap();
        assert_eq!(fake.lock().unwrap().memory, to, "the next try repairs it");
        fake.lock().unwrap().memory.sectors[1][0] = 8;
        assert_eq!(m.save(&mut now, &original()), Err(Fail::Changed));
        assert_eq!(fake.lock().unwrap().memory.sectors[1][0], 8, "and nothing is written over it");
    }

    #[test]
    fn live_lights_reach_the_right_place() {
        let (io, fake) = fake::plug(original());
        let mut m = Mouse::over(io, WINDOW).unwrap();
        let both = Doc::sample().profiles[1].light.map(|l| crate::memory::light_bytes(crate::model::Light { fx: crate::model::Fx::Breathe, ..l }));
        let both = [both[0], [3, 0, 0, 0, 0, 0, 9, 9, 50, 0, 0]];
        m.light(both).unwrap();
        assert_eq!(fake.lock().unwrap().lights, both);
        assert!(fake.lock().unwrap().wrote.is_empty());
    }

    #[test]
    fn a_pulled_plug_is_an_answer_too() {
        let (io, fake) = fake::plug(original());
        let mut m = Mouse::over(io, WINDOW).unwrap();
        fake.lock().unwrap().life = Some(5);
        assert_eq!(m.memory(|_| {}).unwrap_err(), Fail::Gone);
    }

    /// `cargo test real_mouse -- --ignored`: reads the mouse on this PC and changes nothing.
    #[test]
    #[ignore = "needs a G502 HERO"]
    fn real_mouse_reads() {
        let mut m = Mouse::open(WINDOW).unwrap();
        let t = Instant::now();
        let mem = m.memory(|_| {}).unwrap();
        println!("read in {:?}, firmware {}", t.elapsed(), m.firmware);
        println!("profile {:?} in use", m.slot());
        println!("{:#?}", mem.read(&[]).profiles);
        println!("like the saved original: {}", mem == original());
    }

    /// `cargo test real_mouse_steps -- --ignored`: uses each DPI level for a moment, and stores nothing.
    #[test]
    #[ignore = "needs a G502 HERO"]
    fn real_mouse_steps_through_its_levels() {
        let mut m = Mouse::open(WINDOW).unwrap();
        let (slot, was) = (m.slot().unwrap(), m.level().unwrap());
        let there: Vec<usize> = (0..5).filter(|&i| m.memory(|_| {}).unwrap().levels(slot)[i] > 0).collect();
        let used: Vec<_> = there.iter().map(|&i| m.step(i).and_then(|()| m.level())).collect();
        m.step(was).unwrap();
        println!("levels {there:?}, used {used:?}, back at {:?}", m.level());
        assert_eq!(used, there.into_iter().map(Ok).collect::<Vec<_>>());
    }

    /// `cargo test real_mouse_writes -- --ignored`: switches profile 5 on with lights of its own, looks, and puts everything back.
    #[test]
    #[ignore = "writes to a G502 HERO"]
    fn real_mouse_writes_the_fifth_profile() {
        use crate::model::{Fx, Light, Profile};
        let mut m = Mouse::open(WINDOW).unwrap();
        let before = m.memory(|_| {}).unwrap();
        assert!(!before.on(4), "profile 5 is in use");
        crate::worker::back_up(&crate::worker::backup_file().unwrap(), &before).unwrap();
        let mut doc = before.read(&[]);
        let light = |hue| Light { fx: Fx::Fixed, hsv: [hue, 1.0, 1.0], tenths: 30, bright: 100 };
        doc.profiles.push(Profile { slot: 4, name: "Test 雪".into(), light: [light(0.0), light(1.0 / 3.0)], dpi: vec![400, 1600], ..doc.profiles[0].clone() });
        let to = before.with(&doc).unwrap();
        let mut now = before.clone();
        let there = m.save(&mut now, &to);
        let shown = m.select(4).and_then(|()| Ok((m.slot()?, m.ask(m.lights, 14, &[1])?, m.ask(m.lights, 14, &[0])?)));
        let back = m.save(&mut now, &before);
        println!("saved {there:?}, shown {shown:02x?}, put back {back:?}, profile {:?} in use", m.slot());
        assert_eq!((there, back), (Ok(()), Ok(())));
        assert!(m.memory(|_| {}).unwrap() == before);
        let (slot, logo, dpi) = shown.unwrap();
        assert_eq!((slot, &logo[1..5], &dpi[1..5]), (4, &[1, 255, 0, 0][..], &[1, 0, 255, 0][..]));
    }
}
