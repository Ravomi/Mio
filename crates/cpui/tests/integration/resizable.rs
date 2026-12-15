//! Split panes.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Key, Ui};
use cpui_test::Harness;

struct Page {
    size: f32,
    vertical: bool,
    second: u32,
    sized_second: bool,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let vertical = self.vertical;
        let panes = ui.resizable(&mut self.size).min(100).max(400);
        let panes = if vertical { panes.vertical() } else { panes };
        let panes = if self.sized_second {
            panes.size_second().min_rest(250)
        } else {
            panes
        };
        let rest = panes.first(|ui| {
            ui.button("左");
        });
        // Declared in turn, so both can borrow the app's state.
        self.second += rest.second(|ui| {
            ui.button("右");
            1
        });
    }
}

fn page(vertical: bool) -> Harness<Page> {
    let app = Page {
        size: 200.0,
        vertical,
        second: 0,
        sized_second: false,
    };
    sized(app, 600.0, 400.0)
}

/// Top left corners of the two buttons and the divider.
fn places(harness: &Harness<Page>) -> [(f64, f64); 3] {
    let at = |role, label: Option<&str>| {
        let node = match label {
            Some(label) => harness.get(role, label).node,
            None => harness.only(role).node,
        };
        let b = node.bounds().unwrap();
        (b.x0, b.y0)
    };
    [
        at(Role::Button, Some("左")),
        at(Role::Splitter, None),
        at(Role::Button, Some("右")),
    ]
}

/// Drags the divider to `x`.
fn drag(harness: &mut Harness<Page>, x: f32) {
    let bar = harness.only(Role::Splitter).center();
    harness.press_at(bar);
    harness.move_to((x, bar.1));
    harness.release();
    harness.frame();
}

#[test]
fn panes_sit_on_either_side_of_the_divider() {
    let harness = page(false);
    let [left, bar, right] = places(&harness);
    assert_eq!((left.0, bar.0, right.0), (0.0, 200.0, 205.0));
    assert!(harness.app.second > 0);
    let bar = harness.only(Role::Splitter).node;
    assert_eq!(
        bar.bounds().unwrap().y1,
        400.0,
        "the handle is as tall as the panes"
    );
    let range = (bar.min_numeric_value(), bar.max_numeric_value());
    assert_eq!(
        (bar.numeric_value(), range),
        (Some(200.0), (Some(100.0), Some(400.0)))
    );

    let harness = page(true);
    let [top, bar, bottom] = places(&harness);
    assert_eq!((top.1, bar.1, bottom.1), (0.0, 200.0, 205.0));
}

#[test]
fn dragging_the_divider_resizes_within_the_limits() {
    let mut harness = page(false);
    drag(&mut harness, 302.5);
    assert_eq!(
        harness.app.size, 300.0,
        "the handle's center follows the pointer"
    );
    assert_eq!(places(&harness)[2].0, 305.0);
    harness.move_to((150.0, 50.0));
    assert_eq!(harness.app.size, 300.0);
}

#[test]
fn the_limits_hold_and_leave_room_for_the_second_pane() {
    let mut harness = page(false);
    drag(&mut harness, 10.0);
    assert_eq!(harness.app.size, 100.0, "not below the minimum");
    drag(&mut harness, 590.0);
    assert_eq!(harness.app.size, 400.0, "not above the maximum");
    // The second pane keeps its minimum in a 300 wide window; the caller's value is unchanged.
    let app = Page {
        size: 400.0,
        vertical: false,
        second: 0,
        sized_second: false,
    };
    let harness = sized(app, 300.0, 200.0);
    assert_eq!(places(&harness)[1].0, 195.0);
    assert_eq!(harness.app.size, 400.0);
}

#[test]
fn the_keyboard_moves_a_focused_divider() {
    let mut harness = page(false);
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    harness.key(Key::Right);
    assert_eq!(harness.app.size, 216.0);
    harness.key(Key::Left);
    harness.key(Key::Left);
    assert_eq!(harness.app.size, 184.0);
    harness.key(Key::Home);
    assert_eq!(harness.app.size, 100.0);
    harness.key(Key::End);
    assert_eq!(harness.app.size, 400.0);
}

#[test]
fn the_second_pane_can_be_the_sized_one() {
    let mut harness = page(false);
    harness.app.sized_second = true;
    harness.frame();
    // 200 for the second pane of 600, and the divider before it.
    assert_eq!(places(&harness)[2].0, 400.0);
    drag(&mut harness, 347.5);
    assert_eq!((harness.app.size, places(&harness)[2].0), (250.0, 350.0));
    // The press focused the divider.
    harness.key(Key::Left);
    assert_eq!(
        harness.app.size, 266.0,
        "the divider moves the way of the arrow"
    );
    drag(&mut harness, 10.0);
    assert_eq!(
        harness.app.size, 345.0,
        "the first pane keeps its own minimum"
    );
}

/// Later widgets do not fall into the split.
#[test]
fn a_split_without_a_second_pane_still_closes() {
    struct Half(f32);
    impl App for Half {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.column().w(300).h(100).children(|ui| {
                let _ = ui.resizable(&mut self.0).first(|ui| {
                    ui.button("内");
                });
            });
            ui.button("外");
        }
    }
    let harness = sized(Half(120.0), 400.0, 300.0);
    let outside = harness.get(Role::Button, "外").node.bounds().unwrap();
    assert_eq!((outside.x0, outside.y0), (0.0, 100.0));
}

/// The ring shows only when the divider is reached from the keyboard.
#[test]
fn a_divider_focused_from_the_keyboard_shows_the_focus_ring() {
    let mut harness = page(false);
    // Beside the 1 px line at 202, inside the 5 px grab area that starts at 200.
    let beside = |harness: &Harness<Page>| {
        let image = harness.snapshot();
        image.pixels[(100 * image.width + 200) as usize]
    };
    let plain = beside(&harness);
    harness.click_at(harness.only(Role::Splitter).center());
    harness.move_to((500.0, 300.0));
    assert_eq!(beside(&harness), plain, "no ring after a click");
    let mut harness = page(false);
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    assert_ne!(beside(&harness), plain);
}
