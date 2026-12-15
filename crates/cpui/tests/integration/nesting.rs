//! Nested popups do not close their parents, and focus does not leak between menus or rows.

use crate::common::window;
use cpui::accesskit::{Action, ActionRequest, Role, TreeId};
use cpui::{App, Key, TableColumn, Ui};

const FRUITS: [(u8, &str); 6] = [
    (0, "Apple"),
    (1, "Banana"),
    (2, "Cherry"),
    (3, "Date"),
    (4, "Elder"),
    (5, "Fig"),
];

#[derive(Default)]
struct Nested {
    fruit: u8,
    popover_open: bool,
    dialog_open: bool,
}

impl App for Nested {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().p(10).gap(8).children(|ui| {
            let more = ui.button("More").response();
            let shown = ui.popover(&more).children(|ui| {
                ui.text("Pick one");
                ui.select(&mut self.fruit, &FRUITS);
            });
            self.popover_open = shown.is_some();
            if ui.button("Settings").clicked() {
                ui.open_dialog("settings");
            }
            let shown = ui.dialog("settings").title("Settings").children(|ui| {
                ui.select(&mut self.fruit, &FRUITS);
            });
            self.dialog_open = shown.is_some();
        });
    }
}

#[test]
fn choosing_from_a_select_inside_a_popover_keeps_the_popover_open() {
    let mut harness = window(Nested::default());
    harness.click(Role::Button, "More");
    assert!(harness.app.popover_open);
    harness.click_at(harness.all(Role::ComboBox).pop().unwrap().center());
    // The list extends past the popover.
    harness.click(Role::ListBoxOption, "Fig");
    assert_eq!(harness.app.fruit, 5, "the selected value is kept");
    assert!(harness.app.popover_open, "the outer popover stays open");
    harness.click_at((390.0, 290.0));
    assert!(!harness.app.popover_open);
}

#[test]
fn escape_closes_only_the_topmost_popup() {
    let mut harness = window(Nested::default());
    harness.click(Role::Button, "Settings");
    assert!(harness.app.dialog_open);
    harness.click_at(harness.all(Role::ComboBox).pop().unwrap().center());
    assert_eq!(
        harness.all(Role::ComboBox).pop().unwrap().node.is_expanded(),
        Some(true)
    );
    harness.key(Key::Escape);
    assert!(
        harness.app.dialog_open,
        "the first Esc only closes the dropdown"
    );
    assert_eq!(
        harness.all(Role::ComboBox).pop().unwrap().node.is_expanded(),
        Some(false)
    );
    harness.key(Key::Escape);
    assert!(!harness.app.dialog_open, "the second Esc closes the dialog");
}

#[test]
fn switching_menus_does_not_carry_focus_to_the_same_position() {
    #[derive(Default)]
    struct Menus {
        open: Vec<&'static str>,
    }
    impl App for Menus {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.open.clear();
            ui.menu_bar().children(|ui| {
                for (menu, items) in [("File", ["New", "Open"]), ("Edit", ["Undo", "Redo"])] {
                    let shown = ui.menu(menu).children(|ui| {
                        for item in items {
                            ui.menu_item(item);
                        }
                    });
                    if shown.is_some() {
                        self.open.push(menu);
                    }
                }
            });
        }
    }
    let mut harness = window(Menus::default());
    harness.key(Key::Tab);
    harness.key(Key::Down);
    harness.key(Key::Down);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::MenuItem, "Open")),
        "focus is on \"Open\""
    );
    harness.key(Key::Right);
    assert_eq!(harness.app.open, ["Edit"]);
    assert_ne!(
        harness.focused(),
        Some(harness.get(Role::MenuItem, "Redo")),
        "focus did not land on \"Redo\""
    );
}

#[test]
fn assistive_technology_focuses_the_table_not_a_row() {
    struct Rows {
        selected: Option<usize>,
    }
    impl App for Rows {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let columns = [TableColumn::new("Name")];
            let table = ui.table(&columns, 3).selected(&mut self.selected);
            table.show(|row, i| {
                row.text(i);
            });
        }
    }
    let mut harness = window(Rows { selected: None });
    let row = harness.all(Role::Row)[0].id;
    let table = harness.only(Role::Table).id;
    let request = |target_node, action| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node,
        data: None,
    };
    assert!(
        !harness.ctx.accessibility_action(request(row, Action::Focus)),
        "rows do not take focus"
    );
    assert!(harness.ctx.accessibility_action(request(row, Action::Click)));
    harness.frame();
    assert_eq!(harness.app.selected, Some(0));
    assert!(harness.ctx.accessibility_action(request(table, Action::Focus)));
    harness.frame();
    harness.key(Key::Down);
    assert_eq!(harness.app.selected, Some(1));
}

/// A long list stays in the window, scrolls and reveals the item arrows move to.
#[test]
fn a_long_select_list_stays_inside_the_window() {
    struct Long {
        value: usize,
    }
    impl App for Long {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let options: Vec<(usize, String)> =
                (0..40).map(|i| (i, format!("Option {i}"))).collect();
            let options: Vec<(usize, &str)> =
                options.iter().map(|(v, s)| (*v, s.as_str())).collect();
            ui.column().p(10).w(200).children(|ui| {
                ui.select(&mut self.value, &options);
            });
        }
    }
    let mut harness = window(Long { value: 0 });
    harness.click_at(harness.all(Role::ComboBox).pop().unwrap().center());
    let list = harness.all(Role::ListBox).pop().unwrap().node.bounds().unwrap();
    assert!(
        list.y0 >= 0.0 && list.y1 <= 300.0,
        "the list is inside the window: {list:?}"
    );
    // With focus outside the list, Up goes to the last item.
    harness.key(Key::Up);
    let last = harness.get(Role::ListBoxOption, "Option 39").node;
    let b = last.bounds().unwrap();
    assert!(
        b.y0 >= list.y0 && b.y1 <= list.y1,
        "the last item is visible: {b:?}"
    );
}
