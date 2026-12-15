//! Focus goes back where it was once a popup or a dialog closes.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Key, Style, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Page {
    fruit: usize,
    /// Declares the dialog's trigger, so that a test can take it away.
    trigger: bool,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(8)).children(|ui| {
            ui.select(
                &mut self.fruit,
                &[(0, "Apple"), (1, "Banana"), (2, "Cherry")],
            );
            let more = ui.button("More").response();
            ui.popover(&more).children(|ui| {
                ui.button("Inside");
            });
            // Keyed, so that taking it away leaves the ids of the others alone.
            let rename = self.trigger && ui.key("rename", |ui| ui.button("Rename").clicked());
            if rename {
                ui.open_dialog("rename");
            }
            ui.dialog("rename").title("Rename").children(|ui| {
                ui.button("Keep");
                if ui.button("Done").clicked() {
                    ui.close_dialog("rename");
                }
            });
            if ui.button("Delete").clicked() {
                ui.open_dialog("delete");
            }
            let _ = ui.alert_dialog("delete", "Delete?").confirm("Yes").confirmed();
            if ui.button("Goal").clicked() {
                ui.open_dialog("goal");
            }
            ui.drawer("goal").title("Goal").children(|ui| {
                ui.button("Set");
            });
        });
    }
}

fn page() -> Harness<Page> {
    let page = Page {
        trigger: true,
        ..Page::default()
    };
    sized(page, 600.0, 500.0)
}

fn dialogs(harness: &Harness<Page>) -> usize {
    harness.all(Role::Dialog).len() + harness.all(Role::AlertDialog).len()
}

#[test]
fn escape_from_a_select_list_entered_with_the_arrows_returns_to_the_select() {
    let mut harness = page();
    harness.key(Key::Tab);
    assert_eq!(harness.focused(), Some(harness.only(Role::ComboBox)));
    harness.key(Key::Enter);
    harness.frame();
    harness.key(Key::Down);
    harness.frame();
    assert_ne!(
        harness.focused(),
        Some(harness.only(Role::ComboBox)),
        "the arrows move focus into the list"
    );
    harness.key(Key::Escape);
    harness.frame();
    assert!(harness.all(Role::ListBox).is_empty());
    assert_eq!(harness.focused(), Some(harness.only(Role::ComboBox)));
}

#[test]
fn escape_from_a_popover_returns_to_its_trigger() {
    let mut harness = page();
    harness.click(Role::Button, "More");
    harness.frame();
    harness.click(Role::Button, "Inside");
    harness.frame();
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Inside")));
    harness.key(Key::Escape);
    harness.frame();
    assert!(harness.find(Role::Button, "Inside").is_none());
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "More")));
}

#[test]
fn a_dialog_returns_focus_to_its_trigger_however_it_closes() {
    let mut harness = page();
    harness.click(Role::Button, "Rename");
    harness.frame();
    harness.click(Role::Button, "Keep");
    harness.frame();
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Keep")));
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(dialogs(&harness), 0);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "Rename")),
        "after Escape"
    );

    harness.click(Role::Button, "Rename");
    harness.frame();
    harness.click(Role::Button, "Done");
    harness.frame();
    assert_eq!(dialogs(&harness), 0);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "Rename")),
        "after its button"
    );

    harness.click(Role::Button, "Rename");
    harness.frame();
    harness.click_at((590.0, 490.0));
    harness.frame();
    assert_eq!(dialogs(&harness), 0);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "Rename")),
        "after the scrim"
    );
}

#[test]
fn a_dialog_whose_trigger_is_gone_leaves_focus_alone() {
    let mut harness = page();
    harness.click(Role::Button, "Rename");
    harness.frame();
    harness.app.trigger = false;
    harness.frame();
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(dialogs(&harness), 0);
    assert_eq!(harness.focused(), None, "nothing is focused");
}

#[test]
fn an_alert_dialog_and_a_drawer_return_focus_to_their_triggers() {
    let mut harness = page();
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Delete")));
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Yes")));
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(dialogs(&harness), 0);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Delete")));

    harness.click(Role::Button, "Goal");
    harness.frame();
    harness.click(Role::Button, "Set");
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(dialogs(&harness), 0);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Goal")));
}
