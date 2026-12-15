//! Steps: where each step stands against the current one, and what screen readers are told.

use crate::common::window;
use cpui::accesskit::{AriaCurrent, Role};
use cpui::{App, Ui};

#[derive(Default)]
struct Wizard {
    current: usize,
    vertical: bool,
    /// Whether the step "Review" has failed.
    failed: bool,
}

impl App for Wizard {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let steps = ui.steps(self.current);
        let steps = if self.vertical {
            steps.vertical()
        } else {
            steps
        };
        steps.children(|steps| {
            steps.item("Account");
            steps.item("Profile").description("Name and photo");
            steps.item("Review").failed(self.failed);
        });
    }
}

#[test]
fn steps_are_a_named_list_that_marks_the_current_step_and_those_done_or_failed() {
    let harness = window(Wizard {
        current: 1,
        failed: true,
        ..Wizard::default()
    });
    let list = harness.get(Role::List, "Steps").node;
    assert_eq!(list.size_of_set(), Some(3));

    let account = harness.get(Role::ListItem, "Account, done").node;
    assert_eq!(account.position_in_set(), Some(0));
    assert_eq!(account.aria_current(), None);

    let profile = harness.get(Role::ListItem, "Profile").node;
    assert_eq!(profile.aria_current(), Some(AriaCurrent::Step));
    assert_eq!(profile.description(), Some("Name and photo"));

    harness.get(Role::ListItem, "Review, failed");
    // A step speaks for its text, which is not read again.
    assert!(harness.all(Role::Label).is_empty());
}

#[test]
fn steps_go_across_a_row_or_down_a_column() {
    let across = window(Wizard::default());
    let down = window(Wizard {
        vertical: true,
        ..Wizard::default()
    });
    let place =
        |harness: &cpui_test::Harness<Wizard>, name| harness.get(Role::ListItem, name).rect();
    let (first, last) = (place(&across, "Account"), place(&across, "Review"));
    assert!(last.x > first.x + first.w && (last.y - first.y).abs() < 1.0);
    let (first, last) = (place(&down, "Account"), place(&down, "Review"));
    assert!(last.y > first.y + first.h && (last.x - first.x).abs() < 1.0);
}
