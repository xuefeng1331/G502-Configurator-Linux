//! The icon in the bar, and its menu.

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, MenuItem, RadioGroup, RadioItem, StandardItem};

use crate::picture::inside;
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

/// A mouse with corners, seen from above: white with a dark edge, for light and dark bars.
fn picture(n: i32, alpha: f32) -> ksni::Icon {
    let form = |grow: f32| [(9.0, 1.5), (15.0, 1.5), (19.0, 6.0), (20.0, 13.0), (17.5, 20.0), (14.0, 22.5), (10.0, 22.5), (4.0, 18.5), (5.5, 13.0), (4.5, 6.0)].map(|(x, y): (f32, f32)| iced::Point::new(12.0 + (x - 12.0) * grow, 12.0 + (y - 12.0) * grow));
    let (edge, body) = (form(1.0), form(0.84));
    let wheel = |p: iced::Point| (p.x - 12.0).abs() < 1.3 && (4.5..10.0).contains(&p.y);
    let mut data = Vec::with_capacity((n * n * 4) as usize);
    for i in 0..n * n {
        // Sixteen looks at each pixel make the edges smooth.
        let (mut some, mut white) = (0.0, 0.0);
        for s in 0..16 {
            let at = |v: i32, s: i32| (v as f32 + (s as f32 + 0.5) / 4.0) * 24.0 / n as f32;
            let p = iced::Point::new(at(i % n, s % 4), at(i / n, s / 4));
            if inside(&edge, p) {
                some += 1.0;
                white += f32::from(u8::from(inside(&body, p) && !wheel(p)));
            }
        }
        let v = if some > 0.0 { 24.0 + 220.0 * white / some } else { 0.0 };
        data.extend([some / 16.0 * 255.0 * alpha, v, v, v].map(|v| v as u8));
    }
    ksni::Icon { width: n, height: n, data }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_shape_on_nothing() {
        let p = picture(24, 1.0);
        let at = |x: usize, y: usize| &p.data[(y * 24 + x) * 4..][..4];
        assert_eq!((p.data.len(), at(0, 0)), (24 * 24 * 4, &[0, 0, 0, 0][..]));
        assert_eq!(at(12, 16), [255, 244, 244, 244]);
        assert_eq!(at(12, 7), [255, 24, 24, 24], "the wheel");
    }
}
