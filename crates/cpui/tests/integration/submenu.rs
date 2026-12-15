//! Nested submenus in menu bars, context menus, dropdown menus and popovers.

use std::time::Duration;

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Key, Style, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct MenuApp {
    open: Vec<&'static str>,
    chosen: Option<&'static str>,
    wrap: bool,
}

impl App for MenuApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.open.clear();
        ui.menu_bar().children(|ui| {
            let file = ui.menu("File").children(|ui| {
                if ui.menu_item("New").clicked() {
                    self.chosen = Some("New");
                }
                let recent = ui.submenu("Open Recent").children(|ui| {
                    if ui.menu_item("main.rs").clicked() {
                        self.chosen = Some("main.rs");
                    }
                    let older = ui.submenu("Older").children(|ui| {
                        if ui.menu_item("archive.rs").clicked() {
                            self.chosen = Some("archive.rs");
                        }
                        if ui.menu_item("Wrap").checked(self.wrap).clicked() {
                            self.wrap = !self.wrap;
                        }
                    });
                    if older.is_some() {
                        self.open.push("Older");
                    }
                });
                if recent.is_some() {
                    self.open.push("Open Recent");
                }
                let export = ui.submenu("Export").children(|ui| {
                    if ui.menu_item("PDF").clicked() {
                        self.chosen = Some("PDF");
                    }
                });
                if export.is_some() {
                    self.open.push("Export");
                }
                let locked = ui.submenu("Locked").disabled(true).children(|ui| {
                    ui.menu_item("Hidden");
                });
                if locked.is_some() {
                    self.open.push("Locked");
                }
            });
            if file.is_some() {
                self.open.push("File");
            }
            let edit = ui.menu("Edit").children(|ui| {
                if ui.menu_item("Undo").clicked() {
                    self.chosen = Some("Undo");
                }
            });
            if edit.is_some() {
                self.open.push("Edit");
            }
        });
        ui.column().p(20).children(|ui| {
            ui.text("Document");
        });
    }
}

fn menu_app() -> Harness<MenuApp> {
    sized(MenuApp::default(), 700.0, 400.0)
}

fn hover<A: App>(harness: &mut Harness<A>, label: &str) {
    hover_at(harness, harness.get(Role::MenuItem, label).center());
}

fn hover_at<A: App>(harness: &mut Harness<A>, at: (f32, f32)) {
    harness.move_to(at);
    harness.frame();
}

#[test]
fn hovering_opens_a_submenu_that_crossing_other_rows_keeps_open() {
    let mut harness = menu_app();
    harness.click(Role::MenuItem, "File");
    hover(&mut harness, "Locked");
    assert_eq!(
        harness.app.open,
        ["File"],
        "a disabled submenu does not open"
    );
    // The arrow is at the end of the row.
    let row = harness.get(Role::MenuItem, "Open Recent").node.bounds().unwrap();
    hover_at(
        &mut harness,
        (row.x1 as f32 - 13.0, (row.y0 + row.y1) as f32 / 2.0),
    );
    assert_eq!(harness.app.open, ["Open Recent", "File"]);
    // A row crossed on the way keeps it; one rested on takes over.
    for (row, after) in [("Export", &["Export", "File"][..]), ("New", &["File"][..])] {
        hover(&mut harness, row);
        assert_ne!(harness.app.open, after, "{row} only crossed");
        let rest = Duration::from_millis(300);
        let due = harness.ctx.input.time.map(|now| now + rest);
        assert_eq!(
            harness.frame().wake,
            due,
            "a frame is due when {row} takes over"
        );
        harness.advance(rest);
        assert_eq!(harness.app.open, after, "{row} rested on");
    }
}

#[test]
fn choosing_in_deep_submenu_closes_whole_chain_while_checked_keeps_it_open() {
    let mut harness = menu_app();
    harness.click(Role::MenuItem, "File");
    hover(&mut harness, "Open Recent");
    hover(&mut harness, "Older");
    assert_eq!(harness.app.open, ["Older", "Open Recent", "File"]);

    // Clicking a checked item inside a nested submenu keeps the whole chain open.
    harness.click(Role::MenuItemCheckBox, "Wrap");
    harness.frame();
    assert!(harness.app.wrap);
    assert_eq!(harness.app.open, ["Older", "Open Recent", "File"]);

    // Clicking a leaf item closes all three levels.
    harness.click(Role::MenuItem, "archive.rs");
    harness.frame();
    assert_eq!(harness.app.chosen, Some("archive.rs"));
    assert!(harness.app.open.is_empty());
}

#[test]
fn right_opens_submenu_and_left_or_escape_closes_one_level_at_a_time() {
    let mut harness = menu_app();
    harness.click(Role::MenuItem, "File");
    // Move to "Open Recent" (second item).
    harness.key(Key::Down);
    harness.key(Key::Down);
    assert_eq!(harness.focused().unwrap().name(), Some("Open Recent"));

    // Right opens the submenu instead of switching to Edit, and focuses its first item.
    harness.key(Key::Right);
    assert_eq!(harness.app.open, ["Open Recent", "File"]);
    assert_eq!(harness.focused().unwrap().name(), Some("main.rs"));

    // Navigate to nested "Older" and open it with Right.
    harness.key(Key::Down);
    assert_eq!(harness.focused().unwrap().name(), Some("Older"));
    harness.key(Key::Right);
    assert_eq!(harness.app.open, ["Older", "Open Recent", "File"]);
    assert_eq!(harness.focused().unwrap().name(), Some("archive.rs"));

    // Left closes only "Older" and returns focus to its trigger.
    harness.key(Key::Left);
    assert_eq!(harness.app.open, ["Open Recent", "File"]);
    assert_eq!(harness.focused().unwrap().name(), Some("Older"));

    // Escape closes only "Open Recent" and returns focus to its trigger.
    harness.key(Key::Escape);
    assert_eq!(harness.app.open, ["File"]);
    assert_eq!(harness.focused().unwrap().name(), Some("Open Recent"));

    // With no submenu open, Left now cycles to Edit in the menu bar.
    harness.key(Key::Left);
    assert_eq!(harness.app.open, ["Edit"]);
}

#[derive(Default)]
struct PopoverSubmenu {
    chosen: Option<&'static str>,
}

impl App for PopoverSubmenu {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            let trigger = ui.button("Actions").response();
            ui.popover(&trigger).children(|ui| {
                ui.submenu("Export").children(|ui| {
                    if ui.menu_item("SVG").clicked() {
                        self.chosen = Some("SVG");
                    }
                });
            });
        });
    }
}

#[test]
fn submenu_works_inside_popover() {
    let mut harness = sized(PopoverSubmenu::default(), 600.0, 300.0);
    harness.click(Role::Button, "Actions");
    harness.frame();
    hover(&mut harness, "Export");
    harness.click(Role::MenuItem, "SVG");
    harness.frame();
    assert_eq!(harness.app.chosen, Some("SVG"));
    assert!(
        harness.all(Role::Menu).is_empty(),
        "popover and submenu closed after choosing"
    );
}
