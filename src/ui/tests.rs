use super::*;
use crate::settings::releases;

fn app(size: Size) -> App {
    App::new(Settings { moves: Moves::Less, ..Settings::default() }, size)
}
const USUAL: Size = Size::new(1240.0, 760.0);

impl App {
    fn middle(&self, id: Id) -> Point {
        let b = draw::bounds(&self.scene.hit(&id).unwrap_or_else(|| panic!("{id:?} isn't there")).shape);
        // A slanted button's middle can lie under its neighbour: take the free spot nearest to it.
        let spots = (1..20).flat_map(|x| (1..20).map(move |y| Point::new(b.x + b.width * x as f32 / 20.0, b.y + b.height * y as f32 / 20.0)));
        spots.filter(|&p| self.at(p) == Some(id)).min_by(|p, q| p.distance(b.center()).total_cmp(&q.distance(b.center()))).unwrap_or(b.center())
    }
    /// Lets everything that moves arrive.
    fn wait(&mut self) {
        for _ in 0..2 {
            let _ = self.update(Message::Frame(self.motion.now.get() + Duration::from_secs(1)));
        }
    }
    fn at(&self, p: Point) -> Option<Id> {
        self.scene.at(p).map(|h| h.id)
    }
    /// A real press and release where the thing is.
    fn tap(&mut self, id: Id) {
        let p = self.middle(id);
        assert_eq!(self.at(p), Some(id), "something lies over it");
        let _ = self.update(Message::Press(Some(id), p));
        let _ = self.update(Message::Release(Some(id)));
        self.wait();
    }
    fn drag_to(&mut self, from: Id, to: Id) {
        let (a, b) = (self.middle(from), self.middle(to));
        let _ = self.update(Message::Press(Some(from), a));
        for i in 1..=5 {
            let p = a + (b - a) * (i as f32 / 5.0);
            let over = self.at(p);
            let _ = self.update(Message::Drag(over, p));
        }
        let over = self.at(b);
        let _ = self.update(Message::Release(over));
    }
    fn hit_key(&mut self, k: Named, m: Modifiers) {
        let _ = self.update(Message::Key(Key::Named(k), m, false));
        self.wait();
    }
    fn bound(&self, b: u8) -> &str {
        &self.doc.profiles[self.cur].binds[self.bank][b as usize]
    }
}

#[test]
fn it_starts_with_only_the_mouse() {
    let mut a = app(USUAL);
    a.wait();
    assert!(a.set.open.is_empty() && !a.set.all_labels);
    assert_eq!(a.at(Point::new(200.0, 400.0)), None);
    assert!(!a.scene.hits.iter().any(|h| matches!(h.id, Id::Tag(_) | Id::Panel(_))));
    for m in Menu::ALL {
        assert!(a.scene.hit(&Id::Menu(m)).is_some());
    }
}

#[test]
fn nothing_overlaps_with_everything_open_at_any_size() {
    for size in [SMALLEST, USUAL, Size::new(1515.0, 820.0), Size::new(1894.0, 1026.0), Size::new(1100.0, 1400.0)] {
        for page in [false, true] {
            let mut a = app(size);
            a.set.all_labels = true;
            for m in [Menu::Buttons, Menu::Lights, Menu::Dpi] {
                a.tap(Id::Menu(m));
            }
            if page {
                a.tap(Id::Gear);
            }
            let find = |f: fn(&Id) -> bool| a.scene.hits.iter().filter(move |h| f(&h.id)).map(|h| (h.id, draw::bounds(&h.shape))).collect::<Vec<_>>();
            let (tags, panels) = (find(|i| matches!(i, Id::Tag(_))), find(|i| matches!(i, Id::Panel(3..=6))));
            assert_eq!(tags.len(), 11);
            let all = [tags, panels].concat();
            for (i, a) in all.iter().enumerate() {
                assert!(a.1.x >= 0.0 && a.1.y >= 70.0 && a.1.x + a.1.width <= size.width && a.1.y + a.1.height <= size.height, "{a:?} leaves {size:?}");
                for b in &all[i + 1..] {
                    assert!(a.1.shrink(1.0).intersection(&b.1.shrink(1.0)).is_none(), "{a:?} over {b:?} at {size:?}");
                }
            }
        }
    }
}

#[test]
fn every_button_and_label_picks_its_own_button() {
    let mut a = app(USUAL);
    a.set.all_labels = true;
    a.tap(Id::Menu(Menu::Buttons));
    for b in 0..11 {
        a.tap(Id::Tag(b));
        assert_eq!(a.sel, b);
        a.sel = 0;
        a.hit_key(Named::Escape, Modifiers::empty());
        let p = a.middle(Id::Button(b));
        let hit = a.at(p);
        assert_eq!(hit, Some(Id::Button(b)));
        a.tap(Id::Button(b));
        assert_eq!((a.sel, a.set.open.as_slice()), (b, &[Menu::Buttons][..]));
    }
}

#[test]
fn an_action_can_be_dragged_and_undone_and_the_last_left_click_stays() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Buttons));
    let old = a.bound(2).to_string();
    a.drag_to(Id::Act(3, 1), Id::Button(2));
    assert_eq!((a.bound(2), a.sel, a.undo.len()), ("Paste", 2, 1));
    let _ = a.update(Message::Key(Key::Character("z".into()), Modifiers::CTRL, false));
    assert_eq!(a.bound(2), old);
    let _ = a.update(Message::Key(Key::Character("z".into()), Modifiers::CTRL | Modifiers::SHIFT, false));
    assert_eq!(a.bound(2), "Paste");
    a.tap(Id::Button(0));
    a.fold = Some(3);
    a.wait();
    a.tap(Id::Act(3, 1));
    assert_eq!(a.bound(0), "Left click");
    assert!(a.toast.is_some());
}

#[test]
fn one_drag_on_a_slider_is_one_undo_step() {
    let mut a = app(USUAL);
    a.wait();
    a.tap(Id::Lamp(0));
    assert_eq!(a.zone, 1);
    let before = a.light();
    a.drag_to(Id::Board, Id::Hue);
    assert_ne!(a.light(), before);
    assert_eq!(a.undo.len(), 1);
    a.tap(Id::Menu(Menu::Dpi));
    a.drag_to(Id::Level(0), Id::Rate(0));
    assert_eq!(a.undo.len(), 2);
    a.tap(Id::Undo);
    a.tap(Id::Undo);
    assert_eq!(a.light(), before);
    assert_eq!(a.doc, Doc::sample());
}

#[test]
fn a_dpi_level_can_be_typed() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Dpi));
    let dpi = |a: &App| a.doc.profiles[a.cur].dpi.clone();
    a.tap(Id::Level(0));
    assert_eq!(a.typing.as_deref(), Some("800"));
    let _ = a.update(Message::Dpi("1a630".into()));
    assert_eq!(a.typing.as_deref(), Some("1630"));
    let _ = a.update(Message::Named);
    assert_eq!((dpi(&a), a.level, a.undo.len()), (vec![1200, 1650], 1, 1), "snaps to 50 and stays in order");
    a.tap(Id::Level(0));
    let _ = a.update(Message::Dpi("400".into()));
    a.hit_key(Named::Escape, Modifiers::empty());
    assert_eq!((dpi(&a), a.set.open.len()), (vec![1200, 1650], 1), "Esc only leaves the field");
    a.tap(Id::Level(0));
    let _ = a.update(Message::Dpi("1650".into()));
    a.tap(Id::Rate(0));
    assert!(dpi(&a) == [1200, 1650] && a.toast.is_some(), "two levels are never the same");
    a.tap(Id::Level(1));
    let _ = a.update(Message::Dpi("99999".into()));
    a.tap(Id::Rate(1));
    assert_eq!(dpi(&a), [1200, 25_600], "clicking elsewhere keeps it");
    a.drag_to(Id::Level(0), Id::Level(1));
    assert!(a.typing.is_none(), "a drag isn't a click");
}

#[test]
fn bottom_menus_take_turns_and_escape_closes_the_last() {
    let mut a = app(USUAL);
    for m in [Menu::Lights, Menu::Dpi, Menu::Macros, Menu::Games] {
        a.tap(Id::Menu(m));
    }
    assert_eq!(a.set.open, [Menu::Lights, Menu::Games]);
    let _ = a.update(Message::Search("vol".into()));
    a.tap(Id::Gear);
    a.hit_key(Named::Escape, Modifiers::empty());
    assert!(a.page.is_none() && a.search == "vol");
    a.hit_key(Named::Escape, Modifiers::empty());
    assert_eq!((a.search.as_str(), a.set.open.len()), ("", 2));
    a.hit_key(Named::Escape, Modifiers::empty());
    assert_eq!(a.set.open, [Menu::Lights]);
}

#[test]
fn settings_change_the_bar_and_come_back() {
    let mut a = app(USUAL);
    a.tap(Id::Gear);
    a.tap(Id::Tab(1));
    a.tap(Id::Bar(Menu::Macros));
    assert!(a.scene.hit(&Id::Menu(Menu::Macros)).is_none());
    a.tap(Id::Tab(3));
    a.tap(Id::Reset);
    assert!(a.scene.hit(&Id::Menu(Menu::Macros)).is_some());
    a.tap(Id::Menu(Menu::Lights));
    assert!(a.page.is_none() && a.set.open == [Menu::Lights]);
}

#[test]
fn a_new_version_marks_the_settings_until_whats_new_was_open() {
    let mut a = App::new(Settings { seen: "0.0.1".into(), moves: Moves::Less, ..Settings::default() }, USUAL);
    a.tap(Id::Gear);
    assert_eq!((a.page, a.set.seen.as_str()), (Some(2), VERSION));
    assert_eq!(releases()[0].version, VERSION);
}

#[test]
fn the_keyboard_reaches_everything() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Lights));
    let mut seen = Vec::new();
    for _ in 0..a.scene.hits.len() {
        a.hit_key(Named::Tab, Modifiers::empty());
        seen.extend(a.focus);
    }
    for id in [Id::Gear, Id::Fx(3), Id::Board, Id::Button(7), Id::Menu(Menu::Games), Id::Profile(1)] {
        assert!(seen.contains(&id), "{id:?}");
    }
    a.focus = Some(Id::Fx(3));
    a.hit_key(Named::Enter, Modifiers::empty());
    assert_eq!(a.light().fx, Fx::Cycle);
}

#[test]
fn a_small_window_draws_smaller_instead_of_cutting() {
    let mut a = app(USUAL);
    a.set.size = 125;
    let _ = a.update(Message::Window(Size::new(1894.0, 1026.0)));
    assert_eq!(a.scale, 1.25);
    let _ = a.update(Message::Window(Size::new(947.0, 1026.0)));
    assert!(947.0 / a.scale >= SMALLEST.width);
}

#[test]
fn recording_takes_keys_and_escape_ends_it() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Macros));
    a.tap(Id::NewMacro);
    a.tap(Id::Record);
    let _ = a.update(Message::Key(Key::Character("a".into()), Modifiers::empty(), false));
    let _ = a.update(Message::Key(Key::Character("a".into()), Modifiers::empty(), true));
    let _ = a.update(Message::Key(Key::Character("b".into()), Modifiers::empty(), false));
    a.hit_key(Named::Escape, Modifiers::empty());
    let steps = &a.doc.macros[a.mac].steps;
    assert!(matches!(&steps[..], [Step::Press(a), Step::Wait(_), Step::Press(b)] if a == "A" && b == "B"), "{steps:?}");
    assert!(a.recording.is_none() && a.set.open == [Menu::Macros]);
}
