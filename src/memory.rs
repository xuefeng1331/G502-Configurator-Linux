//! The mouse's memory: sixteen sectors of 256 bytes. The first lists the profiles, 1 to 5 hold them,
//! and 6 to 15 hold macros. Each ends in a checksum.

use std::collections::HashMap;

use crate::codes::{Code, OFF};
use crate::model::{Act, Doc, Fx, Light, MAX_LEVELS, MAX_PROFILES, Macro, Play, Profile, Step, hsv_of, rgb_of};

pub const SIZE: usize = 256;
pub const SECTORS: usize = 16;
/// What's before the checksum.
const ROOM: usize = SIZE - 2;
const FIRST_MACRO: usize = 6;
const BUTTONS: usize = 32;
const NAME: std::ops::Range<usize> = 160..208;
/// The logo and the DPI lights: while the mouse is used, and while it rests.
const LIGHTS: [[usize; 2]; 2] = [[208, 230], [219, 241]];

pub type Sector = [u8; SIZE];
pub type LightBytes = [u8; 11];

#[derive(Debug, Clone, PartialEq)]
pub struct Memory {
    pub sectors: Vec<Sector>,
    /// The five profiles it was made with. They can't be changed.
    pub factory: Vec<Sector>,
}

/// CRC-16/CCITT-FALSE.
pub fn crc(data: &[u8]) -> u16 {
    data.iter().fold(0xffff, |c, &b| (0..8).fold(c ^ u16::from(b) << 8, |c, _| if c & 0x8000 == 0 { c << 1 } else { c << 1 ^ 0x1021 }))
}
pub fn sealed(s: &Sector) -> bool {
    crc(&s[..ROOM]).to_be_bytes() == s[ROOM..]
}
fn seal(s: &mut Sector) {
    let c = crc(&s[..ROOM]).to_be_bytes();
    s[ROOM..].copy_from_slice(&c);
}
fn be(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}

impl Memory {
    pub fn on(&self, slot: usize) -> bool {
        self.sectors[0][slot * 4 + 1..slot * 4 + 3] == [slot as u8 + 1, 1]
    }
    /// A profile's bytes, or the factory's where they are damaged or were never written.
    fn profile(&self, slot: usize) -> &Sector {
        let s = &self.sectors[slot + 1];
        if sealed(s) { s } else { &self.factory[slot] }
    }

    /// The profile the mouse was made with.
    pub fn factory_profile(&self, slot: usize) -> Profile {
        load(&self.factory[slot], slot, Act::Code)
    }
    pub fn levels(&self, slot: usize) -> [u16; MAX_LEVELS] {
        levels(self.profile(slot))
    }
    pub fn lights(&self, slot: usize) -> [LightBytes; 2] {
        load(self.profile(slot), slot, Act::Code).light.map(light_bytes)
    }

    /// Everything on the mouse. Macros it plays are matched with the ones already known, which have names.
    pub fn read(&self, known: &[Macro]) -> Doc {
        let mut doc = Doc { profiles: Vec::new(), macros: known.to_vec(), games: Vec::new(), by_game: false };
        for slot in 0..MAX_PROFILES {
            if self.on(slot) {
                let p = load(self.profile(slot), slot, |code| self.act(code, &mut doc));
                doc.profiles.push(p);
            }
        }
        if doc.profiles.is_empty() {
            doc.profiles.push(self.factory_profile(0));
        }
        doc
    }

    fn act(&self, code: Code, doc: &mut Doc) -> Act {
        let [0, page, a, b] = code else { return Act::Code(code) };
        let Some(found) = self.play(page, be(&[a, b])) else { return Act::Code(code) };
        let bytes = program(&found);
        let same = |m: &Macro| program(m) == bytes;
        let double = doc.find_macro(crate::model::DOUBLE).filter(&same);
        if let Some(m) = doc.macros.iter().find(|m| same(m)).or(double.as_ref()) {
            return Act::Macro(m.name.clone());
        }
        let name = doc.free_name("Mouse macro", |d, n| d.macros.iter().any(|m| m.name == n));
        doc.macros.push(Macro { name: name.clone(), ..found });
        Act::Macro(name)
    }

    /// Reads a macro. None if it uses something this app doesn't know, or never ends.
    fn play(&self, page: u8, offset: u16) -> Option<Macro> {
        let (mut page, mut at) = (page as usize, offset as usize);
        let (mut play, mut steps) = (Play::Once, Vec::new());
        for _ in 0..4096 {
            let b = |i: usize| (FIRST_MACRO..SECTORS).contains(&page).then(|| self.sectors[page].get(at + i).copied()).flatten();
            let op = b(0)?;
            let wire = |kind: u8| Some([0x80, kind, b(1)?, b(2)?]);
            at += match op {
                0xff => {
                    let steps = presses(steps);
                    return Some(Macro { name: String::new(), play, steps });
                }
                0x02 | 0x03 => {
                    play = if op == 2 { Play::Held } else { Play::Toggle };
                    1
                }
                0x20 | 0x21 => {
                    let turns = b(1)? as i8;
                    let n = if op == 0x20 { 0x11 - u8::from(turns < 0) } else { 1 + u8::from(turns > 0) };
                    steps.extend((0..turns.unsigned_abs()).map(|_| Step::Press([0x90, n, 0xff, 0xff], 0)));
                    2
                }
                0x40 => {
                    steps.push(Step::Wait(be(&[b(1)?, b(2)?])));
                    3
                }
                0x41 | 0x43 | 0x45 => {
                    steps.push(Step::Down(wire((op - 0x3f) / 2)?));
                    3
                }
                0x42 | 0x44 | 0x46 => {
                    steps.push(Step::Up(wire((op - 0x40) / 2)?));
                    3
                }
                0x60 if b(1)? == 0 => {
                    (page, at) = (b(2)? as usize, be(&[b(3)?, b(4)?]) as usize);
                    0
                }
                _ => return None,
            };
        }
        None
    }

    /// The memory with these profiles and macros in it. Bytes nobody changed stay as they are.
    pub fn with(&self, doc: &Doc) -> Result<Memory, String> {
        if let Some(p) = doc.profiles.iter().find(|p| !p.can_click()) {
            return Err(format!("{} has no Left click", p.name));
        }
        let mut new = self.clone();
        let at = new.lay(doc)?;
        for p in &doc.profiles {
            let mut s = *self.profile(p.slot);
            store(p, &mut s, |a| match a {
                Act::Code(c) => *c,
                Act::Macro(m) => at.get(m).copied().unwrap_or(OFF),
                // The mouse does nothing then; the background part sees the press.
                Act::Run(..) => OFF,
            });
            seal(&mut s);
            new.sectors[p.slot + 1] = s;
        }
        let list = &mut new.sectors[0];
        for slot in 0..MAX_PROFILES {
            list[slot * 4..slot * 4 + 4].copy_from_slice(&[0, slot as u8 + 1, doc.in_slot(slot).is_some().into(), 0]);
        }
        list[20..24].copy_from_slice(&[0xff, 0xff, 0, 0]);
        seal(list);
        Ok(new)
    }

    /// Puts every macro that a button plays into the macro sectors, and says where each starts.
    fn lay(&mut self, doc: &Doc) -> Result<HashMap<String, Code>, String> {
        let mut used = [0; SECTORS];
        let mut new: Vec<Sector> = vec![[0xff; SIZE]; SECTORS];
        let acts = || doc.profiles.iter().flat_map(|p| &p.binds).flatten();
        for a in acts() {
            // shortcut: a macro this app can't read keeps its sector, but not others it may go on in.
            if let Act::Code([0, page, ..]) = a
                && let Some(u) = used.get_mut(*page as usize)
            {
                *u = ROOM;
            }
        }
        let kept = used;
        let mut at = HashMap::new();
        for name in acts().filter_map(|a| if let Act::Macro(m) = a { Some(m) } else { None }) {
            if at.contains_key(name) {
                continue;
            }
            let Some(m) = doc.find_macro(name) else { continue };
            let parts = program(&m);
            let long: usize = parts.iter().map(Vec::len).sum();
            // In one piece if any sector has room for it, else on through several with jumps.
            let whole = (FIRST_MACRO..SECTORS).find(|&n| used[n] + long <= ROOM);
            let roomy = |used: &[usize; SECTORS]| (FIRST_MACRO..SECTORS).find(|&n| used[n] + 8 <= ROOM).ok_or("The macros on your buttons don't fit on the mouse");
            let mut n = whole.map_or_else(|| roomy(&used), Ok)?;
            at.insert(name.clone(), [0, n as u8, 0, used[n] as u8]);
            for (i, part) in parts.iter().enumerate() {
                let last = i + 1 == parts.len();
                if used[n] + part.len() + if last || whole.is_some() { 0 } else { 5 } > ROOM {
                    let from = (n, used[n]);
                    used[n] = ROOM;
                    n = roomy(&used)?;
                    new[from.0][from.1..from.1 + 5].copy_from_slice(&[0x60, 0, n as u8, 0, used[n] as u8]);
                }
                new[n][used[n]..used[n] + part.len()].copy_from_slice(part);
                used[n] += part.len();
            }
        }
        for n in FIRST_MACRO..SECTORS {
            if used[n] != kept[n] {
                seal(&mut new[n]);
                self.sectors[n] = new[n];
            }
        }
        Ok(at)
    }
}

/// A macro in the mouse's own language, one instruction at a time.
fn program(m: &Macro) -> Vec<Vec<u8>> {
    let send = |c: &Code, up: u8| match *c {
        [0x80, kind @ 1..=3, a, b] => vec![vec![0x3f + 2 * kind + up, a, b]],
        // The wheel and its tilt only turn.
        [0x90, n @ (1 | 2 | 0x10 | 0x11), ..] if up == 0 => vec![vec![if n > 2 { 0x20 } else { 0x21 }, if n == 2 || n == 0x11 { 1 } else { 0xff }]],
        _ => Vec::new(),
    };
    let wait = |ms: u16| vec![0x40, (ms >> 8) as u8, ms as u8];
    let mut all = Vec::new();
    for s in &m.steps {
        match s {
            Step::Press(c, ms) => {
                all.extend(send(c, 0));
                if *ms > 0 && c[0] == 0x80 {
                    all.push(wait(*ms));
                }
                all.extend(send(c, 1));
            }
            Step::Down(c) => all.extend(send(c, 0)),
            Step::Up(c) => all.extend(send(c, 1)),
            Step::Wait(ms) => all.push(wait(*ms)),
        }
    }
    // Nothing repeated for ever could keep the mouse from doing anything else.
    if !all.is_empty() && m.play != Play::Once {
        all.push(vec![if m.play == Play::Held { 2 } else { 3 }]);
    }
    all.push(vec![0xff]);
    all
}

/// Down, a wait and up of the same thing is one press.
fn presses(steps: Vec<Step>) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::new();
    for s in steps {
        let press = match (&s, &out[..]) {
            (Step::Up(c), [.., Step::Down(d), Step::Wait(ms)]) if c == d => Some((2, *ms)),
            (Step::Up(c), [.., Step::Down(d)]) if c == d => Some((1, 0)),
            _ => None,
        };
        match (press, s) {
            (Some((n, ms)), Step::Up(c)) => {
                out.truncate(out.len() - n);
                out.push(Step::Press(c, ms));
            }
            (_, s) => out.push(s),
        }
    }
    out
}

/// The DPI levels as they stand in a profile, unused places too.
fn levels(s: &Sector) -> [u16; MAX_LEVELS] {
    std::array::from_fn(|i| u16::from_le_bytes([s[3 + i * 2], s[4 + i * 2]]))
}

fn load(s: &Sector, slot: usize, mut act: impl FnMut(Code) -> Act) -> Profile {
    let mut bank = |from: usize| std::array::from_fn(|b| act(s[from + b * 4..from + b * 4 + 4].try_into().unwrap_or(OFF)));
    let binds = [bank(BUTTONS), bank(BUTTONS + 64)];
    let raw = levels(s);
    let mut dpi: Vec<u16> = raw.iter().copied().filter(|&v| v > 0 && v < 0xffff).collect();
    dpi.sort_unstable();
    dpi.dedup();
    if dpi.is_empty() {
        dpi.push(800);
    }
    let level = |i: u8| raw.get(i as usize).and_then(|v| dpi.iter().position(|d| d == v)).unwrap_or(0);
    let (start, shift) = (level(s[1]), level(s[2]));
    let units: Vec<u16> = s[NAME].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0 && u != 0xffff).collect();
    let name = String::from_utf16_lossy(&units);
    Profile {
        slot,
        name: if name.trim().is_empty() { Profile::unnamed(slot) } else { name },
        binds,
        dpi,
        start,
        shift,
        rate: 1000 / u16::from(s[0].clamp(1, 8)),
        light: LIGHTS.map(|at| light(&s[at[0]..at[0] + 11])),
    }
}

/// Writes only what differs from what's there.
fn store(p: &Profile, s: &mut Sector, wire: impl Fn(&Act) -> Code) {
    let was = load(s, p.slot, Act::Code);
    if p.rate != was.rate {
        s[0] = (1000 / p.rate) as u8;
    }
    if (&p.dpi, p.start, p.shift) != (&was.dpi, was.start, was.shift) {
        (s[1], s[2]) = (p.start as u8, p.shift as u8);
        for i in 0..MAX_LEVELS {
            s[3 + i * 2..5 + i * 2].copy_from_slice(&p.dpi.get(i).copied().unwrap_or(0).to_le_bytes());
        }
    }
    for (bank, from) in p.binds.iter().zip([BUTTONS, BUTTONS + 64]) {
        for (b, a) in bank.iter().enumerate() {
            s[from + b * 4..from + b * 4 + 4].copy_from_slice(&wire(a));
        }
    }
    if p.name != was.name {
        s[NAME].fill(0);
        for (to, unit) in s[NAME].chunks_mut(2).zip(p.name.encode_utf16()) {
            to.copy_from_slice(&unit.to_le_bytes());
        }
    }
    for (z, places) in LIGHTS.iter().enumerate() {
        let new = light_bytes(p.light[z]);
        if new != light_bytes(was.light[z]) {
            for &at in places {
                s[at..at + 11].copy_from_slice(&new);
            }
        }
    }
}

fn light(b: &[u8]) -> Light {
    let plain = Light { fx: Fx::Off, hsv: [0.55, 1.0, 1.0], tenths: 30, bright: 100 };
    let speed = |i: usize, percent: u8| Light { tenths: (be(&b[i..]) / 100).clamp(10, 200), bright: if percent == 0 { 100 } else { percent.min(100) }, ..plain };
    let hsv = hsv_of([b[1], b[2], b[3]]);
    match b[0] {
        1 => Light { fx: Fx::Fixed, hsv, ..plain },
        0x0a => Light { fx: Fx::Breathe, hsv, ..speed(4, b[7]) },
        3 => Light { fx: Fx::Cycle, ..speed(6, b[8]) },
        _ => plain,
    }
}

pub fn light_bytes(l: Light) -> LightBytes {
    let [r, g, b] = rgb_of(l.hsv);
    let [hi, lo] = (l.tenths * 100).to_be_bytes();
    let percent = if l.bright >= 100 { 0 } else { l.bright };
    match l.fx {
        Fx::Off => [0; 11],
        Fx::Fixed | Fx::Screen | Fx::Music => [1, r, g, b, 0, 0, 0, 0, 0, 0, 0],
        Fx::Breathe => [0x0a, r, g, b, hi, lo, 0, percent, 0, 0, 0],
        Fx::Cycle => [3, 0, 0, 0, 0, 0, hi, lo, percent, 0, 0],
    }
}

/// A mouse's memory as it left my desk, for the tests.
#[cfg(test)]
pub fn original() -> Memory {
    let all: Vec<Sector> = include_bytes!("../tests/original.bin").chunks(SIZE).map(|c| c.try_into().unwrap()).collect();
    Memory { sectors: all[..SECTORS].to_vec(), factory: all[SECTORS..].to_vec() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codes::{G_SHIFT, LEFT, key, name};

    fn differ(a: &Memory, b: &Memory) -> Vec<usize> {
        (0..SECTORS).filter(|&n| a.sectors[n] != b.sectors[n]).collect()
    }

    #[test]
    fn reads_a_real_mouse() {
        assert_eq!(crc(b"123456789"), 0x29b1);
        let d = original().read(&[]);
        assert_eq!(d.profiles.len(), 1);
        let p = &d.profiles[0];
        assert_eq!((p.name.as_str(), p.rate, p.dpi.as_slice(), p.start, p.shift), ("Profile 1", 1000, &[800, 1200][..], 1, 0));
        let names = p.binds[0].each_ref().map(Act::name);
        assert_eq!(names, ["Left click", "Right click", "Wheel click", "Back", "Forward", "DPI Shift", "DPI down", "DPI up", "Cycle profiles", "Tilt right", "Tilt left"]);
        assert!(p.binds[1].iter().all(|a| *a == Act::Code(OFF)));
        assert_eq!(p.light.map(|l| (l.fx, rgb_of(l.hsv))), [(Fx::Fixed, [0x61, 0x35, 0x83]); 2]);
    }

    #[test]
    fn nothing_changed_writes_nothing() {
        let m = original();
        assert_eq!(m.with(&m.read(&[])).unwrap(), m);
    }

    #[test]
    fn a_change_touches_only_its_own_bytes() {
        let m = original();
        let mut d = m.read(&[]);
        d.profiles[0].rate = 500;
        let new = m.with(&d).unwrap();
        assert_eq!(differ(&m, &new), [1]);
        let bytes: Vec<usize> = (0..SIZE).filter(|&i| m.sectors[1][i] != new.sectors[1][i]).collect();
        assert_eq!(bytes, [0, 254, 255]);
        assert!(sealed(&new.sectors[1]));
    }

    #[test]
    fn everything_in_a_profile_comes_back() {
        let m = original();
        let mut d = Doc::sample();
        d.profiles[0].light = [Light { fx: Fx::Breathe, hsv: hsv_of([255, 128, 0]), tenths: 45, bright: 60 }, Light { fx: Fx::Cycle, hsv: [0.55, 1.0, 1.0], tenths: 200, bright: 100 }];
        d.profiles[1].light[0] = Light { fx: Fx::Off, hsv: [0.55, 1.0, 1.0], tenths: 30, bright: 100 };
        d.profiles[2].name = "Osu! 雪".into();
        (d.profiles[2].start, d.profiles[2].shift, d.profiles[2].rate) = (2, 1, 125);
        let back = m.with(&d).unwrap().read(&d.macros);
        assert_eq!(back.macros, d.macros);
        for (a, b) in d.profiles.iter().zip(&back.profiles) {
            assert_eq!(a.light.map(light_bytes), b.light.map(light_bytes));
            assert_eq!(*a, Profile { light: a.light, ..b.clone() });
        }
    }

    #[test]
    fn every_colour_survives() {
        let some = || (0..=255).step_by(5);
        for c in some().flat_map(|r| some().flat_map(move |g| some().map(move |b| [r, g, b]))) {
            assert_eq!(rgb_of(hsv_of(c)), c);
        }
    }

    #[test]
    fn macros_are_written_in_the_mouses_language() {
        let m = |play, steps| program(&Macro { name: String::new(), play, steps }).concat();
        assert_eq!(m(Play::Once, vec![Step::Press(key(0, 4), 20)]), [0x43, 0, 4, 0x40, 0, 20, 0x44, 0, 4, 0xff]);
        assert_eq!(m(Play::Toggle, vec![Step::Down(key(2, 0)), Step::Press(LEFT, 0), Step::Up(key(2, 0))]), [0x43, 2, 0, 0x41, 0, 1, 0x42, 0, 1, 0x44, 2, 0, 3, 0xff]);
        assert_eq!(m(Play::Held, vec![Step::Press([0x90, 0x10, 0xff, 0xff], 0), Step::Press([0x90, 2, 0xff, 0xff], 0), Step::Press([0x80, 3, 0, 0xe9], 0)]), [0x20, 0xff, 0x21, 1, 0x45, 0, 0xe9, 0x46, 0, 0xe9, 2, 0xff]);
        assert_eq!(m(Play::Toggle, vec![]), [0xff], "nothing, for ever, isn't sent");
    }

    #[test]
    fn long_macros_go_on_in_the_next_sector() {
        let m = original();
        let mut d = m.read(&[]);
        let steps = (0..200).flat_map(|i| [Step::Press(key(0, 4 + i % 26), 10 + u16::from(i)), Step::Wait(300)]).collect();
        d.macros = vec![Macro { name: "Short".into(), play: Play::Held, steps: vec![Step::Press(LEFT, 30)] }, Macro { name: "Long".into(), play: Play::Toggle, steps }];
        for (b, n) in [(3, "Short"), (4, "Long"), (5, "Long"), (6, crate::model::DOUBLE)] {
            d.profiles[0].binds[0][b] = Act::Macro(n.into());
        }
        let new = m.with(&d).unwrap();
        assert_eq!(differ(&m, &new)[0], 1);
        assert!(differ(&m, &new).len() > 9);
        assert_eq!(new.read(&d.macros).profiles, d.profiles);
        // Without the names, the same steps come back under new ones.
        let strange = new.read(&[]);
        assert_eq!(strange.macros.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Mouse macro", "Mouse macro 2"]);
        assert_eq!(strange.macros.iter().map(|m| &m.steps).collect::<Vec<_>>(), d.macros.iter().map(|m| &m.steps).collect::<Vec<_>>());
        assert_eq!(new.with(&strange).unwrap(), new);
        d.macros[1].steps.extend((0..400).map(|_| Step::Press(LEFT, 5)));
        assert!(m.with(&d).unwrap_err().contains("don't fit"));
    }

    #[test]
    fn strange_macros_are_left_alone() {
        let mut m = original();
        m.sectors[7][..3].copy_from_slice(&[0x61, 0, 1]);
        m.sectors[8][..5].copy_from_slice(&[0x60, 0, 8, 0, 0]);
        for (b, page) in [(3, 7), (4, 8)] {
            m.sectors[1][BUTTONS + b * 4..BUTTONS + b * 4 + 4].copy_from_slice(&[0, page, 0, 0]);
        }
        seal(&mut m.sectors[1]);
        let mut d = m.read(&[]);
        assert_eq!(d.profiles[0].binds[0][3], Act::Code([0, 7, 0, 0]));
        assert_eq!(d.profiles[0].binds[0][4], Act::Code([0, 8, 0, 0]), "a macro that never ends");
        assert_eq!(m.with(&d).unwrap(), m);
        d.macros.push(Macro { name: "Big".into(), play: Play::Once, steps: vec![Step::Press(LEFT, 9); 60] });
        d.profiles[0].binds[0][5] = Act::Macro("Big".into());
        assert_eq!(differ(&m, &m.with(&d).unwrap()), [1, 6, 9, 10]);
    }

    #[test]
    fn a_damaged_or_empty_profile_starts_from_the_factorys() {
        let mut m = original();
        m.sectors[1][40] ^= 1;
        let d = m.read(&[]);
        assert_eq!((d.profiles[0].dpi.len(), d.profiles[0].light[0].fx), (4, Fx::Cycle));
        assert!(sealed(&m.with(&d).unwrap().sectors[1]));
        m.sectors[0] = [0xff; SIZE];
        assert_eq!(m.read(&[]).profiles.len(), 1);
    }

    #[test]
    fn a_mouse_that_cannot_click_is_never_written() {
        let m = original();
        let mut d = m.read(&[]);
        d.bind(0, 0, 0, Act::Code(G_SHIFT));
        assert!(m.with(&d).unwrap_err().contains("Left click"));
    }

    #[test]
    fn profiles_switch_on_and_off() {
        let m = original();
        let mut d = m.read(&[]);
        d.copy_profile(0, Some("Game".into()));
        let two = m.with(&d).unwrap();
        assert_eq!((differ(&m, &two), two.on(1), two.on(2)), (vec![0, 2], true, false));
        d.remove_profile(1);
        assert_eq!(differ(&two, &two.with(&d).unwrap()), [0], "its bytes stay, only the list changes");
        assert_eq!(name(OFF), "Turned off");
    }
}
