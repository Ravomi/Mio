//! Scroll areas and lists that keep to their end while there, scrolling to the end, and reading and
//! setting how far they are scrolled.

use crate::common::window;
use cpui::{App, Ui};
use cpui_test::{Harness, Role};

/// A log of `lines` lines in a 200 × 100 scroll area at the top left, sticky or not, or a list of
/// as many rows.
#[derive(Default)]
struct Log {
    lines: usize,
    sticky: bool,
    list: bool,
    horizontal: bool,
    jump: bool,
    keep_jumping: bool,
    at_end: bool,
    /// An offset to set every pass, and the one read.
    set: Option<f32>,
    offset: f32,
}

impl App for Log {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let area = if self.list {
            let list = ui.list(self.lines).row_height(20).w(200).h(100);
            let list = if self.sticky {
                list.stick_to_end()
            } else {
                list
            };
            list.show(|ui, row| {
                ui.text(format_args!("Line {row}"));
            })
        } else {
            let (_, area) = (ui.scroll().w(200).h(100))
                .when(self.horizontal, |area| area.flex_row().gap(8))
                .when(self.sticky, |area| area.stick_to_end())
                .children_with_response(|ui| {
                    for line in 0..self.lines {
                        ui.text(format_args!("Line {line}"));
                    }
                });
            area
        };
        if std::mem::take(&mut self.jump) || self.keep_jumping {
            ui.scroll_to_end(&area);
        }
        if let Some(offset) = self.set {
            ui.set_scroll_offset(&area, offset);
        }
        self.at_end = ui.is_scrolled_to_end(&area);
        self.offset = ui.scroll_offset(&area);
    }
}

fn log(lines: usize, sticky: bool) -> Harness<Log> {
    let mut harness = window(Log {
        lines,
        sticky,
        ..Log::default()
    });
    harness.frame();
    harness
}

/// Where line `line` is, if it is built.
fn line(harness: &Harness<Log>, line: usize) -> Option<cpui::accesskit::Rect> {
    let text = format!("Line {line}");
    let texts = harness.all(Role::Label).into_iter();
    texts
        .filter(|shown| shown.name() == Some(text.as_str()))
        .find_map(|shown| shown.node.bounds())
}

/// Whether line `line` is wholly inside the area.
fn in_view(harness: &Harness<Log>, number: usize) -> bool {
    line(harness, number)
        .is_some_and(|r| r.x0 >= 0.0 && r.x1 <= 200.5 && r.y0 >= 0.0 && r.y1 <= 100.5)
}

/// Scrolls with the wheel over the area.
fn wheel(harness: &mut Harness<Log>, dy: f32) {
    harness.scroll_at((10.0, 10.0), 0.0, dy);
    harness.frame();
}

#[test]
fn a_sticky_area_starts_at_its_end_and_follows_new_lines_in_the_same_frame() {
    let mut harness = log(20, true);
    assert!(in_view(&harness, 19) && !in_view(&harness, 0));
    assert!(harness.app.at_end);
    for lines in [21, 30, 31] {
        harness.app.lines = lines;
        harness.frame();
        assert!(
            in_view(&harness, lines - 1),
            "line {} of {lines}",
            lines - 1
        );
    }
}

#[test]
fn scrolling_away_stops_following_and_scrolling_back_follows_again() {
    let mut harness = log(20, true);
    wheel(&mut harness, -60.0);
    assert!(!harness.app.at_end);
    let before = line(&harness, 10);
    harness.app.lines = 25;
    harness.frame();
    assert_eq!(
        line(&harness, 10),
        before,
        "what the user reads stays in place"
    );
    assert!(!in_view(&harness, 24));
    wheel(&mut harness, 1000.0);
    assert!(harness.app.at_end && in_view(&harness, 24));
    harness.app.lines = 26;
    harness.frame();
    assert!(in_view(&harness, 25), "follows again");
}

#[test]
fn an_area_that_does_not_stick_keeps_its_place() {
    let mut harness = log(20, false);
    assert!(in_view(&harness, 0) && !harness.app.at_end);
    harness.app.lines = 25;
    harness.frame();
    assert!(in_view(&harness, 0));
}

#[test]
fn scroll_to_end_reaches_lines_added_in_the_same_frame() {
    let mut harness = log(20, false);
    harness.app.lines = 40;
    harness.app.jump = true;
    harness.frame();
    assert!(in_view(&harness, 39));
    // Asked every pass at the end already, the window idles.
    harness.app.keep_jumping = true;
    harness.frame();
    assert!(!harness.frame().repaint);
    // A sticky area brought back to its end follows again.
    let mut harness = log(20, true);
    wheel(&mut harness, -60.0);
    harness.app.jump = true;
    harness.frame();
    harness.app.lines = 21;
    harness.frame();
    assert!(in_view(&harness, 20));
}

#[test]
fn content_that_fits_is_at_its_end() {
    let harness = log(3, false);
    assert!(harness.app.at_end && in_view(&harness, 0) && in_view(&harness, 2));
}

#[test]
fn a_sticky_list_builds_and_shows_its_last_rows() {
    let mut harness = window(Log {
        lines: 10_000,
        sticky: true,
        list: true,
        ..Log::default()
    });
    harness.frame();
    assert!(in_view(&harness, 9_999) && harness.app.at_end);
    harness.app.lines = 10_050;
    harness.frame();
    assert!(
        in_view(&harness, 10_049),
        "rows added at the end are built and shown"
    );
    wheel(&mut harness, -100.0);
    assert!(!harness.app.at_end);
    harness.app.lines = 10_060;
    harness.frame();
    assert!(!in_view(&harness, 10_059));
    harness.app.jump = true;
    harness.frame();
    assert!(in_view(&harness, 10_059) && harness.app.at_end);
}

#[test]
fn a_horizontal_area_sticks_to_its_right_end() {
    let mut harness = window(Log {
        lines: 12,
        sticky: true,
        horizontal: true,
        ..Log::default()
    });
    harness.frame();
    assert!(in_view(&harness, 11) && !in_view(&harness, 0));
    harness.app.lines = 13;
    harness.frame();
    assert!(in_view(&harness, 12));
}

#[test]
fn scrolling_away_by_less_than_a_pixel_a_frame_stops_following() {
    for (list, horizontal) in [(false, false), (true, false), (false, true)] {
        let mut harness = window(Log {
            lines: 200,
            sticky: true,
            list,
            horizontal,
            ..Log::default()
        });
        harness.frame();
        // Half a pixel a frame, as a slow trackpad scrolls, while lines are added.
        for step in 0..80 {
            harness.app.lines += usize::from(step % 10 == 0);
            wheel(&mut harness, -0.5);
        }
        let case = format!("list: {list}, horizontal: {horizontal}");
        assert!(
            !harness.app.at_end && !in_view(&harness, harness.app.lines - 1),
            "{case}"
        );
        harness.app.lines += 1;
        harness.frame();
        assert!(
            !in_view(&harness, harness.app.lines - 1),
            "no longer follows: {case}"
        );
        wheel(&mut harness, 1000.0);
        harness.app.lines += 1;
        harness.frame();
        assert!(
            harness.app.at_end && in_view(&harness, harness.app.lines - 1),
            "follows again: {case}"
        );
    }
    // Content that fits is at its end, whichever way it is scrolled.
    let mut harness = log(3, true);
    wheel(&mut harness, -0.5);
    harness.app.lines = 20;
    harness.frame();
    assert!(harness.app.at_end && in_view(&harness, 19));
}

#[test]
fn the_offset_reads_how_far_an_area_is_scrolled_and_sets_it_in_the_same_frame() {
    for list in [false, true] {
        let mut harness = window(Log {
            lines: 200,
            list,
            ..Log::default()
        });
        harness.frame();
        let start = line(&harness, 0).unwrap().y0;
        assert_eq!(harness.app.offset, 0.0);
        wheel(&mut harness, 30.0);
        assert_eq!(harness.app.offset, 30.0, "list: {list}");
        // The first line moves up by 2000; a list, which builds only rows near the view, puts
        // row 100 of its 20 high rows where the first was.
        harness.app.set = Some(2000.0);
        harness.frame();
        assert_eq!(harness.app.offset, 2000.0);
        assert!(!harness.frame().repaint, "asked again, it idles");
        let (row, moved) = if list { (100, 0.0) } else { (0, 2000.0) };
        let at = line(&harness, row).map(|r| r.y0 + moved);
        assert_eq!(at, Some(start), "list: {list}");
        // Past the end, as far as the content allows.
        harness.app.set = Some(1.0e9);
        harness.frame();
        assert!(harness.app.at_end && in_view(&harness, 199), "list: {list}");
    }
}
