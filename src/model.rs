//! What the window edits: profiles, macros and games.
//!
//! shortcut: sample data, and buttons hold an action's name; replace both once the profile codec can read the mouse.

pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 25_600;
pub const RATES: [u16; 4] = [125, 250, 500, 1000];
pub const MAX_LEVELS: usize = 5;
pub const MAX_PROFILES: usize = 5;

pub const BUTTONS: [&str; 11] =
    ["Left click", "Right click", "Wheel click", "Back", "Forward", "Thumb front", "DPI down", "DPI up", "Behind the wheel", "Wheel tilt right", "Wheel tilt left"];

/// Actions by group, each with what it presses.
pub const ACTIONS: [(&str, &[(&str, &str)]); 7] = [
    ("Mouse", &[("Left click", ""), ("Right click", ""), ("Wheel click", ""), ("Back", ""), ("Forward", ""), ("Double click", ""), ("Scroll up", ""), ("Scroll down", ""), ("Tilt left", ""), ("Tilt right", "")]),
    ("DPI", &[("DPI up", ""), ("DPI down", ""), ("DPI Shift", "held"), ("Next DPI level", ""), ("First DPI level", "")]),
    ("Profiles", &[("Next profile", ""), ("Previous profile", ""), ("G-Shift", "held")]),
    ("Shortcuts", &[("Copy", "Ctrl C"), ("Paste", "Ctrl V"), ("Cut", "Ctrl X"), ("Undo", "Ctrl Z"), ("Select all", "Ctrl A"), ("Close tab", "Ctrl W"), ("New tab", "Ctrl T"), ("Next desktop", "Win right"), ("Previous desktop", "Win left")]),
    ("Keys", &[("Enter", ""), ("Escape", ""), ("Tab", ""), ("Space", ""), ("Backspace", ""), ("Delete", ""), ("Shift", "held"), ("Ctrl", "held"), ("Alt", "held")]),
    ("Media", &[("Play or pause", ""), ("Next track", ""), ("Previous track", ""), ("Volume up", ""), ("Volume down", ""), ("Mute", "")]),
    ("Commands", &[("Open a terminal", ""), ("Take a screenshot", "")]),
];
pub const OFF: &str = "Turned off";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fx {
    Off,
    Fixed,
    Breathe,
    Cycle,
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
    pub fn has_speed(self) -> bool {
        matches!(self, Fx::Breathe | Fx::Cycle)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Light {
    pub fx: Fx,
    /// Hue, saturation and value, each 0 to 1.
    pub hsv: [f32; 3],
    /// One round of the effect, in tenths of a second.
    pub tenths: u16,
    pub bright: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub name: String,
    /// Normal and G-Shift.
    pub binds: [[String; 11]; 2],
    /// Lowest first.
    pub dpi: Vec<u16>,
    pub start: usize,
    pub shift: usize,
    pub rate: u16,
    /// Logo and DPI lights.
    pub light: [Light; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Play {
    Once,
    Held,
    Toggle,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Press(String),
    Wait(u16),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Macro {
    pub name: String,
    pub play: Play,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub name: String,
    pub class: String,
    pub profile: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub profiles: Vec<Profile>,
    pub macros: Vec<Macro>,
    pub games: Vec<Game>,
    pub by_game: bool,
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
    fn sample(name: &str, changes: &[(usize, &str)], dpi: &[u16], hsv: [f32; 3]) -> Profile {
        let factory = ["Left click", "Right click", "Wheel click", "Back", "Forward", "DPI Shift", "DPI down", "DPI up", "Next profile", "Tilt right", "Tilt left"].map(String::from);
        let mut binds = [factory.clone(), factory];
        for &(b, a) in changes {
            binds[0][b] = a.into();
        }
        let light = Light { fx: Fx::Fixed, hsv, tenths: 30, bright: 100 };
        Profile { name: name.into(), binds, dpi: dpi.to_vec(), start: 0, shift: 0, rate: 1000, light: [light; 2] }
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
        self.binds[0].iter().any(|b| b == "Left click")
    }
}

impl Doc {
    pub fn sample() -> Doc {
        let presses = |s: &[&str]| s.iter().map(|s| s.strip_suffix(" ms").and_then(|n| n.parse().ok()).map_or_else(|| Step::Press((*s).into()), Step::Wait)).collect();
        Doc {
            profiles: vec![
                Profile::sample("Everyday", &[(4, "Copy"), (3, "Paste"), (9, "Next desktop"), (10, "Previous desktop")], &[800, 1200], [0.762, 0.595, 0.514]),
                Profile::sample("WuWa", &[(4, "Heal combo"), (3, "Quick swap")], &[800, 1600, 3200], [0.494, 0.8, 0.8]),
                Profile::sample("Minecraft", &[(2, "G-Shift")], &[400, 800, 1600], [0.305, 0.75, 0.75]),
            ],
            macros: vec![
                Macro { name: "Heal combo".into(), play: Play::Once, steps: presses(&["E", "40 ms", "Q", "120 ms", "Left click", "60 ms", "R", "35 ms", "Space"]) },
                Macro { name: "Quick swap".into(), play: Play::Held, steps: presses(&["2", "30 ms", "Left click", "90 ms", "1"]) },
            ],
            games: vec![Game { name: "Wuthering Waves".into(), class: "wuwa".into(), profile: 1 }, Game { name: "Minecraft".into(), class: "minecraft".into(), profile: 2 }],
            by_game: true,
        }
    }

    pub fn free_name(&self, base: &str, taken: impl Fn(&Doc, &str) -> bool) -> String {
        (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|n| !taken(self, n)).unwrap_or_default()
    }

    /// Takes a profile away; its games go back to the first one.
    pub fn remove_profile(&mut self, i: usize) {
        if self.profiles.len() < 2 {
            return;
        }
        self.profiles.remove(i);
        for g in &mut self.games {
            g.profile = if g.profile == i { 0 } else { g.profile - usize::from(g.profile > i) };
        }
    }

    /// Takes a macro away; buttons that played it are turned off.
    pub fn remove_macro(&mut self, i: usize) {
        let gone = self.macros.remove(i).name;
        for b in self.profiles.iter_mut().flat_map(|p| &mut p.binds).flatten().filter(|b| **b == gone) {
            *b = OFF.into();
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
        let mut p = Profile::sample("a", &[], &[400, 800, 1600], [0.0; 3]);
        (p.start, p.shift) = (1, 0);
        assert_eq!(p.move_level(1, 3200), 2);
        assert_eq!((p.dpi.as_slice(), p.start, p.shift), ([400, 1600, 3200].as_slice(), 2, 0));
        assert_eq!(p.move_level(2, 400), 2, "two levels are never the same");
        assert_eq!(p.dpi, [400, 1600, 3200]);
    }

    #[test]
    fn levels_come_and_go_but_one_always_stays() {
        let mut p = Profile::sample("a", &[], &[800], [0.0; 3]);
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
        assert_eq!(d.profiles[1].binds[0][4], OFF);
        d.remove_profile(1);
        assert_eq!(d.games.iter().map(|g| g.profile).collect::<Vec<_>>(), [0, 1]);
    }
}
