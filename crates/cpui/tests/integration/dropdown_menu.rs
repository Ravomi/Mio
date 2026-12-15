//! Dropdown menus: a click on the trigger opens and closes one, a choice or Escape closes it and
//! returns focus to the trigger, and the arrow keys move between items.

use crate::common::window;
use cpui::accesskit::{Action, ActionRequest, Role, TreeId};
use cpui::{App, Key, Style, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Page {
    renamed: u32,
    deleted: u32,
    bold: bool,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            let more = ui.button("More").response();
            ui.dropdown_menu(&more).children(|ui| {
                self.renamed += u32::from(ui.menu_item("Rename").clicked());
                self.deleted += u32::from(ui.menu_item("Delete").danger().clicked());
                let bold = ui.menu_item("Bold").description("Heavier text").checked(self.bold);
                if bold.clicked() {
                    self.bold = !self.bold;
                }
                ui.menu_item("Paste").disabled(true);
            });
        });
    }
}

fn is_open(harness: &Harness<Page>) -> bool {
    !harness.all(Role::Menu).is_empty()
}

#[test]
fn a_click_opens_it_and_a_choice_closes_it() {
    let mut harness = window(Page::default());
    assert!(!is_open(&harness));
    harness.click(Role::Button, "More");
    harness.frame();
    assert!(is_open(&harness));
    harness.click(Role::MenuItem, "Rename");
    harness.frame();
    assert_eq!((harness.app.renamed, harness.app.deleted), (1, 0));
    assert!(!is_open(&harness));
    assert_eq!(
        harness.focused().unwrap().name(),
        Some("More"),
        "focus is back on the trigger"
    );
}

#[test]
fn a_second_click_or_escape_closes_it() {
    let mut harness = window(Page::default());
    harness.click(Role::Button, "More");
    harness.frame();
    harness.click(Role::Button, "More");
    harness.frame();
    assert!(!is_open(&harness));
    harness.click(Role::Button, "More");
    harness.frame();
    harness.key(Key::Escape);
    harness.frame();
    assert!(!is_open(&harness));
    assert_eq!(harness.focused().unwrap().name(), Some("More"));
}

#[test]
fn arrows_move_between_items_and_enter_chooses() {
    let mut harness = window(Page::default());
    harness.click(Role::Button, "More");
    harness.frame();
    harness.key(Key::Down);
    harness.key(Key::Down);
    assert_eq!(harness.focused().unwrap().name(), Some("Delete"));
    harness.key(Key::Up);
    assert_eq!(harness.focused().unwrap().name(), Some("Rename"));
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!((harness.app.renamed, harness.app.deleted), (1, 0));
    assert!(!is_open(&harness));
}

#[test]
fn a_checked_item_switches_and_leaves_the_menu_open() {
    let mut harness = window(Page::default());
    harness.click(Role::Button, "More");
    harness.frame();
    let bold = harness.get(Role::MenuItemCheckBox, "Bold").node;
    assert_eq!(bold.toggled(), Some(cpui::accesskit::Toggled::False));
    assert_eq!(bold.description(), Some("Heavier text"));
    harness.click(Role::MenuItemCheckBox, "Bold");
    harness.frame();
    assert!(harness.app.bold && is_open(&harness));
    let bold = harness.get(Role::MenuItemCheckBox, "Bold").node;
    assert_eq!(bold.toggled(), Some(cpui::accesskit::Toggled::True));
    // A screen reader reads its text once, and switches and focuses it as a button.
    assert!(bold.children().is_empty() && bold.supports_action(Action::Focus));
    let request = ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: harness.get(Role::MenuItemCheckBox, "Bold").id,
        data: None,
    };
    assert!(harness.ctx.accessibility_action(request));
    harness.frame();
    harness.frame();
    assert!(!harness.app.bold && is_open(&harness));
}

#[test]
fn a_disabled_item_cannot_be_chosen() {
    let mut harness = window(Page::default());
    harness.click(Role::Button, "More");
    harness.frame();
    assert!(harness.get(Role::MenuItem, "Paste").node.is_disabled());
    harness.click(Role::MenuItem, "Paste");
    harness.frame();
    assert!(is_open(&harness), "the click chose nothing");
}

#[test]
fn letting_go_on_an_item_after_pressing_the_trigger_chooses_it() {
    let mut harness = window(Page::default());
    harness.press_at(harness.get(Role::Button, "More").center());
    assert!(is_open(&harness), "open while the button is held");
    let item = harness.get(Role::MenuItem, "Rename").center();
    harness.move_to(item);
    harness.release_at(item);
    assert_eq!(harness.app.renamed, 1);
    assert!(!is_open(&harness));
}
