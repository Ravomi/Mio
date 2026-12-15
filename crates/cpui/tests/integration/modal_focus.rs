//! Modal focus and accessibility in nested layouts.

use crate::common::{sized, window};
use cpui::accesskit::Role;
use cpui::{App, Key, Style, TableColumn, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Alert {
    confirmed: u32,
    dismissed: u32,
}

impl App for Alert {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("Open alert").clicked() {
            ui.open_dialog("alert");
        }
        let alert = ui.alert_dialog("alert", "Question").cancel("Cancel").confirm("Confirm");
        self.confirmed += u32::from(alert.confirmed());
        self.dismissed += u32::from(ui.dialog_dismissed("alert"));
    }
}

#[test]
fn presses_on_an_alert_dialogs_blank_space_keep_its_button_focused() {
    let mut harness = window(Alert::default());
    harness.click(Role::Button, "Open alert");
    harness.frame();
    // The default button, then the other one chosen with Tab.
    for (tab, button) in [(false, "Confirm"), (true, "Cancel")] {
        if tab {
            harness.key(Key::Tab);
        }
        let chosen = harness.get(Role::Button, button).id;
        let panel = harness.only(Role::Dialog).node.bounds().unwrap();
        // On the backdrop, then on the panel's padding.
        for at in [(2.0, 2.0), (panel.x0 as f32 + 2.0, panel.y0 as f32 + 2.0)] {
            harness.click_at(at);
            let focused = harness.focused().map(|focused| focused.id);
            assert_eq!(focused, Some(chosen), "{button}, press at {at:?}");
        }
    }
    harness.key(Key::Enter);
    harness.frame();
    assert!(harness.all(Role::Dialog).is_empty());
    assert_eq!(
        (harness.app.confirmed, harness.app.dismissed),
        (0, 1),
        "Enter chose Cancel"
    );
    // Confirming is the app's answer, not a dismissal.
    harness.click(Role::Button, "Open alert");
    harness.frame();
    harness.key(Key::Enter);
    assert_eq!((harness.app.confirmed, harness.app.dismissed), (1, 1));
}

#[derive(Default)]
struct InAccordion;

impl App for InAccordion {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.accordion().children(|a| {
            a.item("Section").children(|ui| {
                if ui.button("Open").clicked() {
                    ui.open_dialog("d");
                }
                ui.dialog("d").title("Dlg").children(|ui| {
                    ui.button("Inside");
                });
            });
        });
    }
}

/// Whether the dialog and the button inside it are described.
fn dialog_described<A: App>(harness: &Harness<A>) -> bool {
    !harness.all(Role::Dialog).is_empty() && harness.find(Role::Button, "Inside").is_some()
}

struct InTable;

impl App for InTable {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [TableColumn::new("Name")];
        ui.table(&columns, 1).show(|row, _| {
            row.cell(|ui| {
                if ui.button("Del").clicked() {
                    ui.open_dialog("d");
                }
                ui.dialog("d").title("Dlg").children(|ui| {
                    ui.button("Inside");
                });
            });
        });
    }
}

#[test]
fn a_dialog_inside_an_accordion_or_a_table_stays_in_the_access_tree() {
    let mut harness = sized(InAccordion, 600.0, 400.0);
    harness.click(Role::Button, "Section");
    harness.frame();
    harness.click(Role::Button, "Open");
    harness.frame();
    assert!(dialog_described(&harness), "in an accordion");

    let mut harness = sized(InTable, 600.0, 400.0);
    harness.click(Role::Button, "Del");
    harness.frame();
    assert!(dialog_described(&harness), "in a table");
}

#[derive(Default)]
struct FocusAfter {
    name: String,
    focus_name: bool,
}

impl App for FocusAfter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(8)).children(|ui| {
            let name = ui.text_input(&mut self.name).placeholder("名字").response();
            if std::mem::take(&mut self.focus_name) {
                ui.focus(&name);
            }
            if ui.button("Edit").clicked() {
                ui.open_dialog("d");
            }
            let mut save = false;
            ui.dialog("d").title("Dlg").children(|ui| {
                save = ui.button("Save").clicked();
                if save {
                    ui.close_dialog("d");
                }
            });
            if save {
                self.focus_name = true;
            }
        });
    }
}

#[test]
fn focus_requested_right_after_closing_a_dialog() {
    let mut harness = sized(FocusAfter::default(), 600.0, 400.0);
    harness.click(Role::Button, "Edit");
    harness.frame();
    harness.click(Role::Button, "Save");
    harness.frame();
    harness.frame();
    assert_eq!(
        harness.focused(),
        Some(harness.only(Role::TextInput)),
        "ui.focus after close was dropped"
    );
}

#[derive(Default)]
struct Nested;

impl App for Nested {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(8)).children(|ui| {
            if ui.button("A").clicked() {
                ui.open_dialog("a");
            }
            ui.dialog("a").title("DA").children(|ui| {
                if ui.button("OpenB").clicked() {
                    ui.open_dialog("b");
                }
                ui.dialog("b").title("DB").children(|ui| {
                    if ui.button("CloseB").clicked() {
                        ui.close_dialog("b");
                    }
                });
            });
        });
    }
}

#[test]
fn nested_dialogs_return_focus() {
    let mut harness = sized(Nested, 600.0, 400.0);
    harness.click(Role::Button, "A");
    harness.frame();
    harness.click(Role::Button, "OpenB");
    harness.frame();
    harness.click(Role::Button, "CloseB");
    harness.frame();
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "OpenB")));
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "A")));
}

#[derive(Default)]
struct AutofocusBehind {
    show_input: bool,
    text: String,
}

impl App for AutofocusBehind {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.show_input {
            ui.text_input(&mut self.text).autofocus();
        }
        if ui.button("Open").clicked() {
            ui.open_dialog("modal");
        }
        ui.dialog("modal").title("Modal").children(|ui| {
            ui.button("Inside");
        });
    }
}

#[test]
fn a_background_autofocus_request_waits_for_the_modal_to_close() {
    let mut harness = sized(AutofocusBehind::default(), 600.0, 400.0);
    harness.click(Role::Button, "Open");
    harness.app.show_input = true;
    harness.frame();
    harness.type_text("blocked");
    assert!(harness.app.text.is_empty());
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(harness.focused(), Some(harness.only(Role::TextInput)));
}
