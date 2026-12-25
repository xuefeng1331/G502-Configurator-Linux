use super::*;
use crate::settings::releases;

fn app(size: Size) -> App {
    with(Settings { moves: Moves::Less, ..Settings::default() }, size)
}
/// The app with the sample on its mouse. What it orders goes nowhere.
fn with(set: Settings, size: Size) -> App {
    let mut a = App::new(set, size, true);
    found(&mut a, crate::mouse::fake::memory(), 0);
    a
}
fn found(a: &mut App, m: Memory, slot: usize) {
    let _ = a.update(Message::News(News::Found { memory: Arc::new(m), slot, firmware: "U1".into(), backup: true }));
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
        let _ = self.update(Message::Key(Key::Named(k), m, false, None));
        self.wait();
    }
    fn bound(&self, b: u8) -> String {
        self.doc.profiles[self.cur].binds[self.bank][b as usize].name()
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
    let old = a.bound(2);
    a.drag_to(Id::Act(3, 1), Id::Button(2));
    assert_eq!((a.bound(2).as_str(), a.sel, a.undo.len()), ("Paste", 2, 1));
    let _ = a.update(Message::Key(Key::Character("z".into()), Modifiers::CTRL, false, None));
    assert_eq!(a.bound(2), old);
    let _ = a.update(Message::Key(Key::Character("z".into()), Modifiers::CTRL | Modifiers::SHIFT, false, None));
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
    let (before, doc) = (a.light(), a.doc.clone());
    a.drag_to(Id::Board, Id::Hue);
    assert_ne!(a.light(), before);
    assert_eq!(a.undo.len(), 1);
    a.tap(Id::Menu(Menu::Dpi));
    a.drag_to(Id::Level(0), Id::Rate(0));
    assert_eq!(a.undo.len(), 2);
    a.tap(Id::Undo);
    a.tap(Id::Undo);
    assert_eq!(a.light(), before);
    assert_eq!(a.doc, doc);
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
    a.tap(Id::Tab(4));
    a.tap(Id::Reset);
    assert!(a.scene.hit(&Id::Menu(Menu::Macros)).is_some());
    a.tap(Id::Menu(Menu::Lights));
    assert!(a.page.is_none() && a.set.open == [Menu::Lights]);
}

#[test]
fn a_new_version_marks_the_settings_until_whats_new_was_open() {
    let mut a = with(Settings { seen: "0.0.1".into(), moves: Moves::Less, ..Settings::default() }, USUAL);
    a.tap(Id::Gear);
    assert_eq!((a.page, a.set.seen.as_str()), (Some(NEWS_TAB), VERSION));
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

/// The window at a size on the screen, as iced tells it: divided by the scale the app chose.
fn screen(a: &mut App, w: f32, h: f32) {
    let _ = a.update(Message::Resized(Size::new(w / a.scale, h / a.scale)));
}

#[test]
fn a_small_window_draws_smaller_instead_of_cutting() {
    let mut a = app(USUAL);
    a.set.size = 125;
    screen(&mut a, 1894.0, 1026.0);
    assert_eq!(a.scale, 1.25);
    screen(&mut a, 947.0, 1026.0);
    assert!(947.0 / a.scale >= SMALLEST.width);
}

#[test]
fn the_scale_settles_at_every_window_size() {
    let mut a = app(USUAL);
    for size in [80, 100, 125] {
        a.set.size = size;
        for w in 660..1920 {
            let h = w as f32 * 0.62;
            screen(&mut a, w as f32, h);
            let first = a.scale;
            for _ in 0..3 {
                screen(&mut a, w as f32, h);
                assert_eq!(a.scale, first, "{w} wide at {size}%");
            }
        }
    }
}

/// A key going down, as the window hears it.
fn down(a: &mut App, k: Physical, m: Modifiers) {
    let _ = a.update(Message::Key(Key::Unidentified, m, false, Some(k)));
}

#[test]
fn recording_keeps_what_was_held_and_undoes_in_one_go() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Macros));
    a.tap(Id::NewMacro);
    let undo = a.undo.len();
    a.tap(Id::Record);
    let _ = a.update(Message::KeyUp(Physical::Enter));
    down(&mut a, Physical::ShiftLeft, Modifiers::empty());
    down(&mut a, Physical::KeyA, Modifiers::SHIFT);
    let _ = a.update(Message::Key(Key::Unidentified, Modifiers::SHIFT, true, Some(Physical::KeyA)));
    let _ = a.update(Message::KeyUp(Physical::KeyA));
    down(&mut a, Physical::KeyB, Modifiers::SHIFT);
    a.hit_key(Named::Escape, Modifiers::empty());
    let names: Vec<String> = a.doc.macros[a.mac].steps.iter().filter(|s| !matches!(s, Step::Wait(_))).map(Step::name).collect();
    assert_eq!(names, ["Hold Shift", "A", "Hold B", "Release Shift", "Release B"], "nothing stays down");
    assert!(a.recording.is_none() && a.set.open == [Menu::Macros]);
    assert_eq!(a.undo.len(), undo + 1);
    a.tap(Id::Undo);
    assert!(a.doc.macros[a.mac].steps.is_empty());
}

#[test]
fn any_key_or_shortcut_can_go_on_a_button_or_into_a_macro() {
    let mut a = app(USUAL);
    a.tap(Id::Button(4));
    a.tap(Id::Capture);
    down(&mut a, Physical::ControlLeft, Modifiers::empty());
    down(&mut a, Physical::KeyK, Modifiers::CTRL | Modifiers::SHIFT);
    let _ = a.update(Message::KeyUp(Physical::ControlLeft));
    assert_eq!((a.bound(4).as_str(), a.capture), ("Ctrl Shift K", None));
    a.wait();
    a.tap(Id::Capture);
    down(&mut a, Physical::AltLeft, Modifiers::empty());
    let _ = a.update(Message::KeyUp(Physical::AltLeft));
    assert_eq!(a.bound(4), "Alt");
    a.wait();
    a.tap(Id::Capture);
    a.hit_key(Named::Escape, Modifiers::empty());
    assert_eq!((a.bound(4).as_str(), a.capture, a.set.open.len()), ("Alt", None, 1));
    a.tap(Id::Menu(Menu::Macros));
    let n = a.doc.macros[0].steps.len();
    a.scroll.insert(STEPS, f32::MAX);
    a.wait();
    a.tap(Id::AddStep);
    a.tap(Id::Row(0));
    down(&mut a, Physical::F5, Modifiers::empty());
    assert_eq!(a.doc.macros[0].steps[n..], [Step::Press(codes::key(0, 0x3e), TAP)]);
}

/// The app, and what it orders.
fn wired() -> (App, std::sync::mpsc::Receiver<Order>, std::os::unix::net::UnixStream) {
    let mut a = App::new(Settings { moves: Moves::Less, ..Settings::default() }, USUAL, true);
    let (orders, heard, ear) = Orders::new().unwrap();
    let _ = a.update(Message::News(News::Ready(orders)));
    found(&mut a, crate::mouse::fake::memory(), 0);
    a.wait();
    assert_eq!(heard.try_iter().count(), 0, "finding a mouse changes nothing on it");
    (a, heard, ear)
}
impl App {
    fn a_second_later(&mut self) {
        self.dirty = self.dirty.map(|d| d - Duration::from_secs(1));
        let _ = self.update(Message::Tick);
    }
}

#[test]
fn a_change_saves_itself_once_it_has_settled() {
    let (mut a, heard, _ear) = wired();
    a.tap(Id::Menu(Menu::Dpi));
    let p = a.middle(Id::Level(0));
    let _ = a.update(Message::Press(Some(Id::Level(0)), p));
    let _ = a.update(Message::Drag(None, p + iced::Vector::new(200.0, 0.0)));
    a.a_second_later();
    assert_eq!(heard.try_iter().count(), 0, "not in the middle of a drag");
    let _ = a.update(Message::Release(None));
    let _ = a.update(Message::Tick);
    assert_eq!((heard.try_iter().count(), a.status().0), (1, "Saving"));
    let to = a.mem.clone().unwrap().with(&a.doc).unwrap();
    // A change made meanwhile waits its turn.
    a.tap(Id::Rate(0));
    a.a_second_later();
    assert_eq!(heard.try_iter().count(), 0);
    let _ = a.update(Message::News(News::Saved(Arc::new(to))));
    a.a_second_later();
    let all: Vec<Order> = heard.try_iter().collect();
    let [Order::Save(m)] = &all[..] else { panic!("{}", all.len()) };
    let _ = a.update(Message::News(News::Saved(m.clone())));
    assert_eq!((a.status().0, m.read(&a.doc.macros).profiles[0].rate), ("Saved", 125));
    a.tap(Id::Undo);
    a.tap(Id::Redo);
    a.a_second_later();
    assert_eq!((heard.try_iter().count(), a.status().0), (0, "Saved"), "back to what's there: nothing to write");
}

#[test]
fn lights_and_profiles_show_on_the_mouse_at_once() {
    let (mut a, heard, _ear) = wired();
    a.tap(Id::Lamp(0));
    a.tap(Id::Fx(3));
    assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [Order::Light([[3, ..], [1, ..]])]));
    a.tap(Id::Profile(1));
    assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [Order::Select(1)]));
    a.tap(Id::Profile(0));
    assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [Order::Select(0), Order::Light(_)]), "with the colour that isn't saved yet");
    let _ = a.update(Message::News(News::Slot(2)));
    assert_eq!((a.cur, heard.try_iter().count()), (2, 0), "the mouse's own button moves the tab");
    // A new profile isn't on the mouse yet, so it can't be chosen there.
    a.tap(Id::AddProfile);
    assert_eq!((a.doc.profiles[a.cur].slot, a.doc.profiles[a.cur].name.as_str(), heard.try_iter().count()), (3, "Profile 4", 0));
}

#[test]
fn changes_made_while_unplugged_are_kept() {
    let (mut a, heard, _ear) = wired();
    let _ = a.update(Message::News(News::Gone));
    a.tap(Id::Menu(Menu::Dpi));
    a.tap(Id::Rate(1));
    a.a_second_later();
    assert_eq!((heard.try_iter().count(), a.status().0), (0, "Unplugged"));
    found(&mut a, crate::mouse::fake::memory(), 0);
    let _ = a.update(Message::Tick);
    assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [Order::Save(_)]));
    // Pulled while it saved: the mouse holds half of it, and the other half follows.
    let _ = a.update(Message::News(News::Gone));
    let mut half = crate::mouse::fake::memory();
    half.sectors[2][0] = 8;
    found(&mut a, half, 0);
    a.a_second_later();
    assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [Order::Save(_)]));
    assert_eq!(a.doc.profiles[0].rate, 250);
    // Another program's change is taken over.
    let mut d = Doc::sample();
    d.profiles[0].rate = 500;
    let other = crate::mouse::fake::memory().with(&d).unwrap();
    let _ = a.update(Message::News(News::Failed("x".into())));
    assert_eq!(a.status(), ("Not saved", true));
    found(&mut a, other, 0);
    assert_eq!((a.doc.profiles[0].rate, a.undo.len(), a.status().0), (500, 0, "Saved"));
}

#[test]
fn restoring_everything_asks_first_and_shows_whats_there() {
    let (mut a, heard, _ear) = wired();
    a.tap(Id::Gear);
    a.tap(Id::Tab(2));
    a.tap(Id::Original);
    a.tap(Id::Factory);
    a.tap(Id::Original);
    assert_eq!(heard.try_iter().filter(|o| matches!(o, Order::Restore)).count(), 0, "a click elsewhere takes it back");
    assert_eq!(a.doc.profiles[0].dpi.len(), 4);
    a.tap(Id::Original);
    assert!(matches!(heard.try_iter().last(), Some(Order::Restore)));
    let there = Arc::new(crate::mouse::fake::memory());
    let _ = a.update(Message::News(News::Saved(there.clone())));
    found(&mut a, (*there).clone(), 0);
    assert_eq!((a.doc.profiles[0].dpi.len(), a.status().0), (2, "Saved"));
}

#[test]
fn games_bring_their_profile_and_leaving_goes_back() {
    let (mut a, heard, _ear) = wired();
    let front = |a: &mut App, c: &str| drop(a.update(Message::News(News::Front(c.into()))));
    for (class, cur) in [("kitty", 0), ("wuwa", 1), ("g502", 1), ("minecraft", 2), ("kitty", 0), ("wuwa", 1)] {
        front(&mut a, class);
        assert_eq!(a.cur, cur, "{class}");
    }
    assert_eq!(heard.try_iter().filter(|o| matches!(o, Order::Select(_))).count(), 4);
    a.doc.by_game = false;
    front(&mut a, "kitty");
    assert_eq!(a.cur, 1);
}

#[test]
fn without_a_mouse_there_is_only_a_word_about_it() {
    let mut a = App::new(Settings { moves: Moves::Less, open: vec![Menu::Buttons], ..Settings::default() }, USUAL, true);
    a.wait();
    let ids = |a: &App| a.scene.hits.iter().map(|h| h.id).collect::<Vec<_>>();
    assert_eq!(ids(&a), [Id::Gear]);
    let _ = a.update(Message::News(News::Locked));
    a.wait();
    assert_eq!(ids(&a), [Id::Gear, Id::CopyCommand]);
    assert!(App::command().contains("046d") && !App::command().contains('\n'));
    found(&mut a, crate::mouse::fake::memory(), 1);
    a.wait();
    assert!(a.scene.hit(&Id::Capture).is_some() && a.cur == 1);
}
