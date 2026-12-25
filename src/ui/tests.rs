use super::*;
use crate::settings::releases;

mod bots;

fn app(size: Size) -> App {
    with(Settings::default(), size)
}
/// The app with the sample on its mouse. What it orders goes nowhere.
fn with(set: Settings, size: Size) -> App {
    let mut a = App::new(set, size, true);
    found(&mut a, crate::mouse::fake::memory(), 0);
    a.wait();
    a
}
fn found(a: &mut App, m: Memory, slot: usize) {
    let _ = a.update(Message::News(News::Found { memory: Arc::new(m), slot, level: 0, firmware: "U1".into(), backup: true }));
}
const USUAL: Size = Size::new(1240.0, 760.0);

impl App {
    fn middle(&self, id: Id) -> Point {
        let b = draw::bounds(&self.scene.hit(&id).unwrap_or_else(|| panic!("{id:?} isn't there")).shape);
        // A slanted button's middle can lie under its neighbour: take the free spot nearest to it.
        let spots = (1..20).flat_map(|x| (1..20).map(move |y| Point::new(b.x + b.width * x as f32 / 20.0, b.y + b.height * y as f32 / 20.0)));
        spots.filter(|&p| self.at(p) == Some(id)).min_by(|p, q| p.distance(b.center()).total_cmp(&q.distance(b.center()))).unwrap_or(b.center())
    }
    /// Draws what was changed by hand, and watches the loading screen to its end.
    fn wait(&mut self) {
        let mut now = Instant::now();
        now = now.max(self.motion.now.get());
        // It has no end while nothing is read.
        for _ in 0..80 {
            now += Duration::from_millis(50);
            let _ = self.update(Message::Frame(now));
            if !self.plays() && !self.motion.moving.get() {
                return;
            }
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
    fn typed_now(&self) -> Option<&str> {
        self.typing.as_ref().map(|t| t.1.as_str())
    }
    /// The words on the screen now.
    fn words(&self) -> Vec<&str> {
        self.scene.layers.iter().flatten().filter_map(|(_, op)| if let draw::Op::Words(w) = op { Some(w.s.as_str()) } else { None }).collect()
    }
    fn click_background(&mut self) {
        let p = Point::new(self.size.width - 30.0, 100.0);
        assert_eq!(self.at(p), None);
        let _ = self.update(Message::Press(None, p));
        let _ = self.update(Message::Release(None));
        self.wait();
    }
    fn bound(&self, b: u8) -> String {
        self.doc.profiles[self.cur].binds[self.bank][b as usize].name()
    }
}

#[test]
fn the_loading_screen_shows_what_is_really_read() {
    let mut a = App::new(Settings::default(), USUAL, true);
    let mut now = Instant::now();
    let mut go = |a: &mut App, ms: u64| {
        for _ in 0..ms / 10 {
            now += Duration::from_millis(10);
            let _ = a.update(Message::Frame(now));
        }
    };
    go(&mut a, 3000);
    assert!(a.words().contains(&"Finding your mouse"), "time alone gets it nowhere");
    let _ = a.update(Message::News(News::Read(5)));
    go(&mut a, 3000);
    assert!(a.words().contains(&"Reading profile 4") && !a.ready() && a.scene.hits.is_empty());
    // Pulled and plugged in again, it starts over.
    let _ = a.update(Message::News(News::Gone));
    go(&mut a, 100);
    assert!(a.words().contains(&"Plug in your G502 HERO") && !a.plays());
    let _ = a.update(Message::News(News::Read(1)));
    found(&mut a, crate::mouse::fake::memory(), 0);
    go(&mut a, 1000);
    assert!(a.plays() && !a.ready(), "read in no time, it can still be seen");
    go(&mut a, 1700);
    assert!(a.ready() && a.scene.hit(&Id::Menu(Menu::Dpi)).is_some());
    assert!(!a.words().iter().any(|w| w.starts_with("Reading") || *w == "Ready"));
    go(&mut a, 300);
    assert!(!a.plays());
    // Read again later, it doesn't come back.
    let _ = a.update(Message::News(News::Read(3)));
    assert!(a.ready() && !a.plays());
}

#[test]
fn a_click_ends_the_loading_screen_but_not_the_reading() {
    let mut a = App::new(Settings::default(), USUAL, true);
    let _ = a.update(Message::News(News::Read(5)));
    // Where the settings button will be.
    let _ = a.update(Message::Press(None, Point::new(1170.0, 36.0)));
    let _ = a.update(Message::Release(None));
    assert!(a.words().contains(&"Reading profile 4") && !a.ready() && a.page.is_none());
    found(&mut a, crate::mouse::fake::memory(), 0);
    assert!(a.ready() && !a.plays());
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
        let mut a = app(size);
        a.set.all_labels = true;
        for m in [Menu::Buttons, Menu::Lights, Menu::Dpi] {
            a.tap(Id::Menu(m));
        }
        let find = |f: fn(&Id) -> bool| a.scene.hits.iter().filter(move |h| f(&h.id)).map(|h| (h.id, draw::bounds(&h.shape))).collect::<Vec<_>>();
        let (tags, panels) = (find(|i| matches!(i, Id::Tag(_))), find(|i| matches!(i, Id::Panel(3..=5))));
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

#[test]
fn settings_are_a_popup_over_what_was_there() {
    for size in [SMALLEST, USUAL, Size::new(1111.0, 691.0), Size::new(1894.0, 1026.0)] {
        let mut a = app(size);
        for m in [Menu::Buttons, Menu::Lights, Menu::Dpi] {
            a.tap(Id::Menu(m));
        }
        let place = |a: &App, id: Id| a.scene.hits.iter().find(|h| h.id == id).map(|h| draw::bounds(&h.shape));
        let before = [Id::Button(0), Id::Panel(3), Id::Panel(4), Id::Panel(5)].map(|id| place(&a, id));
        a.tap(Id::Gear);
        assert_eq!([Id::Button(0), Id::Panel(3), Id::Panel(4), Id::Panel(5)].map(|id| place(&a, id)), before, "nothing makes room for it");
        let r = place(&a, Id::Panel(6)).unwrap();
        assert!(r.width < size.width / 2.0 && r.height < size.height * 0.6);
        for tab in 0..5 {
            a.tap(Id::Tab(tab));
            // What came after the popup's own surface lies on it.
            let from = a.scene.hits.iter().position(|h| h.id == Id::Panel(6)).unwrap();
            for h in &a.scene.hits[from..] {
                let b = draw::bounds(&h.shape);
                assert!(b.x >= r.x && b.y >= r.y && b.x + b.width <= r.x + r.width && b.y + b.height <= r.y + r.height, "{:?} leaves the popup at {size:?}", h.id);
            }
        }
        a.tap(Id::Gear);
        assert!(a.page.is_none(), "the button closes it too");
        a.tap(Id::Gear);
        let (doc, sel) = (a.doc.clone(), a.sel);
        let p = a.middle(Id::Rate(0));
        let _ = a.update(Message::Press(a.at(p), p));
        let _ = a.update(Message::Release(a.at(p)));
        assert_eq!((a.page, a.set.open.len(), a.sel), (None, 3, sel), "a click beside it only closes it");
        assert!(a.doc == doc);
    }
}

#[test]
fn every_button_and_label_picks_its_own_button() {
    let mut a = app(USUAL);
    a.set.all_labels = true;
    a.tap(Id::Menu(Menu::Buttons));
    for b in 0..11 {
        a.tap(Id::Tag(b));
        assert_eq!(a.sel, Some(b));
        a.sel = Some(0);
        a.hit_key(Named::Escape, Modifiers::empty());
        let p = a.middle(Id::Button(b));
        let hit = a.at(p);
        assert_eq!(hit, Some(Id::Button(b)));
        a.tap(Id::Button(b));
        assert_eq!((a.sel, a.set.open.as_slice()), (Some(b), &[Menu::Buttons][..]));
    }
}

#[test]
fn an_action_can_be_dragged_and_undone_and_the_last_left_click_stays() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Buttons));
    let old = a.bound(2);
    a.drag_to(Id::Act(3, 1), Id::Button(2));
    assert_eq!((a.bound(2).as_str(), a.sel, a.undo.len()), ("Paste", Some(2), 1));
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
    assert_eq!(a.typed_now(), Some("800"));
    let _ = a.update(Message::Typed("1a630".into()));
    assert_eq!(a.typed_now(), Some("1630"));
    let _ = a.update(Message::Named);
    assert_eq!((dpi(&a), a.level, a.undo.len()), (vec![1200, 1650], 1, 1), "snaps to 50 and stays in order");
    a.tap(Id::Level(0));
    a.tap(Id::Level(0));
    let _ = a.update(Message::Typed("400".into()));
    a.hit_key(Named::Escape, Modifiers::empty());
    assert_eq!((dpi(&a), a.set.open.len()), (vec![1200, 1650], 1), "Esc only leaves the field");
    a.tap(Id::Level(0));
    let _ = a.update(Message::Typed("1650".into()));
    a.tap(Id::Rate(0));
    assert!(dpi(&a) == [1200, 1650] && a.toast.is_some(), "two levels are never the same");
    a.tap(Id::Level(1));
    a.tap(Id::Level(1));
    let _ = a.update(Message::Typed("99999".into()));
    a.tap(Id::Rate(1));
    assert_eq!(dpi(&a), [1200, 25_600], "clicking elsewhere keeps it");
    a.drag_to(Id::Level(0), Id::Level(1));
    assert!(a.typing.is_none(), "a drag isn't a click");
}

#[test]
fn the_first_click_on_a_level_uses_it_and_the_second_types_in_it() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Dpi));
    let other = 1 - a.level;
    a.tap(Id::Level(other));
    assert_eq!((a.level, a.typed_now()), (other, None));
    let value = a.doc.profiles[a.cur].dpi[other].to_string();
    a.tap(Id::Level(other));
    assert_eq!(a.typed_now(), Some(value.as_str()));
    // With the keyboard too.
    a.hit_key(Named::Escape, Modifiers::empty());
    a.focus = Some(Id::Level(1 - other));
    a.hit_key(Named::Enter, Modifiers::empty());
    assert_eq!((a.level, a.typed_now()), (1 - other, None));
    a.hit_key(Named::Enter, Modifiers::empty());
    assert!(a.typed_now().is_some());

    // What's typed moves the level past the one that's clicked next: that one is still the one that was meant.
    a.hit_key(Named::Escape, Modifiers::empty());
    a.tap(Id::Level(0));
    if a.typed_now().is_none() {
        a.tap(Id::Level(0));
    }
    let _ = a.update(Message::Typed("6000".into()));
    let meant = a.doc.profiles[a.cur].dpi[1];
    let p = a.middle(Id::Level(1));
    let _ = a.update(Message::Press(Some(Id::Level(1)), p));
    let p = &a.doc.profiles[a.cur];
    assert_eq!((p.dpi[a.level], p.dpi[1]), (meant, 6000));
}

/// The same switch in the menu and in the settings pulled one animation back and forth for ever.
#[test]
fn a_switch_that_is_there_twice_comes_to_rest() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Buttons));
    a.tap(Id::Gear);
    a.tap(Id::Tab(1));
    assert!(a.words().iter().filter(|w| **w == "Show all labels").count() == 2 && !a.motion.moving.get());
}

#[test]
fn a_drag_that_ends_where_it_began_leaves_nothing_to_undo() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Lights));
    a.tap(Id::Fx(2));
    a.tap(Id::Bright);
    let (from, set, steps) = (a.middle(Id::Bright), a.doc.clone(), a.undo.len());
    let _ = a.update(Message::Press(Some(Id::Bright), from));
    let _ = a.update(Message::Drag(None, from + iced::Vector::new(40.0, 0.0)));
    assert!(a.doc != set);
    let _ = a.update(Message::Drag(None, from));
    let _ = a.update(Message::Release(None));
    assert_eq!((a.doc == set, a.undo.len()), (true, steps));
}

#[test]
fn a_new_macro_brought_back_is_the_chosen_one_again() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Macros));
    a.tap(Id::NewMacro);
    let new = a.mac;
    a.tap(Id::Undo);
    assert_ne!(a.mac, new);
    a.tap(Id::Redo);
    assert_eq!(a.mac, new);
}

#[test]
fn a_name_is_never_longer_than_the_mouse_keeps() {
    let mut a = app(USUAL);
    let _ = a.click(Id::Profile(a.cur));
    let _ = a.update(Message::Name("🐭".repeat(20)));
    a.close_popup();
    assert_eq!(a.doc.profiles[a.cur].name, "🐭".repeat(12));
    let _ = a.click(Id::Profile(a.cur));
    let _ = a.update(Message::Name("Tiếng Việt có dấu đây nhé".into()));
    a.tap(Id::Row(0));
    let d = &a.doc;
    assert_eq!((d.profiles[0].name.as_str(), d.profiles[a.cur].name.as_str()), ("Tiếng Việt có dấu đây nh", "Tiếng Việt có dấu đây 2"));
    let back = a.mem.clone().unwrap().with(d).unwrap().read(&d.macros);
    assert!(back.profiles.iter().zip(&d.profiles).all(|(p, q)| p.name == q.name));
}

#[test]
fn levels_do_not_come_from_where_they_were_last_time() {
    let mut a = app(USUAL);
    let x = |a: &App| a.scene.layers[3].iter().find_map(|(_, op)| if let draw::Op::Words(w) = op { (w.s == "6000").then_some(w.at.x) } else { None });
    a.tap(Id::Menu(Menu::Dpi));
    a.tap(Id::Menu(Menu::Dpi));
    a.edit(|d, p| d.profiles[p].dpi = vec![800, 6000]);
    let p = a.middle(Id::Menu(Menu::Dpi));
    let _ = a.update(Message::Press(Some(Id::Menu(Menu::Dpi)), p));
    let _ = a.update(Message::Release(Some(Id::Menu(Menu::Dpi))));
    let mut seen = Vec::new();
    for _ in 0..60 {
        let now = a.motion.now.get() + Duration::from_millis(10);
        let _ = a.update(Message::Frame(now));
        seen.extend(x(&a));
    }
    assert!(seen.len() > 10 && seen.windows(2).all(|w| (w[0] - w[1]).abs() < 0.1), "{seen:?}");
}

#[test]
fn a_button_still_flashes_after_a_hundred_changes() {
    let mut a = app(USUAL);
    for i in 0..101 {
        let _ = a.click(Id::Rate(i % 2));
    }
    assert_eq!(a.undo.len(), 100);
    a.sel = Some(4);
    let _ = a.bind(Some(4), Act::Code(codes::OFF));
    assert!(a.beat.bound.is_some_and(|b| b.0 == 4));
}

#[test]
fn a_message_makes_way_for_what_is_dragged() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Buttons));
    a.sel = None;
    a.tap(Id::Fold(0));
    let _ = a.click(Id::Act(0, 2));
    assert!(a.toast.is_some());
    a.drag_to(Id::Act(0, 2), Id::Lamp(0));
    assert!(a.toast.is_none());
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
    a.hit_key(Named::Escape, Modifiers::empty());
    assert!(a.page.is_none());
}

#[test]
fn a_new_version_marks_the_settings_until_whats_new_was_open() {
    let mut a = with(Settings { seen: "0.0.1".into(), ..Settings::default() }, USUAL);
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

#[test]
fn a_small_window_keeps_its_menus_on_start() {
    let open = vec![Menu::Buttons, Menu::Lights, Menu::Dpi];
    let mut a = with(Settings { open: open.clone(), ..Settings::default() }, USUAL);
    for _ in 0..3 {
        screen(&mut a, 900.0, 560.0);
    }
    assert_eq!(a.set.open, open);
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
    let mut a = App::new(Settings { ..Settings::default() }, USUAL, true);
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
    let [Order::Level(1), Order::Save(m)] = &all[..] else { panic!("{}", all.len()) };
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
    assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [Order::Select(1), Order::Level(_)]));
    a.tap(Id::Profile(0));
    assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [Order::Select(0), Order::Level(_), Order::Light(_)]), "with the colour that isn't saved yet");
    let _ = a.update(Message::News(News::Slot(2, 0)));
    assert_eq!((a.cur, heard.try_iter().count()), (2, 0), "the mouse's own button moves the tab");
    // A new profile isn't on the mouse yet, so it can't be chosen there.
    a.tap(Id::AddProfile);
    assert_eq!((a.doc.profiles[a.cur].slot, a.doc.profiles[a.cur].name.as_str(), heard.try_iter().count()), (3, "Profile 4", 0));
}

#[test]
fn the_chosen_dpi_level_is_the_one_the_mouse_uses() {
    let (mut a, heard, _ear) = wired();
    let orders = || heard.try_iter().collect::<Vec<_>>();
    a.tap(Id::Menu(Menu::Dpi));
    a.tap(Id::Level(1));
    assert!(matches!(orders()[..], [Order::Level(1)]), "a click changes it on the mouse");
    // The mouse's own DPI button moves the mark, and nothing is sent back.
    let _ = a.update(Message::News(News::Level(0)));
    assert_eq!((a.level, a.typing.is_none(), orders().len()), (0, true, 0));
    // A new level can't be used before it's stored.
    a.tap(Id::AddLevel);
    let new = a.level;
    assert_ne!(new, 0);
    assert_eq!(orders().len(), 0);
    a.a_second_later();
    let [Order::Save(m)] = &orders()[..] else { panic!() };
    let _ = a.update(Message::News(News::Saved(m.clone())));
    assert!(matches!(orders()[..], [Order::Level(n)] if n == new));
    // A change that isn't about DPI leaves the level alone.
    a.tap(Id::Rate(0));
    a.a_second_later();
    let [Order::Save(m)] = &orders()[..] else { panic!() };
    let _ = a.update(Message::News(News::Saved(m.clone())));
    assert_eq!(orders().len(), 0);
    // Each profile starts at its own level, and one chosen on the mouse at the mouse's.
    a.tap(Id::Profile(1));
    assert_eq!(a.level, a.doc.profiles[1].start);
    assert!(matches!(orders()[..], [Order::Select(1), Order::Level(n)] if n == a.level));
    let _ = a.update(Message::News(News::Slot(0, 1)));
    assert_eq!((a.cur, a.level, orders().len()), (0, 1, 0));
}

#[test]
fn a_level_being_dragged_is_not_taken_away() {
    let (mut a, heard, _ear) = wired();
    a.tap(Id::Menu(Menu::Dpi));
    let p = a.middle(Id::Level(1));
    let _ = a.update(Message::Press(Some(Id::Level(1)), p));
    let _ = a.update(Message::News(News::Level(0)));
    assert_eq!(a.level, 1);
    assert!(matches!(heard.try_iter().last(), Some(Order::Level(1))), "the mouse goes along instead");
}

#[test]
fn a_colour_can_be_typed_or_mixed_for_each_light() {
    let mut a = app(USUAL);
    a.tap(Id::Lamp(0));
    let rgb = |a: &App, z: usize| rgb_of(a.doc.profiles[a.cur].light[z].hsv);
    let dpi = rgb(&a, 1);
    a.tap(Id::Hex);
    let _ = a.update(Message::Typed("#ff8000".into()));
    assert_eq!((a.typed_now(), rgb(&a, 0), rgb(&a, 1)), (Some("FF8000"), [255, 128, 0], dpi), "shown at once, and only on the logo");
    let _ = a.update(Message::Typed("0f8".into()));
    let _ = a.update(Message::Named);
    assert_eq!((a.typing.is_none(), rgb(&a, 0)), (true, [0, 255, 136]));
    a.wait();
    a.tap(Id::Hex);
    let _ = a.update(Message::Typed("12".into()));
    a.tap(Id::Zone(0));
    assert_eq!(rgb(&a, 0), [0, 255, 136]);
    assert!(a.toast.is_some());
    // Both lights take the colour that's shown.
    let undo = a.undo.len();
    a.drag_to(Id::Rgb(2), Id::Hex);
    assert_eq!((rgb(&a, 0), rgb(&a, 1), a.undo.len()), ([0, 255, 255], [0, 255, 255], undo + 1));
    a.focus = Some(Id::Rgb(0));
    a.hit_key(Named::ArrowRight, Modifiers::empty());
    assert_eq!(rgb(&a, 1), [1, 255, 255]);
    // Black and back: the board doesn't lose its place.
    let hue = a.light().hsv[0];
    a.paint([0, 0, 0]);
    assert_eq!((rgb(&a, 0), a.light().hsv[0]), ([0, 0, 0], hue));
}

#[test]
fn the_lights_menu_holds_everything_it_shows() {
    for size in [SMALLEST, USUAL, Size::new(1111.0, 691.0), Size::new(1894.0, 1026.0)] {
        for strip in [false, true] {
            for fx in 0..Fx::ALL.len() {
                let mut a = app(size);
                a.tap(Id::Menu(Menu::Lights));
                if strip {
                    a.tap(Id::Menu(Menu::Dpi));
                }
                a.tap(Id::Fx(fx));
                let all: Vec<_> = a.scene.hits.iter().map(|h| (h.id, draw::bounds(&h.shape))).collect();
                let panel = all.iter().find(|h| h.0 == Id::Panel(4)).unwrap().1;
                let parts: Vec<_> = all.iter().filter(|h| matches!(h.0, Id::Fx(_) | Id::Board | Id::Hue | Id::Hex | Id::Rgb(_) | Id::Speed | Id::Bright)).collect();
                for (i, (id, r)) in parts.iter().enumerate() {
                    assert!(r.y >= panel.y && r.y + r.height <= panel.y + panel.height, "{id:?} leaves the menu at {size:?}, {strip}, {fx}");
                    for (other, q) in &parts[i + 1..] {
                        assert!(r.shrink(0.5).intersection(&q.shrink(0.5)).is_none(), "{id:?} over {other:?} at {size:?}, {strip}, {fx}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_click_on_the_background_lets_go_of_the_button() {
    let mut a = app(USUAL);
    a.tap(Id::Button(4));
    assert!(a.scene.hit(&Id::Tag(4)).is_some());
    a.click_background();
    assert_eq!((a.sel, a.set.open.as_slice()), (None, &[Menu::Buttons][..]), "the menu stays");
    assert!(a.scene.hit(&Id::Tag(4)).is_none() && a.scene.hit(&Id::Capture).is_none() && a.words().contains(&"Choose a button"));
    let doc = a.doc.clone();
    a.fold = Some(3);
    a.wait();
    a.tap(Id::Act(3, 1));
    assert!(a.doc == doc && a.toast.is_some());
    a.drag_to(Id::Act(3, 1), Id::Button(5));
    assert_eq!((a.sel, a.bound(5).as_str()), (Some(5), "Paste"));
}

#[test]
fn a_menu_can_be_used_while_it_opens_and_not_while_it_closes() {
    let mut a = app(USUAL);
    let mut now = a.motion.now.get();
    let mut go = |a: &mut App, ms: u64| {
        now = now.max(a.motion.now.get()) + Duration::from_millis(ms);
        let _ = a.update(Message::Frame(now));
    };
    let press = |a: &mut App, id: Id| {
        let p = a.middle(id);
        let _ = a.update(Message::Press(Some(id), p));
        let _ = a.update(Message::Release(Some(id)));
    };
    press(&mut a, Id::Menu(Menu::Dpi));
    go(&mut a, 16);
    assert!(a.motion.moving.get() && a.scene.hit(&Id::Level(1)).is_some(), "it can be used at once");
    assert!(!a.words().contains(&"25600"), "the far end isn't uncovered yet");
    go(&mut a, 900);
    assert!(!a.motion.moving.get() && a.words().contains(&"25600"));

    // Another one takes its place. Only the new one answers, and the old words don't stay under the new ones.
    press(&mut a, Id::Menu(Menu::Games));
    go(&mut a, 16);
    assert!(a.scene.hit(&Id::AddGame).is_some() && a.scene.hit(&Id::Level(1)).is_none());
    go(&mut a, 150);
    assert!(!a.words().contains(&"25600"));
    go(&mut a, 900);

    press(&mut a, Id::Menu(Menu::Games));
    go(&mut a, 30);
    assert!(a.motion.moving.get() && a.scene.hit(&Id::AddGame).is_none(), "on its way out it's only a picture");
    go(&mut a, 900);
    assert!(!a.words().contains(&"Add a game") && !a.motion.moving.get());
}

#[test]
fn pointing_at_a_control_only_changes_its_colour() {
    let look = |a: &App| -> (Vec<String>, Vec<String>) {
        let ops = a.scene.layers.iter().flatten().map(|(_, op)| match op {
            draw::Op::Fill(s, c) => (format!("{s:?}"), format!("{c:?}")),
            draw::Op::Line(s, w, c, _) => (format!("{s:?} {w}"), format!("{c:?}")),
            draw::Op::Words(w) => (w.s.clone(), String::new()),
            _ => Default::default(),
        });
        ops.unzip()
    };
    let mut a = app(USUAL);
    a.tap(Id::Gear);
    let _ = a.update(Message::Hover(None));
    a.wait();
    let rest = look(&a);
    for id in [Id::Menu(Menu::Dpi), Id::Gear, Id::Profile(1), Id::AddProfile, Id::Accent(1), Id::Tab(2), Id::Size(0)] {
        let _ = a.update(Message::Hover(Some(id)));
        for ms in [30, 200] {
            let _ = a.update(Message::Frame(a.motion.now.get() + Duration::from_millis(ms)));
            let now = look(&a);
            assert_eq!(now.0, rest.0, "{id:?}");
            assert!(now.1 != rest.1 || id == Id::Gear, "{id:?} shows it's pointed at");
        }
        let _ = a.update(Message::Hover(None));
        a.wait();
    }
}

#[test]
fn a_label_waits_until_the_pointer_rests_and_leaves_in_one_piece() {
    let mut a = app(USUAL);
    a.wait();
    let mut now = a.motion.now.get();
    let mut go = |a: &mut App, ms: u64| {
        now += Duration::from_millis(ms);
        let _ = a.update(Message::Frame(now));
    };
    let drawn = |a: &App| a.scene.layers[2].len();
    for b in (0..11).chain((0..11).rev()) {
        let _ = a.update(Message::Hover(Some(Id::Button(b))));
        for _ in 0..4 {
            go(&mut a, 15);
            assert_eq!(drawn(&a), 0, "passing over {b} draws nothing");
        }
    }
    for b in 0..11 {
        let _ = a.update(Message::Hover(Some(Id::Button(b))));
        for _ in 0..60 {
            go(&mut a, 10);
            let ops = &a.scene.layers[2];
            let right = ops.iter().filter_map(|(_, op)| if let draw::Op::Fill(s, _) = op { Some(draw::bounds(s)) } else { None }).map(|r| r.x + r.width).fold(0.0, f32::max);
            for (_, op) in ops {
                if let draw::Op::Words(w) = op {
                    assert!(w.at.x + draw::width(&w.s, w.size, w.font) <= right, "{} sticks out of its plate", w.s);
                }
            }
        }
        assert!(a.scene.hit(&Id::Tag(b)).is_some() && !a.motion.moving.get());
        let lines = |a: &App| a.scene.layers[2].iter().filter_map(|(_, op)| if let draw::Op::Line(s, ..) = op { Some(format!("{s:?}")) } else { None }).collect::<Vec<_>>();
        let whole = lines(&a);
        let _ = a.update(Message::Hover(None));
        go(&mut a, 30);
        assert!(lines(&a) == whole && a.scene.hit(&Id::Tag(b)).is_none(), "it only fades");
        go(&mut a, 100);
        assert_eq!(drawn(&a), 0, "and is gone");
    }
}

#[test]
fn without_animations_everything_is_there_at_once() {
    let mut a = with(Settings { animate: false, ..Settings::default() }, USUAL);
    for (id, word) in [(Id::Menu(Menu::Dpi), "25600"), (Id::Menu(Menu::Games), "Add a game"), (Id::Gear, "Highlight"), (Id::Tab(4), "Version")] {
        let p = a.middle(id);
        let _ = a.update(Message::Press(Some(id), p));
        let _ = a.update(Message::Release(Some(id)));
        assert!(a.words().contains(&word) && !a.motion.moving.get(), "{id:?}");
    }
    assert!(!a.words().contains(&"25600") && !a.words().contains(&"Highlight"));
    // Nor is there a loading screen.
    let mut a = App::new(Settings { animate: false, ..Settings::default() }, USUAL, true);
    found(&mut a, crate::mouse::fake::memory(), 0);
    assert!(a.ready() && !a.plays());
}

#[test]
fn the_mouse_answers_to_what_happens() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Buttons));
    let _ = a.update(Message::Hover(Some(Id::Button(10))));
    let s = a.stage();
    assert!(s.tilt == 1.0 && s.parts[2].light == 1.0 && s.parts[4].tint == 1.0 && !s.open);
    a.tap(Id::Fold(0));
    let from = a.scene.hits.iter().find(|h| matches!(h.id, Id::Act(0, _))).map(|h| h.id).unwrap();
    let (p, q) = (a.middle(from), a.middle(Id::Button(5)));
    let _ = a.update(Message::Press(Some(from), p));
    let _ = a.update(Message::Drag(Some(Id::Button(5)), q));
    assert!(a.stage().open && a.stage().parts[5].tint == 1.0);
    let _ = a.update(Message::Release(Some(Id::Button(5))));
    assert!(!a.stage().open && a.beat.bound.is_some_and(|b| b.0 == 5 && b.1 == q));
    assert!(a.stage().saving, "the cable is busy until it's saved");
    a.tap(Id::Profile(1));
    assert!(a.beat.profile.is_some());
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
    let mut a = App::new(Settings { open: vec![Menu::Buttons], ..Settings::default() }, USUAL, true);
    a.wait();
    let ids = |a: &App| a.scene.hits.iter().map(|h| h.id).collect::<Vec<_>>();
    assert_eq!(ids(&a), []);
    let _ = a.update(Message::News(News::Locked));
    a.wait();
    assert_eq!(ids(&a), [Id::Gear, Id::CopyCommand]);
    assert!(App::command().contains("046d") && !App::command().contains('\n'));
    found(&mut a, crate::mouse::fake::memory(), 1);
    a.wait();
    assert!(a.scene.hit(&Id::Capture).is_some() && a.cur == 1);
}

#[test]
fn a_button_starts_an_app_or_a_command() {
    let mut a = app(USUAL);
    a.tap(Id::Button(5));
    let g = a.groups().iter().position(|g| g.0 == "Apps and commands").unwrap();
    let _ = a.click(Id::Act(g, 0));
    let Some(Popup::Run(5, _)) = a.popup else { panic!("{:?}", a.popup) };
    a.popup = Some(Popup::Run(5, ["Discord", "Disks", "Files"].map(|n| (n.to_string(), format!("run-{n}"))).into()));
    assert_eq!(a.rows(), ["Discord", "Disks", "Files"]);
    let _ = a.update(Message::Name("dis".into()));
    assert_eq!(a.rows(), ["Discord", "Disks", "Run “dis”"]);
    // Enter takes the first; then it asks, as nothing runs it yet.
    let _ = a.update(Message::Named);
    assert_eq!((&a.doc.profiles[0].binds[0][5], &a.popup), (&Act::Run("Discord".into(), "run-Discord".into()), &Some(Popup::Background)));
    a.wait();
    a.tap(Id::Row(1));
    assert!(!a.set.background);
    // A command of one's own, which may be longer than a name.
    let line = "notify-send hello 'a long line with many words'";
    let _ = a.click(Id::Act(g, 1));
    a.popup = Some(Popup::Run(5, vec![("Hello".into(), "x".into())]));
    let _ = a.update(Message::Name(line.into()));
    a.wait();
    a.tap(Id::Row(0));
    assert_eq!(a.doc.profiles[0].binds[0][5], Act::Run(line.into(), line.into()));
    a.wait();
    a.tap(Id::Row(0));
    assert!(a.set.background && a.popup.is_none());
    assert_eq!(a.groups()[g].1.len(), 2, "it can go on another button too");
    // It's gone from the mouse's own point of view, and undone like anything else.
    let stored = a.mem.clone().unwrap().with(&a.doc).unwrap().read(&[]);
    assert_eq!(stored.profiles[0].binds[0][5], Act::Code(codes::OFF));
    a.tap(Id::Undo);
    a.tap(Id::Undo);
    assert_ne!(a.bound(5), line);
}

#[test]
fn an_app_named_like_what_is_typed_and_the_typed_line_are_two_rows() {
    let mut a = app(USUAL);
    a.popup = Some(Popup::Run(5, vec![("Run “x”".into(), "app".into())]));
    let _ = a.update(Message::Name("x".into()));
    a.wait();
    a.tap(Id::Row(1));
    assert_eq!(a.doc.profiles[0].binds[0][5], Act::Run("x".into(), "x".into()));
}

#[test]
fn what_needs_the_background_part_asks_for_it_once() {
    let mut a = app(USUAL);
    a.tap(Id::Menu(Menu::Lights));
    let _ = a.click(Id::Fx(5));
    a.wait();
    if a.popup.is_none() {
        assert!(!crate::follow::has("parec"));
        return;
    }
    assert!(a.words().contains(&"That needs the app to keep running"));
    a.tap(Id::Row(0));
    assert!(a.set.background && a.light().fx == Fx::Music);
    let _ = a.click(Id::Fx(4));
    assert!(a.popup.is_none());
    // It can be turned off in the settings, and what starts at login goes with it.
    a.tap(Id::Gear);
    a.tap(Id::Tab(1));
    a.tap(Id::Login);
    a.tap(Id::Background);
    assert!(!a.set.background && !a.set.login && a.scene.hit(&Id::Login).is_none());
    // Resetting the looks doesn't stop it.
    (a.set.background, a.set.accent) = (true, 2);
    let _ = a.click(Id::Reset);
    assert!(a.set.background && a.set.accent == 0);
}

#[test]
fn a_profile_from_a_file_is_one_undo_step() {
    let mut a = app(USUAL);
    let file = crate::setup::write(&a.doc, 1);
    let before = a.doc.clone();
    a.tap(Id::Profile(2));
    let _ = a.update(Message::Loaded(2, None));
    assert!(a.doc == before && a.toast.is_none());
    let _ = a.update(Message::Loaded(2, Some(Ok(file))));
    assert_eq!((a.doc.profiles[2].name.as_str(), a.doc.profiles[2].slot, a.cur), ("WuWa", 2, 2));
    a.wait();
    a.tap(Id::Undo);
    assert!(a.doc == before);
    let _ = a.update(Message::Loaded(2, Some(Ok("[]".into()))));
    assert!(a.doc == before && a.toast.is_some());
    a.tap(Id::Profile(2));
    assert_eq!(a.rows(), ["Copy profile", "Save to a file", "Load from a file", "Delete profile"]);
}

#[test]
fn commands_come_back_with_the_mouse_unless_everything_was_put_back() {
    let mut a = app(USUAL);
    let run = Act::Run("Discord".into(), "discord".into());
    let act = run.clone();
    a.edit(|d, _| d.profiles[0].binds[0][5] = act);
    let m = a.mem.clone().unwrap().with(&a.doc).unwrap();
    a.kept = State::of(&a.doc);
    a.mem = None;
    found(&mut a, m.clone(), 0);
    assert_eq!(a.doc.profiles[0].binds[0][5], run);
    (a.reload, a.mem) = (true, None);
    found(&mut a, m, 0);
    assert_eq!(a.doc.profiles[0].binds[0][5], Act::Code(codes::OFF));
    assert!(a.dirty.is_some(), "so the app forgets them too");
}
