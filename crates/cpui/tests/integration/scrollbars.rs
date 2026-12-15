//! When scrollbars show, the room they keep, and areas that come to rest on a child.

use std::time::Duration;

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Scrollbar, Ui};
use cpui_test::Harness;

/// Rows with a button at their far edge in a 200 × 100 area at the top left, or a list of them.
#[derive(Default)]
struct Rows {
    show: Scrollbar,
    gutter: bool,
    snap: bool,
    list: bool,
    /// An offset to set from code once, and the one read.
    set: Option<f32>,
    offset: f32,
}

impl App for Rows {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let row = |ui: &mut Ui<'_>, n: usize| {
            ui.row().w_fill().h(40).justify_between().children(|ui| {
                ui.text(format_args!("Row {n}"));
                ui.button(format_args!("Remove {n}")).w(24);
            });
        };
        let area = if self.list {
            let mut list = ui.list(30).row_height(40).w(200).h(100).scrollbar(self.show);
            if self.gutter {
                list = list.scrollbar_gutter();
            }
            if self.snap {
                list = list.snap_start();
            }
            list.show(row)
        } else {
            let area = ui.scroll().w(200).h(100).scrollbar(self.show);
            let area = area.when(self.gutter, |a| a.scrollbar_gutter());
            let area = area.when(self.snap, |a| a.snap_start());
            area.children_with_response(|ui| (0..30).for_each(|n| row(ui, n))).1
        };
        if let Some(offset) = self.set.take() {
            ui.set_scroll_offset(&area, offset);
        }
        self.offset = ui.scroll_offset(&area);
    }
}

fn rows(show: Scrollbar, gutter: bool) -> Harness<Rows> {
    let mut harness = window(Rows {
        show,
        gutter,
        ..Rows::default()
    });
    harness.frame();
    harness
}

/// The pixel at the top of the right edge, where the thumb is drawn, once the pointer has gone
/// to `at`.
fn edge_pixel(harness: &mut Harness<Rows>, at: (f32, f32)) -> u32 {
    harness.move_to(at);
    let snap = harness.snapshot();
    snap.pixels[(10 * snap.width + 196) as usize]
}

/// Whether the thumb is drawn once the pointer has gone to `at`: the edge differs from the same
/// rows, scrolled as far, without a scrollbar. The pointer stays off the buttons, which it would
/// light.
fn thumb_shown(harness: &mut Harness<Rows>, at: (f32, f32)) -> bool {
    let shown = edge_pixel(harness, at);
    let mut bare = rows(Scrollbar::Never, harness.app.gutter);
    bare.scroll_at((50.0, 40.0), 0.0, harness.app.offset);
    shown != edge_pixel(&mut bare, (300.0, 40.0))
}

#[test]
fn scrollbars_show_as_asked_and_a_gutter_keeps_the_far_edge_clear() {
    // Over the area, and a moment after the pointer leaves.
    let ms = Duration::from_millis;
    let mut hover = rows(Scrollbar::Hover, false);
    assert!(thumb_shown(&mut hover, (50.0, 40.0)));
    hover.advance(ms(300));
    assert!(thumb_shown(&mut hover, (300.0, 40.0)));
    hover.advance(ms(700));
    assert!(!thumb_shown(&mut hover, (300.0, 40.0)));

    // At the edge where it can be grabbed, or while scrolling, a trackpad's too.
    let mut scroll = rows(Scrollbar::Scroll, false);
    assert!(!thumb_shown(&mut scroll, (50.0, 40.0)));
    scroll.advance(ms(100));
    scroll.ctx.input.scroll = 30.0;
    assert!(thumb_shown(&mut scroll, (50.0, 40.0)));
    scroll.advance(ms(900));
    assert!(!thumb_shown(&mut scroll, (50.0, 40.0)));
    // Coming to the edge, short of the bar itself, is a change a window redraws for.
    scroll.ctx.input.pointer = Some((188.0, 40.0));
    assert!(scroll.ctx.hover_changed());
    assert!(thumb_shown(&mut scroll, (195.0, 40.0)));
    scroll.move_to((195.0, 20.0));
    assert!(scroll.ctx.pointer_grabbed(), "the bar takes its own drag");

    assert!(thumb_shown(
        &mut rows(Scrollbar::Auto, false),
        (300.0, 40.0)
    ));

    // Never shown, the edge belongs to the rows, and the wheel still scrolls.
    let mut never = rows(Scrollbar::Never, false);
    never.move_to((196.0, 40.0));
    assert!(!never.ctx.pointer_grabbed());
    never.scroll_at((196.0, 40.0), 0.0, 30.0);
    never.frame();
    assert_eq!(never.app.offset, 30.0);

    // The buttons end before the bar, whether it shows or not.
    let mut kept = rows(Scrollbar::Hover, true);
    let edge =
        |harness: &Harness<Rows>| harness.get(Role::Button, "Remove 0").node.bounds().unwrap().x1;
    let outside = edge(&kept);
    assert!(thumb_shown(&mut kept, (196.0, 40.0)));
    assert_eq!(edge(&kept), outside);
    assert!(outside <= 186.0, "{outside}");
    assert!(edge(&rows(Scrollbar::Hover, false)) > 190.0);
}

#[test]
fn snapping_areas_and_lists_rest_on_a_row_after_scrolling_and_a_fling_lands_on_one() {
    let ms = Duration::from_millis;
    for list in [false, true] {
        let snapping = Rows {
            snap: true,
            list,
            ..Rows::default()
        };
        let mut harness = window(snapping);
        harness.scroll_at((50.0, 50.0), 0.0, 70.0);
        // A trackpad's events, momentum too, come closer together than this: it waits.
        harness.advance(ms(50));
        assert_eq!(harness.app.offset, 70.0, "list {list}");
        harness.advance(ms(350));
        harness.frame();
        assert_eq!(harness.app.offset, 80.0, "list {list}");
        // Code puts it where it says, between rows, and there it stays.
        harness.app.set = Some(130.0);
        harness.advance(ms(100));
        harness.advance(ms(500));
        assert_eq!(harness.app.offset, 130.0, "list {list}");

        // A finger flicks up 16 px a frame, about 1000 px/s: it goes on to a row, never back.
        harness.advance(ms(984));
        harness.ctx.input.down = true;
        for _ in 0..8 {
            (harness.ctx.input.scroll, harness.ctx.input.touch_scroll) = (16.0, true);
            harness.advance(ms(16));
        }
        (harness.ctx.input.released, harness.ctx.input.down) = (true, false);
        let mut last = harness.app.offset;
        for _ in 8..200 {
            harness.advance(ms(16));
            assert!(
                harness.app.offset >= last,
                "back from {last} to {}",
                harness.app.offset
            );
            last = harness.app.offset;
        }
        let row = (last / 40.0).round() * 40.0;
        assert!(
            last > 500.0 && (last - row).abs() < 0.01,
            "list {list}: {last}"
        );
    }
}

/// Twelve tiles, two to a line, in an area 100 high that wraps them.
#[derive(Default)]
struct Tiles {
    set: Option<f32>,
    offset: f32,
    first: f32,
}

impl App for Tiles {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let first = &mut self.first;
        let area = ui.scroll().flex_row().flex_wrap().w(320).h(100);
        let area = area.children_with_response(|ui| {
            for n in 0..12 {
                let tile = ui.row().w(150).h(40).children_with_response(|_| {}).1;
                if n == 0 {
                    *first = tile.rect().y;
                }
            }
        });
        if let Some(offset) = self.set.take() {
            ui.set_scroll_offset(&area.1, offset);
        }
        self.offset = ui.scroll_offset(&area.1);
    }
}

#[test]
fn an_area_that_wraps_its_rows_scrolls_down() {
    let mut harness = window(Tiles::default());
    let top = harness.app.first;
    harness.app.set = Some(30.0);
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.offset, 30.0);
    assert_eq!(harness.app.first, top - 30.0);
}
