//! What a button can send, as the mouse stores it: four bytes each, and their names.

use iced::keyboard::Modifiers;
use iced::keyboard::key::Code as K;

pub type Code = [u8; 4];

pub const OFF: Code = [0xff; 4];
pub const LEFT: Code = [0x80, 1, 0, 1];
pub const G_SHIFT: Code = own(0x0b);

const fn own(n: u8) -> Code {
    [0x90, n, 0xff, 0xff]
}
const fn mouse(mask: u8) -> Code {
    [0x80, 1, 0, mask]
}
pub const fn key(mods: u8, usage: u8) -> Code {
    [0x80, 2, mods, usage]
}
const fn media(n: u16) -> Code {
    [0x80, 3, (n >> 8) as u8, n as u8]
}
const CTRL: u8 = 1;
const WIN: u8 = 8;

/// Everything with a name of its own, by group.
pub const NAMED: [(&str, &[(&str, Code)]); 6] = [
    ("Mouse", &[("Left click", LEFT), ("Right click", mouse(2)), ("Wheel click", mouse(4)), ("Back", mouse(8)), ("Forward", mouse(16)), ("Scroll up", own(0x11)), ("Scroll down", own(0x10)), ("Tilt left", own(1)), ("Tilt right", own(2))]),
    ("DPI", &[("DPI up", own(3)), ("DPI down", own(4)), ("DPI Shift", own(7)), ("Cycle DPI", own(5)), ("Start DPI level", own(6))]),
    ("Profiles", &[("Next profile", own(8)), ("Previous profile", own(9)), ("Cycle profiles", own(0x0a)), ("G-Shift", G_SHIFT)]),
    (
        "Shortcuts",
        &[
            ("Copy", key(CTRL, 0x06)),
            ("Paste", key(CTRL, 0x19)),
            ("Cut", key(CTRL, 0x1b)),
            ("Undo", key(CTRL, 0x1d)),
            ("Select all", key(CTRL, 0x04)),
            ("Close tab", key(CTRL, 0x1a)),
            ("New tab", key(CTRL, 0x17)),
            ("Next desktop", key(WIN, 0x4f)),
            ("Previous desktop", key(WIN, 0x50)),
        ],
    ),
    ("Media", &[("Play or pause", media(0xcd)), ("Next track", media(0xb5)), ("Previous track", media(0xb6)), ("Stop", media(0xb7)), ("Volume up", media(0xe9)), ("Volume down", media(0xea)), ("Mute", media(0xe2))]),
    ("PC", &[("Brightness up", media(0x6f)), ("Brightness down", media(0x70)), ("Calculator", media(0x192)), ("Files", media(0x194)), ("Mail", media(0x18a)), ("Browser", media(0x223))]),
];

/// The keys: their number on a USB keyboard, their name on a US one, and the key as the window sees it.
const KEYS: [(u8, &str, K); 113] = [
    (0x28, "Enter", K::Enter),
    (0x29, "Escape", K::Escape),
    (0x2b, "Tab", K::Tab),
    (0x2c, "Space", K::Space),
    (0x2a, "Backspace", K::Backspace),
    (0x4c, "Delete", K::Delete),
    (0x49, "Insert", K::Insert),
    (0x4a, "Home", K::Home),
    (0x4d, "End", K::End),
    (0x4b, "Page up", K::PageUp),
    (0x4e, "Page down", K::PageDown),
    (0x52, "Up", K::ArrowUp),
    (0x51, "Down", K::ArrowDown),
    (0x50, "Left", K::ArrowLeft),
    (0x4f, "Right", K::ArrowRight),
    (0x39, "Caps Lock", K::CapsLock),
    (0x46, "Print screen", K::PrintScreen),
    (0x47, "Scroll Lock", K::ScrollLock),
    (0x48, "Pause", K::Pause),
    (0x65, "Menu", K::ContextMenu),
    (0x04, "A", K::KeyA),
    (0x05, "B", K::KeyB),
    (0x06, "C", K::KeyC),
    (0x07, "D", K::KeyD),
    (0x08, "E", K::KeyE),
    (0x09, "F", K::KeyF),
    (0x0a, "G", K::KeyG),
    (0x0b, "H", K::KeyH),
    (0x0c, "I", K::KeyI),
    (0x0d, "J", K::KeyJ),
    (0x0e, "K", K::KeyK),
    (0x0f, "L", K::KeyL),
    (0x10, "M", K::KeyM),
    (0x11, "N", K::KeyN),
    (0x12, "O", K::KeyO),
    (0x13, "P", K::KeyP),
    (0x14, "Q", K::KeyQ),
    (0x15, "R", K::KeyR),
    (0x16, "S", K::KeyS),
    (0x17, "T", K::KeyT),
    (0x18, "U", K::KeyU),
    (0x19, "V", K::KeyV),
    (0x1a, "W", K::KeyW),
    (0x1b, "X", K::KeyX),
    (0x1c, "Y", K::KeyY),
    (0x1d, "Z", K::KeyZ),
    (0x1e, "1", K::Digit1),
    (0x1f, "2", K::Digit2),
    (0x20, "3", K::Digit3),
    (0x21, "4", K::Digit4),
    (0x22, "5", K::Digit5),
    (0x23, "6", K::Digit6),
    (0x24, "7", K::Digit7),
    (0x25, "8", K::Digit8),
    (0x26, "9", K::Digit9),
    (0x27, "0", K::Digit0),
    (0x2d, "-", K::Minus),
    (0x2e, "=", K::Equal),
    (0x2f, "[", K::BracketLeft),
    (0x30, "]", K::BracketRight),
    (0x31, "\\", K::Backslash),
    (0x33, ";", K::Semicolon),
    (0x34, "'", K::Quote),
    (0x35, "`", K::Backquote),
    (0x36, ",", K::Comma),
    (0x37, ".", K::Period),
    (0x38, "/", K::Slash),
    (0x64, "< >", K::IntlBackslash),
    (0x3a, "F1", K::F1),
    (0x3b, "F2", K::F2),
    (0x3c, "F3", K::F3),
    (0x3d, "F4", K::F4),
    (0x3e, "F5", K::F5),
    (0x3f, "F6", K::F6),
    (0x40, "F7", K::F7),
    (0x41, "F8", K::F8),
    (0x42, "F9", K::F9),
    (0x43, "F10", K::F10),
    (0x44, "F11", K::F11),
    (0x45, "F12", K::F12),
    (0x68, "F13", K::F13),
    (0x69, "F14", K::F14),
    (0x6a, "F15", K::F15),
    (0x6b, "F16", K::F16),
    (0x6c, "F17", K::F17),
    (0x6d, "F18", K::F18),
    (0x6e, "F19", K::F19),
    (0x6f, "F20", K::F20),
    (0x70, "F21", K::F21),
    (0x71, "F22", K::F22),
    (0x72, "F23", K::F23),
    (0x73, "F24", K::F24),
    (0x53, "Num Lock", K::NumLock),
    (0x54, "Num /", K::NumpadDivide),
    (0x55, "Num *", K::NumpadMultiply),
    (0x56, "Num -", K::NumpadSubtract),
    (0x57, "Num +", K::NumpadAdd),
    (0x58, "Num Enter", K::NumpadEnter),
    (0x59, "Num 1", K::Numpad1),
    (0x5a, "Num 2", K::Numpad2),
    (0x5b, "Num 3", K::Numpad3),
    (0x5c, "Num 4", K::Numpad4),
    (0x5d, "Num 5", K::Numpad5),
    (0x5e, "Num 6", K::Numpad6),
    (0x5f, "Num 7", K::Numpad7),
    (0x60, "Num 8", K::Numpad8),
    (0x61, "Num 9", K::Numpad9),
    (0x62, "Num 0", K::Numpad0),
    (0x63, "Num .", K::NumpadDecimal),
    (0x67, "Num =", K::NumpadEqual),
    (0x85, "Num ,", K::NumpadComma),
    (0x87, "Ro", K::IntlRo),
    (0x89, "Yen", K::IntlYen),
];
/// Where each group of keys starts in the list above.
const KEY_GROUPS: [(&str, usize); 4] = [("Keys", 0), ("Letters and numbers", 20), ("F keys", 68), ("Number pad", 92)];

/// Ctrl, Shift, Alt and Win, left then right. The mouse keeps them as eight bits.
const MODS: [(&str, K); 8] = [
    ("Ctrl", K::ControlLeft),
    ("Shift", K::ShiftLeft),
    ("Alt", K::AltLeft),
    ("Win", K::SuperLeft),
    ("Right Ctrl", K::ControlRight),
    ("Right Shift", K::ShiftRight),
    ("Right Alt", K::AltRight),
    ("Right Win", K::SuperRight),
];

/// Every group of keys, with Ctrl and the like at the end of the first.
pub fn key_groups() -> impl Iterator<Item = (&'static str, Vec<Code>)> {
    KEY_GROUPS.iter().enumerate().map(|(i, &(name, from))| {
        let to = KEY_GROUPS.get(i + 1).map_or(KEYS.len(), |g| g.1);
        let mut all: Vec<Code> = KEYS[from..to].iter().map(|k| key(0, k.0)).collect();
        if i == 0 {
            all.extend((0..8).map(|b| key(1 << b, 0)));
        }
        (name, all)
    })
}

/// The code of a key on the keyboard, alone.
pub fn pressed(k: K) -> Option<Code> {
    KEYS.iter().find(|e| e.2 == k).map(|e| key(0, e.0)).or_else(|| MODS.iter().position(|m| m.1 == k).map(|i| key(1 << i, 0)))
}

pub fn mods(m: Modifiers) -> u8 {
    u8::from(m.control()) | u8::from(m.shift()) << 1 | u8::from(m.alt()) << 2 | u8::from(m.logo()) << 3
}

pub fn name(code: Code) -> String {
    if code == OFF {
        return crate::model::OFF.into();
    }
    if let Some(n) = NAMED.iter().flat_map(|g| g.1).find(|n| n.1 == code) {
        return n.0.into();
    }
    if let [0x80, 2, mods, usage] = code {
        let named = KEYS.iter().find(|k| k.0 == usage).map(|k| k.1.to_string());
        let mut all: Vec<String> = (0..8).filter(|b| mods >> b & 1 == 1).map(|b| MODS[b].0.to_string()).collect();
        all.extend(if usage == 0 { None } else { Some(named.unwrap_or_else(|| format!("Key {usage}"))) });
        return all.join(" ");
    }
    if let [0x80, 1, a, b] = code
        && (u16::from(a) << 8 | u16::from(b)).is_power_of_two()
    {
        return format!("Mouse button {}", (u16::from(a) << 8 | u16::from(b)).trailing_zeros() + 1);
    }
    format!("Code {:02X} {:02X} {:02X} {:02X}", code[0], code[1], code[2], code[3])
}

/// A short word beside a name: the keys behind a shortcut, or that it works while held.
pub fn hint(code: Code) -> String {
    match code {
        [0x80, 2, _, 0] | [0x90, 7 | 0x0b, ..] => "held".into(),
        [0x80, 2, mods, usage] if mods != 0 => {
            let k = KEYS.iter().find(|k| k.0 == usage).map_or("", |k| k.1);
            format!("{} {k}", (0..8).filter(|b| mods >> b & 1 == 1).map(|b| MODS[b].0).collect::<Vec<_>>().join(" "))
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_there_once_and_has_its_own_name() {
        let mut names: Vec<String> = key_groups().flat_map(|g| g.1).map(name).collect();
        names.extend(NAMED.iter().flat_map(|g| g.1).map(|n| n.0.to_string()));
        assert_eq!(names.len(), 121 + 40);
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all, "two things share a name");
        let mut usages: Vec<u8> = KEYS.iter().map(|k| k.0).collect();
        usages.sort_unstable();
        usages.dedup();
        assert_eq!(usages.len(), KEYS.len());
    }

    #[test]
    fn keys_and_combinations_read_like_people_say_them() {
        assert_eq!(pressed(K::KeyK), Some(key(0, 0x0e)));
        assert_eq!(name(key(mods(Modifiers::CTRL | Modifiers::SHIFT), 0x0e)), "Ctrl Shift K");
        assert_eq!(pressed(K::ShiftLeft).map(name).as_deref(), Some("Shift"));
        assert_eq!((name(key(CTRL, 0x06)), hint(key(CTRL, 0x06))), ("Copy".into(), "Ctrl C".into()));
        assert_eq!((name(own(0x0c)), name([0x80, 1, 0, 0x20])), ("Code 90 0C FF FF".into(), "Mouse button 6".into()));
    }
}
