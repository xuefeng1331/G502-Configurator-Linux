//! What the window edits: profiles, macros and games.

use serde::{Deserialize, Serialize};

use crate::codes::{self, Code, G_SHIFT, LEFT};

pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 25_600;
pub const RATES: [u16; 4] = [125, 250, 500, 1000];
pub const MAX_LEVELS: usize = 5;
pub const MAX_PROFILES: usize = 5;

pub const BUTTONS: [&str; 11] =
    ["Left click", "Right click", "Wheel click", "Back", "Forward", "Thumb front", "DPI down", "DPI up", "Behind the wheel", "Wheel tilt right", "Wheel tilt left"];

pub const OFF: &str = "Turned off";

/// What a button does: something the mouse knows, one of the macros by name, or something the background part does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    Code(Code),
    Macro(String),
    /// An app or a command: what it's called, and the line that starts it.
    Run(String, String),
}

impl Act {
    pub fn name(&self) -> String {
        match self {
            Act::Code(c) => codes::name(*c),
            Act::Macro(m) => m.clone(),
            Act::Run(name, _) if name.is_empty() => "Choose an app or command".into(),
            Act::Run(name, _) => name.clone(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fx {
    Off,
    Fixed,
    Breathe,
    Cycle,
    /// These two are done by the background part; the mouse stores a fixed colour.
    Screen,
    Music,
}

impl Fx {
    pub const ALL: [Fx; 6] = [Fx::Off, Fx::Fixed, Fx::Breathe, Fx::Cycle, Fx::Screen, Fx::Music];

    pub fn name(self) -> &'static str {
        ["Off", "Fixed", "Breathe", "Cycle", "Screen", "Music"][self as usize]
    }
    pub fn has_colour(self) -> bool {
        matches!(self, Fx::Fixed | Fx::Breathe | Fx::Music)
    }
    /// Needs the background part.
    pub fn follows(self) -> bool {
        matches!(self, Fx::Screen | Fx::Music)
    }
    /// A speed, and a brightness apart from the colour.
    pub fn moves(self) -> bool {
        matches!(self, Fx::Breathe | Fx::Cycle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub fx: Fx,
    /// Hue, saturation and value, each 0 to 1.
    pub hsv: [f32; 3],
    /// One round of the effect, in tenths of a second.
    pub tenths: u16,
    pub bright: u8,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Which of the mouse's five places it's in.
    pub slot: usize,
    pub name: String,
    /// Normal and G-Shift.
    pub binds: [[Act; 11]; 2],
    /// Lowest first.
    pub dpi: Vec<u16>,
    pub start: usize,
    pub shift: usize,
    pub rate: u16,
    /// Logo and DPI lights.
    pub light: [Light; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Play {
    Once,
    Held,
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    /// Down, so many milliseconds, up.
    Press(Code, u16),
    Down(Code),
    Up(Code),
    Wait(u16),
}

impl Step {
    pub fn name(&self) -> String {
        match self {
            Step::Press(c, _) => codes::name(*c),
            Step::Down(c) => format!("Hold {}", codes::name(*c)),
            Step::Up(c) => format!("Release {}", codes::name(*c)),
            Step::Wait(ms) => format!("{ms} ms"),
        }
    }
    /// How long it takes, for the steps that take time.
    pub fn ms(&mut self) -> Option<&mut u16> {
        match self {
            // The wheel turns one notch; it can't be held.
            Step::Press([0x90, ..], _) | Step::Down(_) | Step::Up(_) => None,
            Step::Press(_, ms) | Step::Wait(ms) => Some(ms),
        }
    }
}
/// How long a key is down unless someone says otherwise. Shorter ones get lost in some games.
pub const TAP: u16 = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub play: Play,
    pub steps: Vec<Step>,
}

/// The longest name the mouse keeps for a profile, in UTF-16 units: an emoji takes two.
pub const NAME: usize = 24;

/// As much of a name as fits.
pub fn short(name: &str, most: usize) -> String {
    let mut left = most;
    let fits = |c: &char| left.checked_sub(c.len_utf16()).inspect(|&l| left = l).is_some();
    name.chars().filter(|c| !c.is_control()).take_while(fits).collect()
}

/// The mouse has no double click of its own, so it's a macro that's always there.
pub const DOUBLE: &str = "Double click";

/// A game and the profile it wants, by its place on the mouse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub class: String,
    pub slot: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub profiles: Vec<Profile>,
    pub macros: Vec<Macro>,
    pub games: Vec<Game>,
    pub by_game: bool,
}

/// Red, green and blue from hue, saturation and value, all 0 to 1, and back.
pub fn rgb([h, s, v]: [f32; 3]) -> [f32; 3] {
    [5.0, 3.0, 1.0].map(|n| {
        let k = (n + h * 6.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}
pub fn rgb_of(hsv: [f32; 3]) -> [u8; 3] {
    rgb(hsv).map(|v| (v * 255.0).round() as u8)
}
pub fn hsv_of(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| f32::from(v) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let d = most - least;
    let h = if d == 0.0 {
        0.0
    } else if most == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if most == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, if most == 0.0 { 0.0 } else { d / most }, most]
}

pub fn step_dpi(v: f32) -> u16 {
    ((v / 50.0).round() * 50.0).clamp(DPI_MIN as f32, DPI_MAX as f32) as u16
}

/// Where a DPI value lies on the track, 0 to 1, and back.
pub fn dpi_at(v: u16) -> f32 {
    (v as f32 / DPI_MIN as f32).ln() / (DPI_MAX as f32 / DPI_MIN as f32).ln()
}
pub fn dpi_from(t: f32) -> u16 {
    step_dpi(DPI_MIN as f32 * (DPI_MAX as f32 / DPI_MIN as f32).powf(t.clamp(0.0, 1.0)))
}

impl Profile {
    /// What the mouse does out of the box, near enough.
    pub fn plain(slot: usize) -> Profile {
        let own = |n| [0x90, n, 0xff, 0xff];
        let click = |n| [0x80, 1, 0, n];
        let normal = [click(1), click(2), click(4), click(8), click(16), own(7), own(4), own(3), own(0x0a), own(2), own(1)].map(Act::Code);
        let light = Light { fx: Fx::Cycle, hsv: [0.55, 1.0, 1.0], tenths: 80, bright: 100 };
        Profile { slot, name: Profile::unnamed(slot), binds: [normal, [const { Act::Code(codes::OFF) }; 11]], dpi: vec![1200, 2400, 3200, 6400], start: 0, shift: 0, rate: 1000, light: [light; 2] }
    }
    /// What a profile without a name is called.
    pub fn unnamed(slot: usize) -> String {
        format!("Profile {}", slot + 1)
    }

    /// Moves a level, keeps them in order, and says where it is now. Two levels are never the same.
    pub fn move_level(&mut self, i: usize, to: u16) -> usize {
        if self.dpi.iter().enumerate().any(|(j, &v)| j != i && v == to) {
            return i;
        }
        let (start, shift, moved) = (self.dpi[self.start], self.dpi[self.shift], self.dpi[i]);
        self.dpi[i] = to;
        self.dpi.sort_unstable();
        let find = |v: u16| self.dpi.iter().position(|&d| d == if v == moved { to } else { v }).unwrap_or(0);
        (self.start, self.shift) = (find(start), find(shift));
        find(moved)
    }

    /// Adds a level in the widest gap. None if all five are used.
    pub fn add_level(&mut self) -> Option<usize> {
        if self.dpi.len() >= MAX_LEVELS {
            return None;
        }
        let mut ends = vec![0.0];
        ends.extend(self.dpi.iter().map(|&v| dpi_at(v)));
        ends.push(1.0);
        let gap = ends.windows(2).max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))?;
        self.insert_level(dpi_from((gap[0] + gap[1]) / 2.0))
    }

    pub fn insert_level(&mut self, v: u16) -> Option<usize> {
        if self.dpi.len() >= MAX_LEVELS || self.dpi.contains(&v) {
            return None;
        }
        let i = self.dpi.partition_point(|&d| d < v);
        self.dpi.insert(i, v);
        for p in [&mut self.start, &mut self.shift] {
            *p += usize::from(*p >= i);
        }
        Some(i)
    }

    /// The last level stays. The start and shift levels move to the nearest one left.
    pub fn remove_level(&mut self, i: usize) {
        if self.dpi.len() < 2 {
            return;
        }
        let gone = self.dpi.remove(i);
        let near = (0..self.dpi.len()).min_by_key(|&j| self.dpi[j].abs_diff(gone)).unwrap_or(0);
        for p in [&mut self.start, &mut self.shift] {
            *p = if *p == i { near } else { *p - usize::from(*p > i) };
        }
    }

    /// Whether anything still left-clicks without G-Shift held.
    pub fn can_click(&self) -> bool {
        self.binds[0].contains(&Act::Code(LEFT))
    }
}

impl Doc {
    pub fn plain() -> Doc {
        Doc { profiles: vec![Profile::plain(0)], macros: Vec::new(), games: Vec::new(), by_game: false }
    }

    /// Something to look at without a mouse.
    pub fn sample() -> Doc {
        let find = |n: &str| codes::NAMED.iter().flat_map(|g| g.1).find(|c| c.0 == n).map(|c| c.1).or_else(|| codes::key_groups().flat_map(|g| g.1).find(|&c| codes::name(c) == n));
        let code = |n: &str| find(n).unwrap_or(codes::OFF);
        let steps = |s: &[&str]| s.iter().map(|s| s.strip_suffix(" ms").and_then(|n| n.parse().ok()).map_or_else(|| Step::Press(code(s), TAP), Step::Wait)).collect();
        let profile = |slot, name: &str, changes: &[(usize, &str)], dpi: &[u16], hsv| {
            let light = Light { fx: Fx::Fixed, hsv, tenths: 30, bright: 100 };
            let mut p = Profile { name: name.into(), dpi: dpi.to_vec(), light: [light; 2], ..Profile::plain(slot) };
            for &(b, a) in changes {
                p.binds[0][b] = find(a).map_or_else(|| Act::Macro(a.into()), Act::Code);
            }
            p
        };
        Doc {
            profiles: vec![
                profile(0, "Everyday", &[(4, "Copy"), (3, "Paste"), (9, "Next desktop"), (10, "Previous desktop")], &[800, 1200], [0.762, 0.595, 0.514]),
                profile(1, "WuWa", &[(4, "Heal combo"), (3, "Quick swap")], &[800, 1600, 3200], [0.494, 0.8, 0.8]),
                profile(2, "Minecraft", &[(2, "G-Shift")], &[400, 800, 1600], [0.305, 0.75, 0.75]),
            ],
            macros: vec![
                Macro { name: "Heal combo".into(), play: Play::Once, steps: steps(&["E", "40 ms", "Q", "120 ms", "Left click", "60 ms", "R", "35 ms", "Space"]) },
                Macro { name: "Quick swap".into(), play: Play::Held, steps: steps(&["2", "30 ms", "Left click", "90 ms", "1"]) },
            ],
            games: vec![Game { name: "Wuthering Waves".into(), class: "wuwa".into(), slot: 1 }, Game { name: "Minecraft".into(), class: "minecraft".into(), slot: 2 }],
            by_game: true,
        }
    }

    pub fn find_macro(&self, name: &str) -> Option<Macro> {
        let double = || Macro { name: DOUBLE.into(), play: Play::Once, steps: vec![Step::Press(LEFT, TAP), Step::Wait(TAP), Step::Press(LEFT, TAP)] };
        self.macros.iter().find(|m| m.name == name).cloned().or_else(|| (name == DOUBLE).then(double))
    }

    /// The profile in one of the mouse's places.
    pub fn in_slot(&self, slot: usize) -> Option<usize> {
        self.profiles.iter().position(|p| p.slot == slot)
    }

    /// Puts a copy of a profile in the first free place, and says where it is in the list.
    pub fn copy_profile(&mut self, i: usize, name: Option<String>) -> Option<usize> {
        let slot = (0..MAX_PROFILES).find(|&s| self.in_slot(s).is_none())?;
        let at = self.profiles.partition_point(|p| p.slot < slot);
        self.profiles.insert(at, Profile { slot, name: name.unwrap_or_else(|| Profile::unnamed(slot)), ..self.profiles[i].clone() });
        Some(at)
    }

    /// Changes a button. The first G-Shift button brings a layer that does what the normal one does.
    pub fn bind(&mut self, i: usize, bank: usize, button: usize, act: Act) {
        let p = &mut self.profiles[i];
        let first = act == Act::Code(G_SHIFT) && p.binds[1].iter().all(|a| *a == Act::Code(codes::OFF));
        p.binds[bank][button] = act;
        if first {
            p.binds[1] = p.binds[0].clone();
        }
    }

    pub fn free_name(&self, base: &str, taken: impl Fn(&Doc, &str) -> bool) -> String {
        let numbered = |n: u32| {
            let end = format!(" {n}");
            format!("{}{end}", short(base, NAME - end.len()).trim_end())
        };
        (1..).map(|n| if n == 1 { base.to_string() } else { numbered(n) }).find(|n| !taken(self, n)).unwrap_or_default()
    }

    /// Takes a profile away; its games go back to the first one.
    pub fn remove_profile(&mut self, i: usize) {
        if self.profiles.len() < 2 {
            return;
        }
        let slot = self.profiles.remove(i).slot;
        let first = self.profiles[0].slot;
        for g in self.games.iter_mut().filter(|g| g.slot == slot) {
            g.slot = first;
        }
    }

    /// Takes a macro away; buttons that played it are turned off.
    pub fn remove_macro(&mut self, i: usize) {
        let gone = self.macros.remove(i).name;
        for b in self.profiles.iter_mut().flat_map(|p| &mut p.binds).flatten().filter(|b| matches!(b, Act::Macro(m) if *m == gone)) {
            *b = Act::Code(codes::OFF);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_snaps_to_steps_the_mouse_has() {
        assert_eq!([1234.0, 50.0, 99_999.0].map(step_dpi), [1250, 100, 25_600]);
        for v in [100, 800, 1200, 1600, 25_600] {
            assert_eq!(dpi_from(dpi_at(v)), v);
        }
    }

    #[test]
    fn a_moved_level_stays_in_order_and_keeps_its_jobs() {
        let mut p = Profile { dpi: vec![400, 800, 1600], ..Profile::plain(0) };
        (p.start, p.shift) = (1, 0);
        assert_eq!(p.move_level(1, 3200), 2);
        assert_eq!((p.dpi.as_slice(), p.start, p.shift), ([400, 1600, 3200].as_slice(), 2, 0));
        assert_eq!(p.move_level(2, 400), 2, "two levels are never the same");
        assert_eq!(p.dpi, [400, 1600, 3200]);
    }

    #[test]
    fn levels_come_and_go_but_one_always_stays() {
        let mut p = Profile { dpi: vec![800], ..Profile::plain(0) };
        p.remove_level(0);
        assert_eq!(p.dpi, [800]);
        while p.add_level().is_some() {}
        assert_eq!(p.dpi.len(), MAX_LEVELS);
        assert!(p.dpi.windows(2).all(|w| w[0] < w[1]) && p.dpi[p.start] == 800, "{:?} {}", p.dpi, p.start);
        let i = p.start;
        p.remove_level(i);
        assert!(p.start < p.dpi.len());
    }

    #[test]
    fn taking_things_away_leaves_nothing_pointing_at_them() {
        let mut d = Doc::sample();
        d.remove_macro(0);
        assert_eq!(d.profiles[1].binds[0][4], Act::Code(codes::OFF));
        d.remove_profile(1);
        assert_eq!(d.games.iter().map(|g| g.slot).collect::<Vec<_>>(), [0, 2]);
        assert_eq!(d.copy_profile(1, None), Some(1), "it takes the free place");
        assert_eq!(d.profiles.iter().map(|p| p.slot).collect::<Vec<_>>(), [0, 1, 2]);
    }

    #[test]
    fn the_first_g_shift_button_brings_a_working_layer() {
        let mut d = Doc::plain();
        d.bind(0, 0, 5, Act::Code(G_SHIFT));
        assert_eq!(d.profiles[0].binds[1], d.profiles[0].binds[0]);
        d.bind(0, 1, 1, Act::Code(codes::OFF));
        d.bind(0, 0, 6, Act::Code(G_SHIFT));
        assert_eq!(d.profiles[0].binds[1][1], Act::Code(codes::OFF), "a layer that's in use is left alone");
    }
}
