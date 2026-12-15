//! A list set to `scroll_smooth` glides to the row that code scrolls it to.

use cpui::{App, Ui};
use cpui_test::{Harness, Role, Setup};

/// A 300 high list of rows; of rows of one line each, or messages of one to four lines estimated
/// at one, if `tall`. It scrolls to `jump` once when set.
struct Feed {
    tall: bool,
    jump: Option<usize>,
}

impl App for Feed {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let list = match self.tall {
            false => ui.list(10_000).row_height(30),
            true => ui.list(10_000).estimated_row_height(20),
        };
        let tall = self.tall;
        let list = list.h(300).scroll_smooth().show(|ui, row| {
            let more = "\n…".repeat(if tall { row % 4 } else { 0 });
            ui.text(format_args!("Row {row}{more}"));
        });
        if let Some(row) = self.jump.take() {
            ui.scroll_to_row(&list, row);
        }
    }
}

fn feed(tall: bool, motion: bool) -> Harness<Feed> {
    let setup = Setup::new().size(400, 300).motion(motion);
    let mut harness = Harness::with(setup, Feed { tall, jump: None });
    harness.frame();
    harness.frame();
    harness
}

/// The bottom of the row `row`, if it is built.
fn bottom(harness: &Harness<Feed>, row: usize) -> Option<f32> {
    harness.all(Role::Label).into_iter().find_map(|text| {
        let name = text.name()?;
        (name.lines().next()? == format!("Row {row}")).then(|| text.rect().bottom())
    })
}

#[test]
fn a_smooth_list_glides_to_the_row_and_ends_with_it_in_view() {
    for tall in [false, true] {
        let mut harness = feed(tall, true);
        harness.app.jump = Some(5_000);
        harness.frame();
        assert!(bottom(&harness, 5_000).is_none(), "tall: {tall}, it jumped");
        // It is moving.
        assert!(harness.frame().repaint, "tall: {tall}");

        harness.settle();
        let end = bottom(&harness, 5_000).expect("the row is built");
        // Below the view, so it ends at the bottom, whole.
        assert!(
            (270.0..=300.5).contains(&end),
            "tall: {tall}, the row ends at {end}"
        );
        assert!(!harness.frame().repaint, "tall: {tall}, it goes on");
    }
}

#[test]
fn a_list_in_a_window_without_motion_jumps() {
    let mut harness = feed(false, false);
    harness.app.jump = Some(5_000);
    harness.frame();
    let end = bottom(&harness, 5_000).expect("the row is built");
    assert!((270.0..=300.5).contains(&end), "the row ends at {end}");
}

#[test]
fn a_press_stops_a_glide_and_it_does_not_come_back() {
    let mut harness = feed(true, true);
    harness.app.jump = Some(5_000);
    harness.frame();
    harness.frame();
    // A press stops it where it is, and the list does not go on to the row after it.
    harness.press_at((100.0, 100.0));
    harness.release();
    harness.settle();
    assert!(bottom(&harness, 5_000).is_none(), "it went on to the row");
}

/// Two lists of a million rows side by side, both scrolled to a row at once.
struct Pair {
    jump: Option<usize>,
}

impl App for Pair {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.row().children(|ui| {
            let lists: Vec<_> = ["A", "B"]
                .into_iter()
                .map(|side| {
                    let list = ui.list(1_000_000).row_height(24).w(150).h(240).scroll_smooth();
                    list.show(|ui, row| {
                        ui.text(format_args!("{side}{row}"));
                    })
                })
                .collect();
            if let Some(row) = self.jump.take() {
                lists.iter().for_each(|list| ui.scroll_to_row(list, row));
            }
        });
    }
}

#[test]
fn two_lists_scrolled_at_once_both_arrive_and_stop() {
    let setup = Setup::new().size(400, 300).motion(true);
    let mut harness = Harness::with(setup, Pair { jump: None });
    harness.frame();
    harness.frame();
    harness.app.jump = Some(500_000);
    harness.settle();
    for side in ["A", "B"] {
        let built = |harness: &Harness<Pair>| {
            let name = format!("{side}500000");
            harness
                .all(Role::Label)
                .into_iter()
                .any(|text| text.name() == Some(name.as_str()))
        };
        assert!(built(&harness), "list {side} did not reach its row");
    }
    assert!(!harness.frame().repaint, "it goes on");
}
