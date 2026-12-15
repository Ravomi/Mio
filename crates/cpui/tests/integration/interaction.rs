//! Clicks, focus, editing, scroll limits and list virtualization.

use std::time::Duration;

use cpui::accesskit::Role;
use cpui::{App, Edges, Key, Place, Rect, Style, TableColumn, Theme, Ui};
use cpui_test::{Harness, Setup};

use crate::common::{sized, window};

/// Runs `app` in the 600 × 400 window these tests are written for.
fn large<A: App>(app: A) -> Harness<A> {
    sized(app, 600.0, 400.0)
}

/// The same with transitions on, for scrolling that glides.
fn gliding<A: App>(app: A) -> Harness<A> {
    Harness::with(Setup::new().size(600, 400).motion(true), app)
}

/// Draws the frame `ms` after the one `since` stood for, with the input set by `input`.
fn frame_at<A: App>(
    harness: &mut Harness<A>,
    since: &mut u64,
    ms: u64,
    input: impl FnOnce(&mut cpui::Input),
) {
    // The frames before it come first, so that the input arrives with the one at `ms`.
    let step = (ms - *since).min(16);
    harness.advance(Duration::from_millis(ms - *since - step));
    input(&mut harness.ctx.input);
    harness.advance(Duration::from_millis(step));
    *since = ms;
}

#[derive(Default)]
struct Form {
    clicks: u32,
    name: String,
    submitted: u32,
}

impl App for Form {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20.0).gap(10.0).w_fill()).children(|ui| {
            self.clicks += u32::from(ui.button("按钮").clicked());
            let input = ui.text_input(&mut self.name).placeholder("名字");
            self.submitted += u32::from(input.submitted());
        });
    }
}

#[test]
fn click_counts_once_and_needs_release_on_target() {
    let mut harness = large(Form::default());
    harness.frame();
    harness.frame();
    let at = harness.get(Role::Button, "按钮").center();
    harness.click_at(at);
    harness.frame();
    assert_eq!(harness.app.clicks, 1);

    harness.press_at(at);
    harness.release_at((590.0, 390.0));
    assert_eq!(harness.app.clicks, 1);
}

#[test]
fn input_takes_focus_and_edits_by_grapheme() {
    let mut harness = large(Form::default());
    harness.frame();
    harness.frame();
    let at = harness.only(Role::TextInput).center();
    harness.click_at(at);

    let out = harness.type_text("ab👍🏽c");
    assert!(out.ime, "ime is enabled while focused");
    assert!(out.ime_area.is_some());
    assert_eq!(harness.app.name, "ab👍🏽c");

    // Backspace deletes a whole grapheme cluster.
    harness.ctx.input.keys.extend([Key::Left, Key::Backspace]);
    harness.frame();
    assert_eq!(harness.app.name, "abc");
    harness.type_text("中");
    assert_eq!(harness.app.name, "ab中c");

    harness.key(Key::Enter);
    assert_eq!(harness.app.submitted, 1);

    harness.key(Key::Escape);
    assert!(!harness.frame().ime, "escape releases focus");
}

#[test]
fn clicking_elsewhere_drops_focus() {
    let mut harness = large(Form::default());
    harness.frame();
    harness.frame();
    let at = harness.only(Role::TextInput).center();
    harness.click_at(at);
    assert!(harness.frame().ime);
    harness.click_at((590.0, 390.0));
    assert!(!harness.frame().ime);
    harness.type_text("x");
    assert_eq!(harness.app.name, "", "typing is ignored without focus");
}

/// A touch tap presses and releases in one frame, then the finger leaves.
fn tap(harness: &mut Harness<Form>, at: (f32, f32)) -> bool {
    harness.ctx.input.pointer = Some(at);
    (harness.ctx.input.pressed, harness.ctx.input.released) = (true, true);
    harness.frame();
    harness.leave().ime
}

#[test]
fn tapping_elsewhere_drops_focus() {
    let mut harness = large(Form::default());
    harness.frame();
    harness.frame();
    let at = harness.only(Role::TextInput).center();
    assert!(tap(&mut harness, at));
    assert!(!tap(&mut harness, (590.0, 390.0)));
}

struct Rows {
    count: usize,
    built: Vec<usize>,
    /// How far the list is scrolled.
    offset: f32,
}

impl App for Rows {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.built.clear();
        let built = &mut self.built;
        let list = ui.list(self.count).row_height(20.0).style(Style::column().fill());
        let list = list.show(|ui, i| {
            built.push(i);
            ui.text(format_args!("第 {i} 行"));
        });
        self.offset = ui.scroll_offset(&list);
    }
}

#[test]
fn virtual_list_builds_only_visible_rows_and_clamps_scroll() {
    let mut harness = large(Rows {
        count: 100_000,
        built: Vec::new(),
        offset: 0.0,
    });
    harness.frame();
    harness.frame();
    // 20 rows fit; one more is partly visible.
    assert_eq!(harness.app.built.first(), Some(&0));
    assert!(
        harness.app.built.len() <= 22,
        "built {} rows",
        harness.app.built.len()
    );

    harness.scroll_at((100.0, 100.0), 0.0, 20.0 * 50_000.0);
    harness.frame();
    assert_eq!(harness.app.built.first(), Some(&50_000));

    harness.scroll_at((100.0, 100.0), 0.0, 1.0e9);
    harness.frame();
    assert_eq!(harness.app.built.last(), Some(&99_999));
    assert!(harness.app.built.len() <= 22);

    harness.scroll_at((100.0, 100.0), 0.0, -1.0e9);
    harness.frame();
    assert_eq!(harness.app.built.first(), Some(&0));
}

/// A list of buttons that scrolls to `jump` when set, every pass while `keep` is.
struct Jump {
    built: Vec<usize>,
    jump: Option<usize>,
    keep: bool,
}

impl App for Jump {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.built.clear();
        let built = &mut self.built;
        let list = ui.list(100_000).row_height(32.0).style(Style::column().fill()).show(|ui, i| {
            built.push(i);
            ui.button(format_args!("Row {i}"));
        });
        if let Some(row) = self.jump {
            ui.scroll_to_row(&list, row);
            self.jump = self.jump.filter(|_| self.keep);
        }
    }
}

/// The top and bottom of the button labelled `label`.
fn extent<A: App>(harness: &Harness<A>, label: &str) -> (f32, f32) {
    let rect = harness.get(Role::Button, label).rect();
    (rect.y, rect.bottom())
}

#[test]
fn scroll_to_row_shows_a_far_row_and_builds_only_rows_near_it() {
    let mut harness = large(Jump {
        built: Vec::new(),
        jump: None,
        keep: false,
    });
    harness.frame();
    harness.frame();

    // Below the view: the row ends at the bottom, in the same frame.
    harness.app.jump = Some(90_000);
    harness.frame();
    assert!(
        harness.app.built.contains(&90_000),
        "built {:?}",
        harness.app.built
    );
    assert!(
        harness.app.built.len() <= 15,
        "built {} rows",
        harness.app.built.len()
    );
    let (top, bottom) = extent(&harness, "Row 90000");
    assert!(
        top >= 0.0 && (bottom - 400.0).abs() < 0.5,
        "{top}..{bottom}"
    );

    // Already in view: nothing moves. Kept in view every pass, the window idles.
    let first = harness.app.built[0];
    (harness.app.jump, harness.app.keep) = (Some(89_995), true);
    harness.frame();
    assert!(!harness.frame().repaint);
    assert_eq!(harness.app.built[0], first);
    (harness.app.jump, harness.app.keep) = (None, false);

    // Above the view: the row starts at the top.
    harness.app.jump = Some(10);
    harness.frame();
    assert_eq!(harness.app.built.first(), Some(&10));
    assert_eq!(extent(&harness, "Row 10").0, 0.0);

    // Past the end: the last row.
    harness.app.jump = Some(usize::MAX);
    harness.frame();
    assert_eq!(harness.app.built.last(), Some(&99_999));
    let (_, bottom) = extent(&harness, "Row 99999");
    assert!((bottom - 400.0).abs() < 0.5, "{bottom}");
}

/// A 200 high list of messages of one to four lines each, keyed by their number; or of rows of one
/// height, if `fixed`.
#[derive(Default)]
struct Chat {
    ids: Vec<u64>,
    stick: bool,
    fixed: bool,
    /// An estimate of a few pixels, far short of what the rows take.
    short: bool,
    jump: Option<usize>,
    offset: Option<f32>,
    /// A place to put at the top once, or every pass while `keep` is set.
    place: Option<(usize, f32)>,
    keep: bool,
    /// The place read.
    top: (usize, f32),
    built: usize,
}

impl App for Chat {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (ids, built) = (&self.ids, &mut self.built);
        *built = 0;
        let mut list = ui.list(ids.len()).h(200);
        list = if self.fixed {
            list.row_height(20)
        } else {
            list.estimated_row_height(if self.short { 2 } else { 20 })
        };
        if self.stick {
            list = list.stick_to_end();
        }
        let list = list.row_key(|row| ids[row]).show(|ui, row| {
            *built += 1;
            let more = "\n…".repeat(ids[row] as usize % 4);
            ui.text(format_args!("{}{more}", ids[row]));
        });
        if let Some(row) = self.jump.take() {
            ui.scroll_to_row(&list, row);
        }
        if let Some(offset) = self.offset.take() {
            ui.set_scroll_offset(&list, offset);
        }
        if let Some((row, offset)) = self.place {
            ui.set_top_row(&list, row, offset);
            self.place = self.place.filter(|_| self.keep);
        }
        self.top = ui.top_row(&list);
    }
}

/// The built messages: number, node, top and bottom.
fn messages(harness: &Harness<Chat>) -> Vec<(u64, cpui::accesskit::NodeId, f64, f64)> {
    let texts = harness.all(Role::Label).into_iter();
    let message = texts.filter_map(|text| {
        let number = text.name()?.lines().next()?.parse().ok()?;
        let bounds = text.node.bounds()?;
        Some((number, text.id, bounds.y0, bounds.y1))
    });
    message.collect()
}

fn message(harness: &Harness<Chat>, number: u64) -> Option<(cpui::accesskit::NodeId, f64, f64)> {
    let found = messages(harness).into_iter().find(|m| m.0 == number);
    found.map(|(_, node, top, bottom)| (node, top, bottom))
}

#[test]
fn rows_of_their_own_heights_scroll_as_far_as_asked() {
    let mut harness = window(Chat {
        ids: (0..10_000).collect(),
        ..Chat::default()
    });
    assert!(harness.app.built <= 12, "built {} rows", harness.app.built);
    let (one, two) = (message(&harness, 1).unwrap(), message(&harness, 2).unwrap());
    assert_eq!(one.2, two.1, "rows touch");
    assert!(two.2 - two.1 > one.2 - one.1, "each as tall as its text");

    harness.app.jump = Some(5000);
    harness.frame();
    assert_eq!(message(&harness, 5000).unwrap().2, 200.0);

    // Up over rows never measured: what is in view moves by just as much.
    for step in 0..20 {
        let seen = messages(&harness).into_iter().find(|m| m.2 >= 0.0).unwrap();
        harness.scroll_at((50.0, 100.0), 0.0, -15.0);
        let top = message(&harness, seen.0).unwrap().1;
        assert!((top - seen.2 - 15.0).abs() < 0.5, "step {step}: {top}");
    }
    harness.app.offset = Some(f32::MAX);
    harness.frame();
    assert_eq!(message(&harness, 9999).unwrap().2, 200.0, "the end");

    // Sticking to its end, it starts there and follows what is added.
    let mut harness = window(Chat {
        ids: (0..100).collect(),
        stick: true,
        ..Chat::default()
    });
    harness.frame();
    harness.app.ids.push(103);
    harness.frame();
    assert_eq!(message(&harness, 103).unwrap().2, 200.0);
}

#[test]
fn a_keyed_list_keeps_its_place_as_rows_come_and_go_above() {
    for stick in [false, true] {
        let mut harness = window(Chat {
            ids: (1000..1300).collect(),
            stick,
            ..Chat::default()
        });
        harness.app.jump = Some(100);
        harness.frame();
        // The same node in the same place, so what a row holds went with it.
        let before = message(&harness, 1100);
        assert!(before.is_some());
        harness.app.ids.splice(0..0, 950..1000);
        harness.frame();
        assert_eq!(
            message(&harness, 1100),
            before,
            "added above, stick: {stick}"
        );
        harness.app.ids.drain(..80);
        harness.frame();
        assert_eq!(
            message(&harness, 1100),
            before,
            "removed above, stick: {stick}"
        );

        // At the start, only a list sticking to its end holds on to the rows it showed.
        harness.app.offset = Some(0.0);
        harness.frame();
        harness.app.ids.splice(0..0, 1025..1030);
        harness.frame();
        let top = if stick { 1030 } else { 1025 };
        assert_eq!(message(&harness, top).unwrap().1, 0.0, "stick: {stick}");
    }
}

#[test]
fn a_list_reopens_at_the_row_it_was_left_at() {
    for (fixed, stick, short) in [
        (false, false, false),
        (false, true, true),
        (true, false, false),
    ] {
        let chat = || Chat {
            ids: (0..100).collect(),
            fixed,
            stick,
            short,
            ..Chat::default()
        };
        let mut harness = window(chat());
        // Near the end, where estimates fall shortest of the content below.
        harness.app.jump = Some(90);
        assert!(!harness.frame().repaint, "fixed: {fixed}, stick: {stick}");
        harness.scroll_at((50.0, 100.0), 0.0, -7.0);
        let left = harness.app.top;
        let seen = message(&harness, left.0 as u64).unwrap().1;

        // In a list that has measured none of the rows above, and all within one frame.
        let mut harness = window(chat());
        harness.app.place = Some(left);
        assert!(!harness.frame().repaint, "fixed: {fixed}, stick: {stick}");
        assert_eq!(harness.app.top.0, left.0, "fixed: {fixed}, stick: {stick}");
        assert!(
            (harness.app.top.1 - left.1).abs() < 0.5,
            "{:?} {left:?}",
            harness.app.top
        );
        assert_eq!(message(&harness, left.0 as u64).unwrap().1, seen);

        // Past what the content allows, it stops at the end, and asked every pass it idles.
        (harness.app.place, harness.app.keep) = (Some((usize::MAX, 0.0)), true);
        assert!(!harness.frame().repaint, "fixed: {fixed}, stick: {stick}");
        assert!(!harness.frame().repaint, "fixed: {fixed}, stick: {stick}");
        assert!(message(&harness, 99).is_some_and(|m| m.2 <= 200.0));
        harness.app.ids.clear();
        harness.frame();
        assert!(!harness.frame().repaint, "empty, fixed: {fixed}");
    }
}

#[test]
fn a_row_taller_than_the_view_shows_its_top_when_revealed() {
    /// Rows 32 high in a view less than that, as a table with a row selected or a list scrolled
    /// to a row.
    struct Tall {
        table: bool,
        row: Option<usize>,
    }
    impl App for Tall {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if self.table {
                let columns = [TableColumn::new("Name")];
                let table = ui.table(&columns, 5).row_height(32).h(56);
                table.selected(&mut self.row).show(|row, i| {
                    row.text(format_args!("Row {i}"));
                });
            } else {
                let list = ui.list(5).row_height(32).h(24).show(|ui, i| {
                    ui.text(format_args!("Row {i}"));
                });
                if let Some(row) = self.row.take() {
                    ui.scroll_to_row(&list, row);
                }
            }
        }
    }
    for table in [true, false] {
        let mut harness = window(Tall { table, row: None });
        let top = |harness: &Harness<Tall>, label: &str| {
            let text = harness.find(Role::Label, label)?;
            text.node.bounds().map(|b| b.y0)
        };
        let start = top(&harness, "Row 0").unwrap();
        harness.app.row = Some(2);
        harness.frame();
        harness.frame();
        assert_eq!(top(&harness, "Row 2"), Some(start), "table: {table}");
    }
}
#[test]
fn scroll_into_view_shows_a_widget_without_focusing_it() {
    struct Items {
        reveal: Option<usize>,
    }
    impl App for Items {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.scroll().w_fill().h(100).children(|ui| {
                for n in 0..20 {
                    let item = ui.button(format_args!("Item {n}")).response();
                    if self.reveal == Some(n) {
                        ui.scroll_into_view(&item);
                    }
                }
            });
            self.reveal = None;
        }
    }
    let mut harness = large(Items { reveal: None });
    harness.frame();
    let (top, _) = extent(&harness, "Item 15");
    assert!(top > 100.0, "starts below the area: {top}");

    harness.app.reveal = Some(15);
    harness.frame();
    let (top, bottom) = extent(&harness, "Item 15");
    assert!(top >= 0.0 && bottom <= 100.0, "{top}..{bottom}");
    assert_eq!(harness.focused(), None, "the item is not focused");
}

/// A long list under the pointer, scrolled by touch and wheel in frames 16 ms apart.
fn flick() -> Harness<Rows> {
    let rows = Rows {
        count: 1000,
        built: Vec::new(),
        offset: 0.0,
    };
    let mut f = gliding(rows);
    f.ctx.input.pointer = Some((100.0, 100.0));
    f
}

trait RowsExt {
    fn step(&mut self) -> bool;
    fn flick(&mut self, step: f32, steps: usize);
    fn first_row(&self) -> usize;
}

impl RowsExt for Harness<Rows> {
    /// Draws the frame 16 ms on; returns whether more are needed.
    fn step(&mut self) -> bool {
        self.advance(Duration::from_millis(16)).repaint
    }

    /// Drags the list `step` per frame for `steps` frames, then releases.
    fn flick(&mut self, step: f32, steps: usize) {
        self.ctx.input.down = true;
        for _ in 0..steps {
            (self.ctx.input.scroll, self.ctx.input.touch_scroll) = (step, true);
            self.step();
        }
        (self.ctx.input.released, self.ctx.input.down) = (true, false);
    }

    /// The row at the top of the list as drawn, on whole pixels.
    fn first_row(&self) -> usize {
        (self.app.offset.round() / 20.0) as usize
    }
}

#[test]
fn flick_keeps_scrolling_then_stops() {
    let mut f = flick();
    f.flick(16.0, 10);
    assert!(f.step());
    let released_at = f.first_row();
    f.settle();
    // Released at about 1000 px/s after 160 px, it glides about 475 px more (20 px rows).
    assert!(released_at < 10, "{released_at}");
    assert!((25..40).contains(&f.first_row()), "{}", f.first_row());
}

#[test]
fn touching_again_catches_the_fling() {
    let mut f = flick();
    f.flick(16.0, 10);
    for _ in 0..5 {
        f.step();
    }
    f.ctx.input.pressed = true;
    assert!(!f.step(), "no fling after a press");
    let caught_at = f.first_row();
    f.step();
    assert_eq!(f.first_row(), caught_at);
}

#[test]
fn wheel_notches_glide_and_a_press_stops_them_where_they_are() {
    let mut f = flick();
    let notches = |f: &mut Harness<Rows>, count: f32| {
        (f.ctx.input.scroll, f.ctx.input.scroll_notches) = (count * 40.0, true);
        f.step()
    };
    // Five notches of 40 px over 20 px rows, arriving as the frame starts: none of the way yet,
    // then part of it, then all of it.
    assert!(notches(&mut f, 5.0), "frames follow");
    assert_eq!(f.first_row(), 0);
    f.step();
    assert!((1..10).contains(&f.first_row()), "{}", f.first_row());
    f.settle();
    assert_eq!(f.first_row(), 10);
    // Notches the same way while gliding add up; ones that came a while before the frame are
    // part of the way already. After a pause, they start over at full speed.
    f.advance(Duration::from_millis(500));
    let frame = f.now() + Duration::from_millis(16);
    f.ctx.input.scroll_at = Some(frame - Duration::from_millis(40));
    notches(&mut f, 5.0);
    assert!(f.first_row() > 10, "{}", f.first_row());
    notches(&mut f, 5.0);
    f.settle();
    assert_eq!(f.first_row(), 30);
    // A press stops the glide where it is.
    notches(&mut f, 5.0);
    f.ctx.input.pressed = true;
    f.step();
    let pressed_at = f.first_row();
    f.ctx.input.released = true;
    f.settle();
    assert!(
        pressed_at < 40 && f.first_row() == pressed_at,
        "{pressed_at}"
    );
    // With motion off, a notch scrolls at once.
    f.ctx.set_theme(Theme {
        motion: 0.0,
        ..Theme::light()
    });
    let before = f.first_row();
    notches(&mut f, 5.0);
    assert_eq!(f.first_row(), before + 10);
}

#[test]
fn fling_stops_at_the_edge() {
    let mut f = flick();
    f.flick(-16.0, 10);
    f.step();
    assert!(!f.step(), "nothing to fling past the top");
    assert_eq!(f.first_row(), 0);
}

/// A page with a scroll area in it, as offsets (page, inner) after the last layout.
#[derive(Default)]
struct Nested {
    offsets: (f32, f32),
}

impl App for Nested {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let mut inner = None;
        let (_, page) = ui.scroll().w_fill().h(200).children_with_response(|ui| {
            let area = ui.scroll().w_fill().h(100).children_with_response(|ui| {
                for i in 0..20 {
                    ui.text(format_args!("Inner {i}"));
                }
            });
            inner = Some(area.1);
            for i in 0..30 {
                ui.text(format_args!("Page {i}"));
            }
        });
        self.offsets = (ui.scroll_offset(&page), ui.scroll_offset(&inner.unwrap()));
    }
}

#[test]
fn a_gesture_keeps_to_its_area_and_the_next_one_at_its_edge_moves_the_area_around() {
    let (mut harness, mut since) = (gliding(Nested::default()), 0);
    let mut at = |ms: u64, scroll: f32, touch: bool| {
        frame_at(&mut harness, &mut since, ms, |input| {
            input.pointer = Some((50.0, 30.0));
            (input.scroll, input.touch_scroll, input.down) = (scroll, touch, touch);
            // The finger lifts in the frame after it moved, and later touches the trackpad again.
            input.released = !touch && ms == 64;
            input.scroll_began = ms == 864;
        });
        harness.app.offsets
    };
    at(0, 0.0, false);
    // A drag past the inner area's end stops there, and its fling does not carry on outside.
    for ms in [16, 32, 48] {
        at(ms, 150.0, true);
    }
    at(64, 0.0, false);
    let (page, inner) = at(400, 0.0, false);
    assert!(page == 0.0 && inner > 200.0, "{page} {inner}");
    // After a pause, a new gesture moves the page, and keeps to it even back past where it
    // started.
    at(800, 50.0, false);
    assert_eq!(at(816, 0.0, false), (50.0, inner));
    at(832, -400.0, false);
    assert_eq!(at(848, 0.0, false), (0.0, inner));
    // A finger touching the trackpad starts the next one at once, in the innermost area with
    // room again.
    at(864, -50.0, false);
    assert_eq!(at(880, 0.0, false), (0.0, inner - 50.0));
}

/// A sheet larger than its area both ways, as offsets (across, down) after the last layout.
#[derive(Default)]
struct Sheet {
    offsets: (f32, f32),
}

impl App for Sheet {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let (_, sheet) = ui.scroll().both_axes().w(200).h(100).children_with_response(|ui| {
            for row in 0..30 {
                ui.row().children(|ui| {
                    for column in 0..10 {
                        ui.text(format_args!("{row}:{column}")).w(60);
                    }
                });
            }
        });
        self.offsets = (ui.scroll_offset_x(&sheet), ui.scroll_offset(&sheet));
    }
}

#[test]
fn an_area_scrolling_both_ways_moves_and_flings_diagonally() {
    let (mut harness, mut since) = (gliding(Sheet::default()), 0);
    let mut at = |ms: u64, (dx, dy): (f32, f32), touch: bool| {
        frame_at(&mut harness, &mut since, ms, |input| {
            input.pointer = Some((100.0, 50.0));
            (input.scroll_x, input.scroll) = (dx, dy);
            (input.touch_scroll, input.down) = (touch, touch);
            input.released = !touch && ms == 112;
        });
        harness.app.offsets
    };
    at(0, (0.0, 0.0), false);
    at(16, (40.0, 30.0), false);
    assert_eq!(at(32, (0.0, 0.0), false), (40.0, 30.0));
    // A finger moves it both ways at once, and it glides on both ways after the lift.
    for ms in [48, 64, 80, 96] {
        at(ms, (8.0, 6.0), true);
    }
    let lifted = at(112, (0.0, 0.0), false);
    let (x, y) = at(200, (0.0, 0.0), false);
    assert!(
        lifted.0 >= 72.0 && x > lifted.0 && y > lifted.1,
        "{lifted:?} {x} {y}"
    );
}

/// A page that scrolls, with a canvas taking pinches at its top left.
#[derive(Default)]
struct Zoomable {
    pinch: Option<cpui::Pinch>,
    page: f32,
}

impl App for Zoomable {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let mut canvas = None;
        let (_, page) = ui.scroll().w_fill().h(200).children_with_response(|ui| {
            canvas = Some(ui.canvas(100, 100).paint(|_| {}));
            for i in 0..30 {
                ui.text(format_args!("Line {i}"));
            }
        });
        self.pinch = ui.pinch_on(&canvas.unwrap());
        self.page = ui.scroll_offset(&page);
    }
}

#[test]
fn command_with_the_wheel_pinches_a_widget_taking_pinches_and_scrolls_elsewhere() {
    let mut harness = large(Zoomable::default());
    harness.frame();
    harness.frame();
    let wheel = |harness: &mut Harness<Zoomable>, at: (f32, f32), scroll: f32| {
        (
            harness.ctx.input.pointer,
            harness.ctx.input.command,
            harness.ctx.input.scroll,
        ) = (Some(at), true, scroll);
        harness.frame();
    };
    // Down over the canvas zooms out about the pointer, from the canvas's top left, and does not
    // scroll.
    wheel(&mut harness, (50.0, 40.0), 40.0);
    let pinch = harness.app.pinch.unwrap();
    assert!(
        (pinch.factor - (-0.2f32).exp()).abs() < 1e-5,
        "{}",
        pinch.factor
    );
    assert_eq!((pinch.center, harness.app.page), ((50.0, 40.0), 0.0));
    // Away from it, the page scrolls.
    wheel(&mut harness, (300.0, 40.0), 40.0);
    assert_eq!((harness.app.pinch, harness.app.page), (None, 40.0));
}

#[derive(Default)]
struct Layers {
    menu_open: bool,
    scrim: bool,
    menu_clicks: u32,
    base_clicks: u32,
}

impl App for Layers {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20.0).w_fill()).children(|ui| {
            let anchor = Rect::new(20.0, 20.0, 100.0, 30.0);
            if self.menu_open {
                ui.overlay(Place::Below(anchor)).style(Style::column()).children(|ui| {
                    self.menu_clicks += u32::from(ui.button("浮层按钮").clicked());
                });
            }
            // The overlay is above, though the button below is declared later.
            ui.container(Style::column().padding(Edges::xy(0.0, 34.0))).children(|ui| {
                self.base_clicks += u32::from(ui.button("底层按钮").clicked());
            });
            if self.scrim {
                ui.overlay(Place::Fill).style(Style::default()).children(|_| {});
            }
        });
    }
}

#[test]
fn overlays_receive_the_pointer_before_the_base_layer() {
    let mut harness = large(Layers {
        menu_open: true,
        ..Layers::default()
    });
    harness.frame();
    harness.frame();
    let at = harness.get(Role::Button, "浮层按钮").center();
    harness.click_at(at);
    assert_eq!((harness.app.menu_clicks, harness.app.base_clicks), (1, 0));

    // An empty full-window overlay blocks everything below, like a dialog scrim.
    harness.app.scrim = true;
    harness.frame();
    harness.click_at(at);
    assert_eq!((harness.app.menu_clicks, harness.app.base_clicks), (1, 0));
}

#[test]
fn a_release_and_the_next_press_in_one_frame_count_as_two_clicks() {
    let mut harness = large(Form::default());
    harness.frame();
    let at = harness.get(Role::Button, "按钮").center();
    harness.press_at(at);
    (
        harness.ctx.input.released,
        harness.ctx.input.pressed,
        harness.ctx.input.down,
    ) = (true, true, true);
    harness.frame();
    assert_eq!(harness.app.clicks, 1);
    harness.release();
    assert_eq!(harness.app.clicks, 2);
}

#[test]
fn a_press_and_release_in_one_frame_is_one_click() {
    let mut harness = large(Form::default());
    harness.frame();
    harness.ctx.input.pointer = Some(harness.get(Role::Button, "按钮").center());
    (harness.ctx.input.pressed, harness.ctx.input.released) = (true, true);
    harness.frame();
    assert_eq!(harness.app.clicks, 1);
}

#[test]
fn focusing_the_focused_widget_every_frame_lets_the_window_idle() {
    #[derive(Default)]
    struct Palette {
        query: String,
        passes: u32,
    }
    impl App for Palette {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.passes += 1;
            let search = ui.text_input(&mut self.query).response();
            ui.focus(&search);
        }
    }
    // Focus ring motion would request redraws itself.
    let theme = Theme {
        motion: 0.0,
        ..Theme::light()
    };
    let mut harness = Harness::with(Setup::new().size(600, 400).theme(theme), Palette::default());
    harness.frame();
    let before = harness.app.passes;
    let output = harness.frame();
    assert_eq!(harness.app.passes, before + 1, "an idle frame builds once");
    assert!(!output.repaint);
}

/// A later area with the same id starts at the top.
#[test]
fn a_scroll_area_that_disappears_forgets_its_offset() {
    struct Pages {
        shown: bool,
        first: Rect,
    }
    impl App for Pages {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if self.shown {
                ui.scroll().h(100).children(|ui| {
                    for i in 0..40 {
                        let r = ui.button(format_args!("第 {i} 项")).response();
                        if i == 0 {
                            self.first = r.rect();
                        }
                    }
                });
            }
        }
    }
    let mut harness = large(Pages {
        shown: true,
        first: Rect::default(),
    });
    harness.frame();
    let top = harness.app.first.y;
    harness.scroll_at((20.0, 50.0), 0.0, 300.0);
    harness.frame();
    assert!(harness.app.first.y < top, "has scrolled");
    harness.app.shown = false;
    harness.frame();
    harness.app.shown = true;
    harness.frame();
    harness.frame();
    assert_eq!(
        harness.app.first.y, top,
        "starts from the top when it reappears"
    );
}

#[test]
fn scrolling_a_page_with_a_nested_scroll_area_builds_once_per_frame() {
    #[derive(Default)]
    struct Page {
        passes: u32,
        inner_y: f32,
    }
    impl App for Page {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.passes += 1;
            ui.scroll().fill().children(|ui| {
                ui.column().w_fill().gap(12).children(|ui| {
                    ui.scroll().w_fill().h(120).children(|ui| {
                        self.inner_y = ui.button("Inner").response().rect().y;
                        for i in 0..20 {
                            ui.text(format_args!("Inner {i}"));
                        }
                    });
                    for i in 0..30 {
                        ui.text(format_args!("Row {i}"));
                    }
                });
            });
        }
    }

    let mut harness = large(Page::default());
    harness.frame();
    harness.frame();
    let top = harness.app.inner_y;
    // Moving the inner area is no layout change.
    for step in 0..3 {
        let passes = harness.app.passes;
        harness.scroll_at((20.0, 300.0), 0.0, 25.0);
        assert_eq!(harness.app.passes, passes + 1, "step {step}");
    }
    assert!(harness.app.inner_y < top, "the page scrolled");
}
