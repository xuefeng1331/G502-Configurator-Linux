//! A profile in a file of its own, with the macros it plays.

use serde::{Deserialize, Serialize};

use crate::codes;
use crate::model::{Act, DOUBLE, DPI_MAX, DPI_MIN, Doc, MAX_LEVELS, Macro, Profile, RATES, step_dpi};

#[derive(Serialize, Deserialize)]
struct Setup {
    g502: u32,
    profile: Profile,
    macros: Vec<Macro>,
}

pub fn write(doc: &Doc, i: usize) -> String {
    let profile = doc.profiles[i].clone();
    let plays = |m: &&Macro| profile.binds.iter().flatten().any(|a| *a == Act::Macro(m.name.clone()));
    let macros = doc.macros.iter().filter(plays).cloned().collect();
    serde_json::to_string_pretty(&Setup { g502: 1, profile, macros }).unwrap_or_default()
}

/// Puts a profile from a file in the place of one that's there, and says how many commands were left out:
/// the file may be someone else's, and theirs aren't run here.
pub fn read(text: &str, doc: &mut Doc, i: usize) -> Result<usize, String> {
    let not_ours = "That file has no profile for this app";
    let Setup { g502: 1, mut profile, macros } = serde_json::from_str(text).map_err(|_| not_ours)? else { return Err("That file is from a newer version of this app".into()) };
    let mut new = doc.clone();
    let mut left = 0;
    for m in macros {
        let old = m.name.clone();
        if new.find_macro(&old).as_ref() == Some(&m) {
            continue;
        }
        let base = if old.trim().is_empty() { "Macro" } else { old.trim() };
        let name = new.free_name(base, |d, n| d.find_macro(n).is_some());
        for a in profile.binds.iter_mut().flatten().filter(|a| **a == Act::Macro(old.clone())) {
            // Marked, so a later macro with the old name doesn't take it.
            *a = Act::Run("\0".into(), name.clone());
        }
        new.macros.push(Macro { name, ..m });
    }
    for a in profile.binds.iter_mut().flatten() {
        *a = match std::mem::replace(a, Act::Code(codes::OFF)) {
            Act::Run(mark, name) if mark == "\0" => Act::Macro(name),
            Act::Run(..) => {
                left += 1;
                continue;
            }
            Act::Macro(m) if m != DOUBLE && new.find_macro(&m).is_none() => continue,
            // Its place in another mouse's memory means nothing here.
            Act::Code([0, ..]) => continue,
            a => a,
        };
    }
    let p = &mut profile;
    if !p.can_click() {
        return Err("That profile has no Left click".into());
    }
    let (start, shift) = (p.dpi.get(p.start).copied(), p.dpi.get(p.shift).copied());
    p.dpi.retain(|v| (DPI_MIN..=DPI_MAX).contains(v));
    p.dpi.iter_mut().for_each(|v| *v = step_dpi(f32::from(*v)));
    p.dpi.sort_unstable();
    p.dpi.dedup();
    p.dpi.truncate(MAX_LEVELS);
    if p.dpi.is_empty() || !RATES.contains(&p.rate) || p.light.iter().any(|l| l.hsv.iter().any(|v| !(0.0..=1.0).contains(v))) {
        return Err(not_ours.into());
    }
    let find = |v: Option<u16>| p.dpi.iter().position(|&d| Some(d) == v).unwrap_or(0);
    (p.start, p.shift) = (find(start), find(shift));
    for l in &mut p.light {
        (l.tenths, l.bright) = (l.tenths.clamp(10, 200), l.bright.clamp(1, 100));
    }
    p.name = p.name.chars().filter(|c| !c.is_control()).take(24).collect();
    p.slot = doc.profiles[i].slot;
    if p.name.trim().is_empty() {
        p.name = Profile::unnamed(p.slot);
    }
    new.profiles[i] = profile;
    *doc = new;
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_comes_back_with_its_macros_and_only_once() {
        let doc = Doc::sample();
        let file = write(&doc, 1);
        let mut same = doc.clone();
        assert_eq!(read(&file, &mut same, 0), Ok(0));
        assert_eq!((same.macros.len(), same.profiles[0].slot, &same.profiles[0].binds), (2, 0, &doc.profiles[1].binds));
        let mut bare = Doc::plain();
        read(&file, &mut bare, 0).unwrap();
        assert_eq!((&bare.macros, bare.profiles[0].name.as_str()), (&doc.macros, "WuWa"));
        // Another macro already has that name.
        let mut taken = doc.clone();
        taken.macros[0].steps.clear();
        read(&file, &mut taken, 0).unwrap();
        assert_eq!(taken.profiles[0].binds[0][4], Act::Macro("Heal combo 2".into()));
        assert_eq!(taken.profiles[1].binds[0][4], Act::Macro("Heal combo".into()));
    }

    #[test]
    fn a_strange_file_changes_nothing_or_is_put_right() {
        let mut doc = Doc::sample();
        doc.profiles[0].binds[1][5] = Act::Run("Bad".into(), "rm x".into());
        let file = write(&doc, 0);
        let mut to = Doc::sample();
        assert_eq!(read(&file, &mut to, 2), Ok(1), "someone else's commands aren't taken over");
        assert_eq!(to.profiles[2].binds[1][5], Act::Code(codes::OFF));
        for bad in ["", "{}", &file.replace("\"g502\": 1", "\"g502\": 2"), &file.replace("\"rate\": 1000", "\"rate\": 0"), &file.replace("800", "0").replace("1200", "60000")] {
            let mut same = Doc::sample();
            assert!(read(bad, &mut same, 0).is_err(), "{bad}");
            assert!(same == Doc::sample());
        }
        let mut doc = Doc::sample();
        doc.profiles[0].binds[0][0] = Act::Code(codes::OFF);
        assert!(read(&write(&doc, 0), &mut to, 0).is_err(), "without a left click");
        doc = Doc::sample();
        (doc.profiles[0].start, doc.profiles[0].light[0].tenths, doc.profiles[0].name) = (77, 9999, "x".repeat(99));
        read(&write(&doc, 0), &mut to, 0).unwrap();
        let p = &to.profiles[0];
        assert_eq!((p.start, p.light[0].tenths, p.name.len()), (0, 200, 24));
    }
}
