//! Menu bar.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Key, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Editor {
    open: Vec<&'static str>,
    chosen: Option<&'static str>,
}

impl App for Editor {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.open.clear();
        ui.menu_bar().children(|ui| {
            for (menu, items) in [
                ("File", ["New", "Open"]),
                ("Edit", ["Undo", "Redo"]),
                ("Help", ["About", "Docs"]),
            ] {
                let shown = ui.menu(menu).children(|ui| {
                    for item in items {
                        if ui.menu_item(item).clicked() {
                            self.chosen = Some(item);
                        }
                    }
                });
                if shown.is_some() {
                    self.open.push(menu);
                }
            }
        });
        ui.column().p(20).children(|ui| {
            ui.text("Document");
        });
    }
}

fn editor() -> Harness<Editor> {
    sized(Editor::default(), 500.0, 300.0)
}

#[test]
fn clicking_a_title_opens_its_menu_and_choosing_closes_it() {
    let mut harness = editor();
    assert!(harness.app.open.is_empty());
    harness.click(Role::MenuItem, "File");
    assert_eq!(harness.app.open, ["File"]);
    assert_eq!(
        harness.get(Role::MenuItem, "File").node.is_expanded(),
        Some(true)
    );
    assert!(!harness.all(Role::MenuBar).is_empty());
    harness.click(Role::MenuItem, "Open");
    assert_eq!(harness.app.chosen, Some("Open"));
    harness.frame();
    assert!(
        harness.app.open.is_empty(),
        "closes after an item is chosen"
    );
}

#[test]
fn hovering_another_title_switches_only_while_a_menu_is_open() {
    let mut harness = editor();
    harness.hover(Role::MenuItem, "Edit");
    harness.frame();
    assert!(
        harness.app.open.is_empty(),
        "hover opens nothing while no menu is open"
    );
    harness.click(Role::MenuItem, "File");
    harness.hover(Role::MenuItem, "Edit");
    harness.frame();
    assert_eq!(harness.app.open, ["Edit"]);
    harness.hover(Role::MenuItem, "Help");
    harness.frame();
    assert_eq!(harness.app.open, ["Help"]);
    harness.click(Role::MenuItem, "Help");
    assert!(harness.app.open.is_empty());
}

#[test]
fn clicking_another_title_directly_opens_it() {
    let mut harness = editor();
    harness.click(Role::MenuItem, "File");
    // A click without prior hover (touch, fast click) switches menus.
    let at = harness.get(Role::MenuItem, "Help").center();
    harness.click_at(at);
    assert_eq!(harness.app.open, ["Help"]);
}

#[test]
fn left_and_right_move_between_menus_and_wrap() {
    let mut harness = editor();
    harness.click(Role::MenuItem, "File");
    harness.key(Key::Right);
    assert_eq!(harness.app.open, ["Edit"]);
    harness.key(Key::Left);
    harness.key(Key::Left);
    assert_eq!(
        harness.app.open,
        ["Help"],
        "left from the first wraps to the last"
    );
}

#[test]
fn escape_or_a_press_outside_closes_the_menu() {
    let mut harness = editor();
    harness.click(Role::MenuItem, "Edit");
    harness.key(Key::Escape);
    assert!(harness.app.open.is_empty());
    harness.click(Role::MenuItem, "Edit");
    harness.click_at((250.0, 250.0));
    assert!(harness.app.open.is_empty());
}

#[test]
fn the_keyboard_opens_a_menu_and_chooses_an_item() {
    let mut harness = editor();
    harness.key(Key::Tab);
    harness.key(Key::Down);
    assert_eq!(harness.app.open, ["File"]);
    harness.key(Key::Down);
    harness.key(Key::Enter);
    assert_eq!(harness.app.chosen, Some("Open"));
}

/// Menus whose titles are in `off` are disabled.
struct Partly {
    off: &'static [&'static str],
    open: Vec<&'static str>,
}

impl App for Partly {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.open.clear();
        ui.menu_bar().children(|ui| {
            for menu in ["File", "Edit", "View", "Help"] {
                let off = self.off.contains(&menu);
                let shown = ui.row().disabled(off).children(|ui| {
                    ui.menu(menu).children(|ui| {
                        ui.menu_item("Item");
                    })
                });
                if shown.is_some() {
                    self.open.push(menu);
                }
            }
        });
    }
}

#[test]
fn left_and_right_skip_disabled_menus() {
    let partly = Partly {
        off: &["Edit", "View"],
        open: Vec::new(),
    };
    let mut harness = sized(partly, 500.0, 300.0);
    harness.click(Role::MenuItem, "File");
    harness.key(Key::Right);
    assert_eq!(harness.app.open, ["Help"]);
    harness.key(Key::Left);
    assert_eq!(harness.app.open, ["File"]);
    harness.key(Key::Left);
    assert_eq!(harness.app.open, ["Help"], "wrapping skips them too");

    harness.app.off = &["Edit", "View", "Help"];
    harness.click(Role::MenuItem, "File");
    harness.key(Key::Right);
    assert_eq!(
        harness.app.open,
        ["File"],
        "with no other enabled menu it stays"
    );
    harness.key(Key::Left);
    assert_eq!(harness.app.open, ["File"]);
}
