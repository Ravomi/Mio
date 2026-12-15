//! Number inputs: where the − and + buttons sit, and that they step wherever they are.

use std::time::Duration;

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Key, Style, Ui};
use cpui_test::Harness;

/// 0: buttons after the field; 1: before it; 2: one on each side.
struct Page(u8, i32);

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            let input = ui.number_input(&mut self.1, 0..=9).w(64);
            match self.0 {
                0 => input.steppers_end(),
                1 => input.steppers_start(),
                _ => input.steppers_around(),
            };
        });
    }
}

/// Left edges of the − button, the field and the + button.
fn edges(harness: &Harness<Page>) -> (f64, f64, f64) {
    let x = |role, label| harness.get(role, label).node.bounds().unwrap().x0;
    let field = harness.only(Role::SpinButton).node.bounds().unwrap().x0;
    (
        x(Role::Button, "Decrease"),
        field,
        x(Role::Button, "Increase"),
    )
}

#[test]
fn the_buttons_sit_where_asked() {
    let (minus, field, plus) = edges(&window(Page(0, 5)));
    assert!(field < minus && minus < plus, "after the field");
    let (minus, field, plus) = edges(&window(Page(1, 5)));
    assert!(minus < plus && plus < field, "before the field");
    let (minus, field, plus) = edges(&window(Page(2, 5)));
    assert!(minus < field && field < plus, "one on each side");
}

#[test]
fn a_button_before_the_field_steps_it() {
    for placement in [1, 2] {
        let mut harness = window(Page(placement, 5));
        harness.click(Role::Button, "Decrease");
        assert_eq!(harness.app.1, 4);
        harness.click(Role::Button, "Increase");
        harness.click(Role::Button, "Increase");
        assert_eq!(harness.app.1, 6);
        // The field shows the value at once.
        harness.frame();
        assert_eq!(harness.only(Role::SpinButton).node.value(), Some("6"));
    }
}

#[test]
fn holding_a_button_steps_at_once_then_again_and_again_until_let_go() {
    let mut harness = window(Page(0, 0));
    // Lets time pass until `ms` after the press.
    let mut now = 0;
    let mut until = |harness: &mut Harness<Page>, ms: u64| {
        harness.advance(Duration::from_millis(ms - now));
        now = ms;
    };
    let plus = harness.get(Role::Button, "Increase").center();
    harness.press_at(plus);
    assert_eq!(harness.app.1, 1, "as the press starts");
    until(&mut harness, 300);
    assert_eq!(harness.app.1, 1, "a moment before it repeats");
    // Every 80 ms after the first 400.
    until(&mut harness, 600);
    assert_eq!(harness.app.1, 4);
    until(&mut harness, 616);
    harness.move_to((0.0, 200.0));
    until(&mut harness, 3000);
    harness.move_to(plus);
    until(&mut harness, 3032);
    assert_eq!(harness.app.1, 5, "back on it: one step, not those missed");
    harness.release_at(plus);
    until(&mut harness, 4000);
    assert_eq!(harness.app.1, 5, "nothing more once let go");
    // A finger that goes on to scroll leaves the value; one that lifts steps once.
    harness.ctx.input.touch = true;
    harness.press_at(plus);
    until(&mut harness, 4016);
    (harness.ctx.input.cancel, harness.ctx.input.down) = (true, false);
    harness.frame();
    assert_eq!(harness.app.1, 5);
    harness.click_at(plus);
    assert_eq!(harness.app.1, 6);
}

#[test]
fn a_button_is_disabled_at_the_end_it_steps_toward() {
    let disabled =
        |harness: &Harness<Page>, label| harness.get(Role::Button, label).node.is_disabled();
    let mut harness = window(Page(0, 1));
    assert!(!disabled(&harness, "Decrease") && !disabled(&harness, "Increase"));
    harness.click(Role::Button, "Decrease");
    assert_eq!(harness.app.1, 0);
    harness.frame();
    assert!(disabled(&harness, "Decrease") && !disabled(&harness, "Increase"));
    harness.click(Role::Button, "Decrease");
    assert_eq!(harness.app.1, 0);

    let mut harness = window(Page(2, 9));
    assert!(!disabled(&harness, "Decrease") && disabled(&harness, "Increase"));
    harness.click(Role::Button, "Increase");
    assert_eq!(harness.app.1, 9);
}

#[test]
fn arrow_keys_still_stop_at_the_ends() {
    let mut harness = window(Page(0, 8));
    harness.click_at(harness.only(Role::SpinButton).center());
    harness.key(Key::Up);
    harness.key(Key::Up);
    assert_eq!(harness.app.1, 9);
    harness.frame();
    assert!(harness.get(Role::Button, "Increase").node.is_disabled());
}

/// A number input in a row sized to its content, for values up to `.0`.
struct InRow(bool, f64);

impl App for InRow {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::row().p(20)).children(|ui| match self.0 {
            true => _ = ui.number_input(&mut self.1, 0.0..=1000.0).decimals(2),
            false => _ = ui.number_input(&mut self.1, 0.0..=9.0),
        });
    }
}

#[test]
fn a_field_in_a_row_sized_to_its_content_fits_its_values() {
    let width = |wide| {
        let harness = window(InRow(wide, 1.0));
        let field = harness.only(Role::SpinButton).node.bounds().unwrap();
        let button = harness.get(Role::Button, "Increase").node.bounds().unwrap();
        (field.width(), button.width())
    };
    let ((wide, button), (narrow, _)) = (width(true), width(false));
    // Nothing is left to fill, so the field takes the room its widest value needs: a digit about
    // as wide as a button, and 1000.00 more than twice that.
    assert!(
        narrow >= button - 2.0 && wide > 2.0 * narrow,
        "{narrow} {wide} {button}"
    );
}
