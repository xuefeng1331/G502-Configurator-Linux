//! The icon in the bar, and its menu.

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, MenuItem, RadioGroup, RadioItem, StandardItem};

use crate::watch::Said;
use crate::worker::Line;

struct Tray {
    line: Line<Said>,
    /// The profiles that are on: their place on the mouse and their name.
    profiles: Vec<(usize, String)>,
    slot: usize,
    paused: bool,
}

pub struct Icon {
    handle: Handle<Tray>,
    now: (Vec<(usize, String)>, usize, bool),
}

impl Icon {
    pub fn new(line: Line<Said>) -> Option<Icon> {
        let tray = Tray { line, profiles: Vec::new(), slot: 0, paused: false };
        // At login the bar may come later than this.
        match tray.assume_sni_available(true).spawn() {
            Ok(handle) => Some(Icon { handle, now: (Vec::new(), 0, false) }),
            Err(e) => {
                eprintln!("g502: no icon in the bar: {e}");
                None
            }
        }
    }
    pub fn show(&mut self, profiles: Vec<(usize, String)>, slot: usize, paused: bool) {
        let new = (profiles, slot, paused);
        if new != self.now {
            self.now = new.clone();
            self.handle.update(|t| (t.profiles, t.slot, t.paused) = new);
        }
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        self.handle.shutdown().wait();
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "g502".into()
    }
    fn title(&self) -> String {
        "G502 Configurator".into()
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        [24, 48].map(|n| picture(n, if self.paused { 0.45 } else { 1.0 })).into()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        let now = self.profiles.iter().find(|p| p.0 == self.slot).map_or("Not plugged in", |p| &p.1);
        ksni::ToolTip { title: "G502 Configurator".into(), description: if self.paused { "Paused".into() } else { now.into() }, ..Default::default() }
    }
    fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
        self.line.send(Said::Open);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut all = vec![StandardItem { label: "Open G502 Configurator".into(), activate: Box::new(|t: &mut Tray, _| {
                t.line.send(Said::Open);
            }), ..Default::default() }.into(), MenuItem::Separator];
        if !self.profiles.is_empty() {
            all.push(
                RadioGroup {
                    selected: self.profiles.iter().position(|p| p.0 == self.slot).unwrap_or(0),
                    select: Box::new(|t: &mut Tray, i, _| {
                        if let Some(p) = t.profiles.get(i) {
                            t.line.send(Said::Pick(p.0));
                        }
                    }),
                    // An underscore marks a shortcut's letter there.
                    options: self.profiles.iter().map(|p| RadioItem { label: p.1.replace('_', "__"), ..Default::default() }).collect(),
                }
                .into(),
            );
            all.push(MenuItem::Separator);
        }
        all.push(CheckmarkItem { label: "Pause".into(), checked: self.paused, activate: Box::new(|t: &mut Tray, _| {
                t.line.send(Said::Pause);
            }), ..Default::default() }.into());
        all.push(StandardItem { label: "Quit".into(), activate: Box::new(|t: &mut Tray, _| {
                t.line.send(Said::Quit);
            }), ..Default::default() }.into());
        all
    }
}

fn picture(n: i32, alpha: f32) -> ksni::Icon {
    let all = image::load_from_memory(include_bytes!(env!("TRAY"))).expect("the picture is built in");
    let small = all.resize_exact(n as u32, n as u32, image::imageops::FilterType::Triangle).into_rgba8();
    let data = small.pixels().flat_map(|p| [(f32::from(p[3]) * alpha) as u8, p[0], p[1], p[2]]).collect();
    ksni::Icon { width: n, height: n, data }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_shape_on_nothing() {
        let (p, paused) = (picture(24, 1.0), picture(24, 0.45));
        let most = |i: &ksni::Icon| i.data.iter().step_by(4).copied().max().unwrap();
        assert_eq!((p.data.len(), p.data[0], most(&p)), (24 * 24 * 4, 0, 255));
        assert!(most(&paused) < 128, "it fades while paused");
    }
}
