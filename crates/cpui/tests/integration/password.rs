//! Password inputs: the button that shows what was typed, and the text area shorthand.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Style, Ui};
use cpui_test::Harness;

struct Page {
    secret: String,
    notes: String,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(12).w(300)).children(|ui| {
            ui.text_input(&mut self.secret).password().revealable();
            ui.textarea(&mut self.notes);
        });
    }
}

fn page() -> Harness<Page> {
    let (secret, notes) = ("hunter2".to_owned(), String::new());
    sized(Page { secret, notes }, 340.0, 300.0)
}

#[test]
fn the_button_shows_the_password_and_hides_it_again() {
    let mut harness = page();
    // Hidden at first: assistive technology is not given the text either.
    assert_ne!(
        harness.only(Role::PasswordInput).node.value(),
        Some("hunter2")
    );
    assert_eq!(
        harness.get(Role::Button, "Show password").node.toggled(),
        Some(false.into())
    );
    harness.click(Role::Button, "Show password");
    harness.frame();
    assert_eq!(
        harness.only(Role::PasswordInput).node.value(),
        Some("hunter2")
    );
    harness.click(Role::Button, "Hide password");
    harness.frame();
    assert_ne!(
        harness.only(Role::PasswordInput).node.value(),
        Some("hunter2")
    );
    assert_eq!(harness.app.secret, "hunter2", "showing it never changes it");
}

#[test]
fn a_text_area_has_three_rows() {
    let harness = page();
    let line = harness.only(Role::PasswordInput).node.bounds().unwrap().height();
    let area = harness.only(Role::MultilineTextInput).node.bounds().unwrap().height();
    assert!(area > 2.0 * line, "{area} against one line of {line}");
}
