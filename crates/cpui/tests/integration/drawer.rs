//! Drawers: panels from the bottom of the window, closed by dragging them down.

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Key, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Drawn {
    shown: bool,
    dismissed: u32,
}

impl App for Drawn {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("Open").clicked() {
            ui.open_dialog("drawer");
        }
        let drawer = ui.drawer("drawer").title("Move goal");
        self.shown = drawer.children(|ui| drop(ui.button("Submit"))).is_some();
        self.dismissed += u32::from(ui.dialog_dismissed("drawer"));
    }
}

#[test]
fn a_drawer_closes_when_dragged_far_enough_down() {
    let mut harness = window(Drawn::default());
    harness.click(Role::Button, "Open");
    harness.frame();
    assert!(harness.app.shown);
    let panel = harness.get(Role::Dialog, "Move goal").node.bounds().unwrap();
    let grip = (200.0, panel.y0 as f32 + 8.0);
    let hold = |harness: &mut Harness<Drawn>, by: f32| {
        harness.move_to(grip);
        harness.press();
        harness.move_to((grip.0, grip.1 + by));
    };
    let release = |harness: &mut Harness<Drawn>, cancel: bool| {
        (
            harness.ctx.input.released,
            harness.ctx.input.down,
            harness.ctx.input.cancel,
        ) = (true, false, cancel);
        harness.frame();
        harness.frame();
    };
    // A little way, and it stays, back where it was: at once, as motion is off.
    hold(&mut harness, 10.0);
    release(&mut harness, false);
    assert!(harness.app.shown);
    assert_eq!(
        harness.get(Role::Dialog, "Move goal").node.bounds(),
        Some(panel)
    );
    // Most of its height, and it goes when let go, even outside the window, but not before.
    hold(&mut harness, 200.0);
    harness.leave();
    assert!(harness.app.shown);
    release(&mut harness, false);
    assert!(!harness.app.shown);
    assert_eq!(harness.app.dismissed, 1);
    // A cancelled drag keeps it open, and Escape closes it.
    harness.click(Role::Button, "Open");
    harness.frame();
    hold(&mut harness, 200.0);
    release(&mut harness, true);
    assert!(harness.app.shown);
    harness.key(Key::Escape);
    harness.frame();
    assert!(!harness.app.shown);
    assert_eq!(harness.app.dismissed, 2);
}
