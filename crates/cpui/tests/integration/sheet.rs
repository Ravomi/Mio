//! Sheets: a modal panel along an edge of the window, opened and closed as a dialog is.

use crate::common::sized;

use cpui::accesskit::Role;
use cpui::{App, Key, Side, Style, Ui};
use cpui_test::Harness;

struct Page(Side);

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            if ui.button("Open").clicked() {
                ui.open_dialog("panel");
            }
            ui.sheet("panel").title("Panel").side(self.0).size(200).children(|ui| {
                ui.spacer();
                if ui.button("Done").clicked() {
                    ui.close_dialog("panel");
                }
            });
        });
    }
}

fn open(side: Side) -> Harness<Page> {
    let mut harness = sized(Page(side), 600.0, 400.0);
    harness.click(Role::Button, "Open");
    harness.frame();
    harness
}

fn is_open(harness: &Harness<Page>) -> bool {
    !harness.all(Role::Dialog).is_empty()
}

#[test]
fn a_sheet_floats_beside_its_edge() {
    let rect = |side| {
        let harness = open(side);
        let b = harness.only(Role::Dialog).node.bounds().unwrap();
        (b.x0, b.y0, b.width(), b.height())
    };
    // In a 600 × 400 window, a sheet 200 deep keeps 8 off every edge of the window.
    let (w, h, size, gap) = (600.0, 400.0, 200.0, 8.0);
    assert_eq!(
        rect(Side::Right),
        (w - size - gap, gap, size, h - 2.0 * gap)
    );
    assert_eq!(rect(Side::Left), (gap, gap, size, h - 2.0 * gap));
    assert_eq!(rect(Side::Top), (gap, gap, w - 2.0 * gap, size));
    assert_eq!(
        rect(Side::Bottom),
        (gap, h - size - gap, w - 2.0 * gap, size)
    );
}

#[test]
fn escape_the_scrim_and_its_own_button_close_it() {
    let mut harness = open(Side::Right);
    assert!(is_open(&harness));
    assert_eq!(harness.only(Role::Dialog).node.label(), Some("Panel"));
    harness.key(Key::Escape);
    harness.frame();
    assert!(!is_open(&harness), "Escape");

    let mut harness = open(Side::Right);
    // Outside the sheet, on the scrim.
    harness.click_at((100.0, 300.0));
    harness.frame();
    assert!(!is_open(&harness), "a click on the scrim");

    let mut harness = open(Side::Right);
    harness.click(Role::Button, "Done");
    harness.frame();
    assert!(!is_open(&harness), "its own button");
}

#[test]
fn what_is_under_an_open_sheet_takes_no_clicks() {
    let mut harness = sized(Page(Side::Right), 600.0, 400.0);
    let trigger = harness.get(Role::Button, "Open").center();
    harness.click_at(trigger);
    harness.frame();
    assert!(is_open(&harness));
    // The button that opened it is under the scrim: the click closes the sheet, and does not
    // open it again.
    harness.click_at(trigger);
    harness.frame();
    assert!(!is_open(&harness));
}

#[test]
fn a_spacer_pushes_the_buttons_to_the_bottom() {
    let harness = open(Side::Right);
    let sheet = harness.only(Role::Dialog).node.bounds().unwrap();
    let done = harness.get(Role::Button, "Done").node.bounds().unwrap();
    // Down to the sheet's padding.
    assert!(
        sheet.y1 - done.y1 < 30.0,
        "{} under the button",
        sheet.y1 - done.y1
    );
}

#[test]
fn closing_returns_focus_to_the_button_that_opened_it() {
    let mut harness = open(Side::Right);
    harness.click(Role::Button, "Done");
    harness.frame();
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "Open")),
        "its own button"
    );

    let mut harness = open(Side::Right);
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "Open")),
        "Escape"
    );
}
