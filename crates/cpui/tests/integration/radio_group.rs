//! Radio groups, toggle groups and segmented controls: arrow keys within the group, and one Tab
//! stop for it.

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Key, Style, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Page {
    plan: u8,
    /// Disables the radio for plan 2.
    locked: bool,
    view: Option<u8>,
    marks: Vec<u8>,
    clicks: u32,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(8)).children(|ui| {
            self.clicks += u32::from(ui.button("Before").clicked());
            ui.radio(&mut self.plan, 0, "Free");
            ui.radio(&mut self.plan, 1, "Pro");
            ui.radio(&mut self.plan, 2, "Team").disabled(self.locked);
            ui.radio(&mut self.plan, 3, "Enterprise");
            ui.toggle_group(&mut self.view).children(|group| {
                group.item(0, "List");
                group.item(1, "Grid");
                group.item(2, "Board");
            });
            ui.multi_toggle_group(&mut self.marks).children(|group| {
                group.item(0, "Bold");
                group.item(1, "Italic");
            });
            ui.button("After");
        });
    }
}

fn tab<A: App>(harness: &mut Harness<A>, back: bool) {
    harness.hold_shift(back);
    harness.key(Key::Tab);
    harness.hold_shift(false);
}

/// Focuses the "Before" button with the keyboard. Groups are told apart by where their value
/// is stored, and the app moved when the harness took it: a frame is drawn there first.
fn start(harness: &mut Harness<Page>) {
    harness.frame();
    tab(harness, false);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Before")));
}

#[test]
fn arrows_select_the_next_radio_and_wrap() {
    let mut harness = window(Page::default());
    start(&mut harness);
    tab(&mut harness, false);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::RadioButton, "Free"))
    );
    harness.key(Key::Down);
    assert_eq!(harness.app.plan, 1);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::RadioButton, "Pro")),
        "focus moves along"
    );
    harness.key(Key::Right);
    harness.key(Key::Right);
    assert_eq!(harness.app.plan, 3);
    harness.key(Key::Down);
    assert_eq!(harness.app.plan, 0, "wraps after the last");
    harness.key(Key::Up);
    assert_eq!(harness.app.plan, 3, "and before the first");
    harness.key(Key::Left);
    assert_eq!(harness.app.plan, 2);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::RadioButton, "Team"))
    );
}

#[test]
fn arrows_skip_a_disabled_radio() {
    let mut harness = window(Page {
        plan: 1,
        locked: true,
        ..Page::default()
    });
    start(&mut harness);
    tab(&mut harness, false);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::RadioButton, "Pro"))
    );
    harness.key(Key::Down);
    assert_eq!(harness.app.plan, 3);
    harness.key(Key::Up);
    assert_eq!(harness.app.plan, 1);
}

#[test]
fn tab_stops_once_on_the_selected_radio() {
    let mut harness = window(Page {
        plan: 2,
        ..Page::default()
    });
    start(&mut harness);
    tab(&mut harness, false);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::RadioButton, "Team"))
    );
    tab(&mut harness, false);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "List")),
        "past the other radios"
    );
    tab(&mut harness, true);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::RadioButton, "Team"))
    );
    tab(&mut harness, true);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Before")));
}

#[test]
fn arrows_move_focus_in_a_toggle_group_without_pressing() {
    let mut harness = window(Page::default());
    start(&mut harness);
    tab(&mut harness, false);
    tab(&mut harness, false);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "List")),
        "the first without a pressed one"
    );
    harness.key(Key::Right);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Grid")));
    assert_eq!(harness.app.view, None, "moving does not press");
    harness.key(Key::Space);
    assert_eq!(harness.app.view, Some(1));
    harness.key(Key::End);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Board")));
    harness.key(Key::Down);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "List")),
        "wraps"
    );
    harness.key(Key::Home);
    harness.key(Key::Up);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Board")));
    assert_eq!(harness.app.view, Some(1));
    // One stop per group: on to the multiple group, whose first toggle has it.
    tab(&mut harness, false);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Bold")));
    tab(&mut harness, false);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "After")));
}

#[test]
fn tab_enters_a_toggle_group_at_its_pressed_toggle() {
    let mut harness = window(Page {
        view: Some(2),
        marks: vec![1],
        ..Page::default()
    });
    start(&mut harness);
    tab(&mut harness, false);
    tab(&mut harness, false);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Board")));
    tab(&mut harness, false);
    assert_eq!(harness.focused(), Some(harness.get(Role::Button, "Italic")));
    harness.key(Key::Left);
    harness.key(Key::Enter);
    assert_eq!(harness.app.marks, vec![1, 0]);
    tab(&mut harness, true);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "Board")),
        "leaves the group backwards"
    );
}

struct Settings {
    mode: u8,
    /// Hides the "Commit" segment.
    outside: bool,
}

impl App for Settings {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.segmented(&mut self.mode).aria_label("Mode").children(|group| {
            group.item(0, "Off");
            group.item(1, "Native");
            group.item(2, "English").disabled(true);
            group.item(3, "Auto").badge("new");
            group.item(4, "Commit").hidden(self.outside);
        });
    }
}

/// A segmented control is a radio group: one chosen always, one Tab stop on it, and arrows that
/// choose, wrapping and skipping a disabled or hidden segment.
#[test]
fn a_segmented_control_chooses_like_a_radio_group() {
    let mut harness = window(Settings {
        mode: 1,
        outside: true,
    });
    let present =
        |harness: &Harness<Settings>, label| harness.find(Role::RadioButton, label).is_some();
    assert!(
        !present(&harness, "Commit"),
        "screen readers skip a hidden segment"
    );
    let checked = |harness: &Harness<Settings>, label| {
        harness.get(Role::RadioButton, label).node.toggled() == Some(cpui::accesskit::Toggled::True)
    };
    // Named by its label, and its badge described.
    harness.get(Role::RadioGroup, "Mode");
    assert_eq!(
        harness.get(Role::RadioButton, "Auto").node.description(),
        Some("new")
    );
    harness.click(Role::RadioButton, "Native");
    assert!(
        checked(&harness, "Native") && harness.app.mode == 1,
        "clicking the chosen one keeps it"
    );
    harness.click(Role::RadioButton, "English");
    assert_eq!(harness.app.mode, 1, "a disabled segment cannot be chosen");
    // Clicking the disabled one took focus away; coming back lands on the chosen one.
    tab(&mut harness, true);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::RadioButton, "Native"))
    );
    harness.key(Key::Right);
    assert_eq!(
        (harness.app.mode, harness.focused()),
        (3, Some(harness.get(Role::RadioButton, "Auto")))
    );
    harness.key(Key::Right);
    assert_eq!(harness.app.mode, 0, "wraps after the last");
    harness.key(Key::End);
    assert!(checked(&harness, "Auto"));
    harness.key(Key::Home);
    assert_eq!(harness.app.mode, 0);
    // Shown again, it can be chosen.
    harness.app.outside = false;
    harness.frame();
    assert!(present(&harness, "Commit"));
    harness.key(Key::End);
    assert_eq!(harness.app.mode, 4);
}

#[derive(Default)]
struct Plans {
    plan: u8,
    changes: u32,
    billing: u8,
}

impl App for Plans {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.field("Plan").children(|ui| {
            let changed = ui.radio_group(&mut self.plan).children(|group| {
                group.item(0, "Free");
                group.item(1, "Pro");
                group.item(2, "Team").disabled(true);
            });
            self.changes += u32::from(changed);
        });
        let group = ui.radio_group(&mut self.billing).horizontal();
        group
            .aria_label("Billing")
            .aria_description("Charged at the start")
            .children(|group| {
                group.item(0, "Monthly");
                group.item(1, "Yearly");
            });
    }
}

#[test]
fn a_radio_group_is_one_named_group_of_radios_that_reports_a_choice() {
    let mut harness = window(Plans::default());
    let group = harness.get(Role::RadioGroup, "Plan").node;
    assert_eq!(group.children().len(), 3);
    let billing = harness.get(Role::RadioGroup, "Billing").node;
    let top = |harness: &Harness<Plans>, label: &str| {
        harness.get(Role::RadioButton, label).node.bounds().unwrap().y0
    };
    assert_eq!(top(&harness, "Monthly"), top(&harness, "Yearly"), "a row");
    assert_ne!(top(&harness, "Free"), top(&harness, "Pro"), "a column");
    assert_eq!(billing.description(), Some("Charged at the start"));
    harness.click(Role::RadioButton, "Pro");
    assert_eq!((harness.app.plan, harness.app.changes), (1, 1));
    harness.click(Role::RadioButton, "Team");
    assert_eq!(
        (harness.app.plan, harness.app.changes),
        (1, 1),
        "a disabled radio is not chosen"
    );
    harness.click(Role::RadioButton, "Pro");
    assert_eq!(
        harness.app.changes, 1,
        "choosing the chosen one is no change"
    );
}
