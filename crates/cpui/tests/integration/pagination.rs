//! Pagination: a controlled page, ends that disable, and the keyboard.

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Key, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Pages {
    page: usize,
    pages: usize,
    simple: bool,
    changes: usize,
}

impl App for Pages {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let pagination = ui.pagination(&mut self.page, self.pages);
        let pagination = if self.simple {
            pagination.simple()
        } else {
            pagination
        };
        if pagination.changed() {
            self.changes += 1;
        }
    }
}

fn pages(page: usize, pages: usize) -> Harness<Pages> {
    window(Pages {
        page,
        pages,
        ..Pages::default()
    })
}

fn simple(page: usize, pages: usize) -> Harness<Pages> {
    window(Pages {
        page,
        pages,
        simple: true,
        ..Pages::default()
    })
}

#[test]
fn a_pick_changes_the_page_once() {
    let mut harness = pages(0, 10);
    harness.click(Role::Button, "Page 3");
    assert_eq!((harness.app.page, harness.app.changes), (2, 1));
    // The frame after, and the current page, report nothing more.
    harness.frame();
    harness.click(Role::Button, "Page 3, current");
    assert_eq!(harness.app.changes, 1);
    harness.click(Role::Button, "Next page");
    harness.click(Role::Button, "Previous page");
    harness.click(Role::Button, "Previous page");
    assert_eq!((harness.app.page, harness.app.changes), (1, 4));
}

#[test]
fn the_ends_disable_and_a_page_past_the_end_shows_as_the_last() {
    let first = pages(0, 10);
    assert!(first.get(Role::Button, "Previous page").node.is_disabled());
    assert!(!first.get(Role::Button, "Next page").node.is_disabled());
    let last = pages(20, 10);
    assert!(last.get(Role::Button, "Next page").node.is_disabled());
    assert!(!last.get(Role::Button, "Previous page").node.is_disabled());
    assert_eq!(
        last.get(Role::Group, "Pagination").node.value(),
        Some("Page 10")
    );
}

#[test]
fn the_keyboard_stays_on_a_button_as_the_page_changes() {
    // The button of the page picked keeps the focus, though pages shift under the others.
    let mut harness = pages(5, 10);
    harness.click(Role::Button, "Page 7");
    harness.key(Key::Space);
    assert_eq!((harness.app.page, harness.app.changes), (6, 1));
    // The next button keeps it, and pages again.
    let mut harness = pages(0, 10);
    harness.click(Role::Button, "Next page");
    harness.key(Key::Space);
    assert_eq!(harness.app.page, 2);
    // At an end the button disables, and the focus moves to the page reached: Tab goes on from
    // there, rather than from a button that no longer takes it.
    let mut harness = pages(1, 10);
    harness.click(Role::Button, "Previous page");
    harness.key(Key::Tab);
    harness.key(Key::Space);
    assert_eq!(harness.app.page, 1);
    let mut harness = pages(8, 10);
    harness.click(Role::Button, "Next page");
    harness.hold_shift(true);
    harness.key(Key::Tab);
    harness.hold_shift(false);
    harness.key(Key::Space);
    assert_eq!(harness.app.page, 8);
    // The same in the simple form, where the other button takes the focus.
    let mut harness = simple(3, 5);
    harness.click(Role::Button, "Next page");
    harness.key(Key::Space);
    assert_eq!(harness.app.page, 3);
    let mut harness = simple(1, 2);
    harness.click(Role::Button, "Previous page");
    harness.key(Key::Space);
    assert_eq!(harness.app.page, 1);
}

#[test]
fn the_simple_form_shows_the_page_and_the_count() {
    let mut harness = simple(2, 5);
    harness.get(Role::Label, "3 / 5");
    assert_eq!(harness.all(Role::Button).len(), 2);
    harness.click(Role::Button, "Next page");
    assert_eq!((harness.app.page, harness.app.changes), (3, 1));
}
