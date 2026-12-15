//! Toggles: buttons that stay pressed.

use crate::common::window;
use cpui::accesskit::{Role, Toggled};
use cpui::{App, Key, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Page {
    bold: bool,
    off: bool,
    changes: u32,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.changes += u32::from(ui.toggle(&mut self.bold, "Bold").changed());
        ui.toggle(&mut self.off, "Locked").disabled(true);
    }
}

#[test]
fn a_click_or_a_key_flips_it_and_it_says_so() {
    let mut harness = window(Page::default());
    assert_eq!(
        harness.get(Role::Button, "Bold").node.toggled(),
        Some(Toggled::False)
    );
    harness.click(Role::Button, "Bold");
    assert!(harness.app.bold);
    assert_eq!(
        harness.get(Role::Button, "Bold").node.toggled(),
        Some(Toggled::True)
    );
    // It took focus with the click, so Space and Enter flip it too.
    harness.key(Key::Space);
    assert!(!harness.app.bold);
    harness.key(Key::Enter);
    assert!(harness.app.bold);
    assert_eq!(harness.app.changes, 3);
}

#[test]
fn a_disabled_one_stays_as_it_is() {
    let mut harness = window(Page::default());
    harness.click(Role::Button, "Locked");
    assert!(!harness.app.off);
    assert!(harness.get(Role::Button, "Locked").node.is_disabled());
}

#[derive(Default)]
struct Groups {
    align: Option<u8>,
    styles: Vec<&'static str>,
    changes: u32,
}

impl App for Groups {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let changed = ui.toggle_group(&mut self.align).aria_label("Alignment").children(|group| {
            group.item(0, "Left");
            group.item(1, "Center");
            group.item(2, "Right").disabled(true);
        });
        self.changes += u32::from(changed);
        ui.multi_toggle_group(&mut self.styles).outline().children(|group| {
            group.item("bold", "Bold");
            group.item("italic", "Italic");
        });
    }
}

fn pressed(harness: &Harness<Groups>, label: &str) -> bool {
    harness.get(Role::Button, label).node.toggled() == Some(Toggled::True)
}

#[test]
fn a_group_keeps_one_pressed_or_none() {
    let mut harness = window(Groups::default());
    // Named by its label.
    harness.get(Role::Group, "Alignment");
    harness.click(Role::Button, "Left");
    assert_eq!(harness.app.align, Some(0));
    harness.click(Role::Button, "Center");
    assert_eq!(harness.app.align, Some(1));
    assert!(pressed(&harness, "Center") && !pressed(&harness, "Left"));
    // Pressing it again releases it.
    harness.click(Role::Button, "Center");
    assert_eq!((harness.app.align, harness.app.changes), (None, 3));
    harness.click(Role::Button, "Right");
    assert_eq!(harness.app.align, None, "a disabled one cannot be pressed");
}

#[test]
fn a_multiple_group_keeps_any_number_pressed() {
    let mut harness = window(Groups::default());
    harness.click(Role::Button, "Italic");
    harness.click(Role::Button, "Bold");
    assert_eq!(harness.app.styles, ["italic", "bold"]);
    assert!(pressed(&harness, "Italic") && pressed(&harness, "Bold"));
    harness.click(Role::Button, "Italic");
    assert_eq!(harness.app.styles, ["bold"]);
}
