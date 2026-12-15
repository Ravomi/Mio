//! Widget local state: per instance, kept across frames, dropped when no longer declared.

use crate::common::{rect_center, sized};
use std::cell::Cell;
use std::rc::Rc;

use cpui::{App, Rect, Response, Ui, Widget};
use cpui_test::Harness;

struct Counter<'a> {
    count: &'a mut u32,
    rect: &'a mut Rect,
}

impl Widget for Counter<'_> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let n = ui.local("n", || 0u32);
        let response = ui.button(format_args!("点了 {n} 次")).response();
        if response.clicked() {
            ui.local_mut("n", || 0u32, |n| *n += 1);
        }
        *self.count = ui.local("n", || 0u32);
        *self.rect = response.rect();
        response
    }
}

/// Counts its drops.
struct Guard(Rc<Cell<u32>>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[derive(Default)]
struct Page {
    counts: [u32; 2],
    rects: [Rect; 2],
    guard_shown: bool,
    dropped: Rc<Cell<u32>>,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let [a, b] = &mut self.counts;
        let [ra, rb] = &mut self.rects;
        ui.add(Counter { count: a, rect: ra });
        ui.add(Counter { count: b, rect: rb });
        if self.guard_shown {
            let dropped = self.dropped.clone();
            ui.local_mut("guard", || Guard(dropped), |_| {});
        }
    }
}

/// The page with its second frame built.
fn page() -> Harness<Page> {
    let mut harness = sized(Page::default(), 300.0, 200.0);
    harness.frame();
    harness
}

fn click(harness: &mut Harness<Page>, r: Rect) {
    harness.click_at(rect_center(r));
    harness.frame();
}

#[test]
fn each_instance_keeps_its_own_state_across_frames() {
    let mut harness = page();
    let first = harness.app.rects[0];
    click(&mut harness, first);
    click(&mut harness, first);
    assert_eq!(harness.app.counts, [2, 0]);
    let second = harness.app.rects[1];
    click(&mut harness, second);
    for _ in 0..5 {
        harness.frame();
    }
    assert_eq!(harness.app.counts, [2, 1]);
}

#[test]
fn state_is_dropped_once_it_is_no_longer_declared() {
    let mut harness = page();
    harness.app.guard_shown = true;
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.dropped.get(), 0, "kept while declared");
    harness.app.guard_shown = false;
    harness.frame();
    assert_eq!(
        harness.app.dropped.get(),
        1,
        "dropped once no longer declared"
    );
    harness.frame();
    assert_eq!(harness.app.dropped.get(), 1);
}
