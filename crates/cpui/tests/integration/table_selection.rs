//! Multiple selection in tables.

use crate::common::window;

use std::collections::BTreeSet;

use cpui::accesskit::Role;
use cpui::{Align, App, Key, ScrollMetrics, TableColumn, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Page {
    picked: BTreeSet<usize>,
    last: Option<usize>,
    changes: u32,
    /// Shows 3 rows instead of 8.
    shrunk: bool,
    /// Leaves the last chosen row to the table.
    unbound: bool,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [TableColumn::new("名称")];
        let rows = if self.shrunk { 3 } else { 8 };
        let table = ui.table(&columns, rows).row_height(20.0).h(240).selection(&mut self.picked);
        let table = if self.unbound {
            table
        } else {
            table.selected(&mut self.last)
        };
        let result = table.show(|row, i| {
            row.text(format_args!("第 {i} 行"));
        });
        self.changes += u32::from(result.changed());
    }
}

fn click(harness: &mut Harness<Page>, row: usize, command: bool, shift: bool) {
    let rows = harness.all(Role::Row);
    harness.hold_command(command);
    harness.hold_shift(shift);
    harness.click_at(rows[row].center());
    harness.hold_command(false);
    harness.hold_shift(false);
}

fn picked(harness: &Harness<Page>) -> Vec<usize> {
    harness.app.picked.iter().copied().collect()
}

#[test]
fn clicks_select_one_row_toggle_with_command_and_extend_with_shift() {
    let mut harness = window(Page::default());
    click(&mut harness, 1, false, false);
    assert_eq!((picked(&harness), harness.app.last), (vec![1], Some(1)));
    click(&mut harness, 4, true, false);
    assert_eq!(picked(&harness), [1, 4]);
    click(&mut harness, 4, true, false);
    assert_eq!(picked(&harness), [1]);
    // Shift selects from the last anchor.
    click(&mut harness, 6, false, true);
    assert_eq!(picked(&harness), [4, 5, 6]);
    click(&mut harness, 2, false, true);
    assert_eq!(picked(&harness), [2, 3, 4]);
    click(&mut harness, 0, false, false);
    assert_eq!(picked(&harness), [0]);
    let rows = harness.all(Role::Row);
    let selected: Vec<_> = rows.iter().map(|row| row.node.is_selected()).collect();
    assert_eq!(selected[..2], [Some(true), Some(false)]);
}

#[test]
fn the_keyboard_moves_extends_and_selects_all() {
    let mut harness = window(Page::default());
    click(&mut harness, 2, false, false);
    harness.key(Key::Down);
    assert_eq!(picked(&harness), [3]);
    harness.hold_shift(true);
    harness.key(Key::Down);
    harness.key(Key::Down);
    assert_eq!(
        picked(&harness),
        [3, 4, 5],
        "Shift with an arrow extends from the anchor"
    );
    harness.key(Key::Up);
    assert_eq!(picked(&harness), [3, 4]);
    harness.hold_shift(false);
    harness.key(Key::SelectAll);
    assert_eq!(picked(&harness), (0..8).collect::<Vec<_>>());
    let changes = harness.app.changes;
    harness.key(Key::SelectAll);
    harness.frame();
    assert_eq!(harness.app.changes, changes);
}

#[test]
fn rows_that_are_gone_leave_the_selection() {
    let mut harness = window(Page::default());
    click(&mut harness, 6, false, false);
    let changes = harness.app.changes;
    harness.app.shrunk = true;
    harness.frame();
    assert_eq!((picked(&harness), harness.app.last), (vec![], None));
    assert!(harness.app.changes > changes, "reported as a change");
    // Back, row 6 is another record: it stays deselected, so Enter activates nothing.
    harness.app.shrunk = false;
    harness.frame();
    assert_eq!((picked(&harness), harness.app.last), (vec![], None));
    // Shift selects from the target, as the anchor is gone too.
    click(&mut harness, 1, false, true);
    assert_eq!(picked(&harness), [1]);
}

#[test]
fn a_secondary_click_keeps_a_selection_it_lands_on() {
    let mut harness = window(Page::default());
    click(&mut harness, 1, false, false);
    click(&mut harness, 3, false, true);
    let rows = harness.all(Role::Row);
    let secondary = |harness: &mut Harness<Page>, row: usize| {
        harness.secondary_click_at(rows[row].center());
        harness.frame();
    };
    secondary(&mut harness, 2);
    assert_eq!(picked(&harness), [1, 2, 3]);
    secondary(&mut harness, 6);
    assert_eq!(picked(&harness), [6]);
}

/// Where the text `value` is shown.
fn shown<A: App>(harness: &Harness<A>, value: &str) -> cpui::accesskit::Rect {
    harness.get(Role::Label, value).node.bounds().unwrap()
}

struct Wide;

impl App for Wide {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [
            TableColumn::new("名称").w(120).resizable().align(Align::End),
            TableColumn::new("大小"),
        ];
        ui.table(&columns, 3).row_height(20.0).show(|row, i| {
            row.text(format_args!("甲{i}"));
            row.text(format_args!("乙{i}"));
        });
    }
}

/// No narrower than the minimum; a double click restores the declared width.
#[test]
fn dragging_a_header_edge_resizes_the_column() {
    let mut harness = window(Wide);
    // Left edges of the second column's header and body text.
    let second = |harness: &Harness<Wide>| (shown(harness, "大小").x0, shown(harness, "乙0").x0);
    assert_eq!(
        second(&harness),
        (145.0, 145.0),
        "border 1, padding 12, first column 120, gap 12"
    );
    assert_eq!(
        (shown(&harness, "名称").x1, shown(&harness, "甲0").x1),
        (133.0, 133.0),
        "the handle takes nothing from its column"
    );
    // The handle is 7 wide, in the gap after the column, centered at 139.5.
    let drag = |harness: &mut Harness<Wide>, from: f32, x: f32| {
        harness.press_at((from, 11.0));
        harness.move_to((x, 11.0));
        harness.release();
        harness.frame();
    };
    drag(&mut harness, 139.5, 219.5);
    assert_eq!(
        second(&harness),
        (225.0, 225.0),
        "the handle's centre follows the pointer: 80 wider"
    );
    drag(&mut harness, 219.5, 20.0);
    assert_eq!(
        second(&harness),
        (65.0, 65.0),
        "not below the minimum width of 40"
    );
    // The handle is now at 13 + 40 + 6.5.
    let at = (59.5, 11.0);
    harness.click_at(at);
    harness.click_at(at);
    harness.frame();
    assert_eq!(second(&harness), (145.0, 145.0));
}

/// The app's empty vector gets filled; drags write to it and its widths are used.
#[derive(Default)]
struct Kept {
    widths: Vec<f32>,
}

impl App for Kept {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [
            TableColumn::new("名称").w(120).resizable(),
            TableColumn::new("大小"),
        ];
        let table = ui.table(&columns, 3).row_height(20.0);
        table.column_widths(&mut self.widths).show(|row, i| {
            row.text(format_args!("甲{i}"));
            row.text(format_args!("乙{i}"));
        });
    }
}

#[test]
fn column_widths_can_be_bound_to_the_application() {
    let mut harness = window(Kept::default());
    assert_eq!(
        harness.app.widths,
        [-1.0, -1.0],
        "columns never dragged are negative"
    );
    let second = |harness: &Harness<Kept>| shown(harness, "乙0").x0;
    harness.press_at((139.5, 11.0));
    assert_eq!(
        harness.app.widths,
        [-1.0, -1.0],
        "a press alone records no width"
    );
    harness.move_to((219.5, 11.0));
    harness.release();
    harness.frame();
    assert_eq!(harness.app.widths, [200.0, -1.0]);
    assert_eq!(second(&harness), 225.0);
    harness.app.widths = vec![60.0, -1.0];
    harness.frame();
    harness.frame();
    assert_eq!(second(&harness), 85.0);
}

/// The column's own left edge moves as the one before it takes the room it gives up.
struct AfterFill(Vec<f32>);

impl App for AfterFill {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [
            TableColumn::new("名称"),
            TableColumn::new("大小").w(200).resizable(),
        ];
        let table = ui.table(&columns, 0).column_widths(&mut self.0);
        table.show(|_, _| {});
    }
}

#[test]
fn a_column_after_a_filling_one_narrows_as_far_as_the_pointer_moves() {
    let mut harness = window(AfterFill(Vec::new()));
    // The column ends at 400 - 13; its handle is centered 6.5 past that.
    harness.press_at((393.5, 11.0));
    harness.move_to((383.5, 11.0));
    for _ in 0..3 {
        harness.frame();
    }
    assert_eq!(harness.app.0, [-1.0, 190.0]);
}

/// Columns of 300 and 200 in the 360 beside a strip, as beside an app's sidebar, and then in a
/// scroll area there that scrolls across itself.
#[derive(Default)]
struct Panned {
    wrapped: bool,
    widths: Vec<f32>,
    across: Option<ScrollMetrics>,
}

impl App for Panned {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.row().w_fill().gap(0).children(|ui| {
            ui.column().w(40).children(|_| {});
            let mut table = |ui: &mut Ui<'_>| {
                let columns = [
                    TableColumn::new("名称").w(300).resizable(),
                    TableColumn::new("大小").w(200).resizable(),
                ];
                let table = ui.table(&columns, 1).column_widths(&mut self.widths);
                let table = table.show(|row, _| {
                    row.text("甲");
                    row.text("乙");
                });
                self.across = ui.scroll_metrics_x(&table.response());
            };
            ui.column().fill().children(|ui| match self.wrapped {
                true => {
                    ui.scroll().flex_row().w_fill().children(table);
                }
                false => table(ui),
            });
        });
    }
}

#[test]
fn columns_wider_than_the_table_scroll_across_with_their_headers() {
    let mut harness = window(Panned::default());
    harness.frame();
    let across = |harness: &Harness<Panned>| {
        let m = harness.app.across.unwrap();
        (m.offset, m.viewport, m.extent)
    };
    assert_eq!(
        across(&harness),
        (0.0, 358.0, 536.0),
        "the table keeps its place"
    );
    // The wheel over the header scrolls as over the rows.
    harness.scroll_at((200.0, 11.0), 40.0, 0.0);
    harness.frame();
    assert_eq!(
        (shown(&harness, "大小").x0, shown(&harness, "乙").x0),
        (325.0, 325.0)
    );
    // Past the first column's edge, the second's, out of view until focused.
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    let edge = harness.get(Role::Splitter, "大小").node.bounds().unwrap();
    assert!(edge.x1 <= 400.0, "{edge:?}");
    // Then the table, which Left and Right scroll.
    harness.key(Key::Tab);
    let from = across(&harness).0;
    harness.key(Key::Left);
    harness.frame();
    assert_eq!(across(&harness).0, from - 40.0);
    harness.app.widths = vec![150.0, 100.0];
    harness.frame();
    harness.frame();
    assert_eq!(across(&harness), (0.0, 358.0, 358.0), "they fit again");
    (harness.app.wrapped, harness.app.widths) = (true, Vec::new());
    harness.frame();
    harness.frame();
    assert_eq!(
        across(&harness),
        (0.0, 536.0, 536.0),
        "the area around scrolls"
    );
}

/// With nothing selected, keys toward the end start from the end, as in a list box.
#[test]
fn without_a_selection_keys_start_from_the_end_they_point_to() {
    for (key, row) in [
        (Key::Down, 0),
        (Key::PageDown, 0),
        (Key::Home, 0),
        (Key::Up, 7),
        (Key::PageUp, 7),
        (Key::End, 7),
    ] {
        let mut harness = window(Page::default());
        harness.key(Key::Tab);
        harness.key(key);
        assert_eq!(harness.app.last, Some(row), "{key:?}");
    }
}

/// The edge is a Tab stop: arrows step the width, Enter restores the declared one.
#[test]
fn the_keyboard_resizes_a_column_from_its_edge() {
    let mut harness = window(Wide);
    let second = |harness: &Harness<Wide>| shown(harness, "乙0").x0;
    let edge = harness.get(Role::Splitter, "名称").node;
    let range = (edge.min_numeric_value(), edge.max_numeric_value());
    assert_eq!(edge.numeric_value(), Some(120.0));
    assert_eq!(range.0, Some(40.0));
    assert!(range.1 >= Some(120.0));
    harness.key(Key::Tab);
    harness.key(Key::Right);
    harness.frame();
    assert_eq!(second(&harness), 161.0);
    assert_eq!(
        harness.get(Role::Splitter, "名称").node.numeric_value(),
        Some(136.0)
    );
    for _ in 0..8 {
        harness.key(Key::Left);
    }
    harness.frame();
    assert_eq!(second(&harness), 65.0, "not below the minimum width of 40");
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(second(&harness), 145.0);
}
