//! Dragging and dropping in a window: the threshold that keeps clicks, drop targets, Escape,
//! scrolling at an edge, and dropping outside the window.

use crate::common::{sized, window};
use cpui::accesskit::Role;
use cpui::{App, CursorIcon, DragEnd, DragOut, Key, Shortcut, Style, Ui};
use cpui_test::Harness;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DragTab(usize);

struct TabsApp {
    tabs: Vec<&'static str>,
    clicks: u32,
    hovered_target: Option<usize>,
    last_relative: Option<(f32, f32)>,
    outside_dragging: bool,
    detached: Option<&'static str>,
}

impl Default for TabsApp {
    fn default() -> Self {
        Self {
            tabs: vec!["main.rs", "lib.rs", "Cargo.toml"],
            clicks: 0,
            hovered_target: None,
            last_relative: None,
            outside_dragging: false,
            detached: None,
        }
    }
}

impl App for TabsApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.hovered_target = None;
        self.last_relative = None;
        self.outside_dragging = ui.drag_outside_window();

        let mut moved = None;
        ui.container(Style::row().p(16).gap(12)).children(|ui| {
            for (i, &title) in self.tabs.iter().enumerate() {
                let r = ui.key(title, |ui| ui.button(title).response());
                if r.clicked() {
                    self.clicks += 1;
                }
                ui.drag_source(&r, || DragTab(i));
                let mut target = ui.drop_target::<DragTab>(&r);
                if target.hovered() {
                    self.hovered_target = Some(i);
                    self.last_relative = target.pointer_relative();
                }
                if let Some(DragTab(from)) = target.drop() {
                    moved = Some((from, i));
                }
            }
        });
        if let Some(DragTab(i)) = ui.drag_payload::<DragTab>() {
            let title = self.tabs[*i];
            ui.drag_preview(|ui| {
                ui.text(title);
            });
        }
        if let Some(DragTab(from)) = ui.take_dropped_outside::<DragTab>() {
            self.detached = Some(self.tabs.remove(from));
        }
        if let Some((from, to)) = moved
            && from != to
        {
            let tab = self.tabs.remove(from);
            self.tabs.insert(to, tab);
        }
    }
}

#[test]
fn dragging_past_threshold_reorders_tabs_and_suppresses_click() {
    let mut harness = sized(TabsApp::default(), 500.0, 200.0);
    let from = harness.get(Role::Button, "main.rs").center();
    let to = harness.get(Role::Button, "Cargo.toml").center();

    // A small movement still clicks.
    harness.press_at(from);
    harness.move_to((from.0 + 2.0, from.1));
    harness.release();
    assert_eq!(harness.app.clicks, 1);
    assert_eq!(harness.app.tabs, ["main.rs", "lib.rs", "Cargo.toml"]);

    // Drag past threshold onto Cargo.toml: cursor becomes Grabbing, target hovers, drop reorders,
    // and source click is suppressed.
    harness.press_at(from);
    let out = harness.move_to(to);
    assert_eq!(out.cursor, CursorIcon::Grabbing);
    assert_eq!(harness.app.hovered_target, Some(2));
    let (rx, ry) = harness.app.last_relative.expect("normalized relative coords");
    assert!((0.3..=0.7).contains(&rx) && (0.3..=0.7).contains(&ry));

    harness.release();
    assert_eq!(harness.app.clicks, 1, "drag release does not fire click");
    assert_eq!(harness.app.tabs, ["lib.rs", "Cargo.toml", "main.rs"]);
}

#[derive(Default)]
struct InDialog {
    name: String,
    opened: bool,
    dropped: bool,
}

impl App for InDialog {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !std::mem::replace(&mut self.opened, true) {
            ui.open_dialog("move");
        }
        ui.dialog("move").title("Move").children(|ui| {
            let card = ui.button("Card").response();
            ui.drag_source(&card, || 1_u8);
            ui.text_input(&mut self.name).w(200);
            let bin = ui.button("Bin").response();
            self.dropped |= ui.drop_target::<u8>(&bin).drop().is_some();
        });
    }
}

#[test]
fn escape_cancels_a_drag_and_leaves_the_dialog_it_is_in() {
    let mut harness = window(InDialog::default());
    let (card, bin) = (
        harness.get(Role::Button, "Card").center(),
        harness.get(Role::Button, "Bin").center(),
    );
    harness.press_at(card);
    let field = harness.only(Role::TextInput).center();
    assert_eq!(
        harness.move_to(field).cursor,
        CursorIcon::Grabbing,
        "over a text field too"
    );
    harness.key(Key::Escape);
    harness.release_at(bin);
    let open = !harness.all(Role::Dialog).is_empty();
    assert!(open && !harness.app.dropped);
}

#[test]
fn releasing_outside_window_triggers_detach() {
    let mut harness = sized(TabsApp::default(), 500.0, 200.0);
    let from = harness.get(Role::Button, "lib.rs").center();

    harness.press_at(from);
    // Move past threshold, then outside the window bounds.
    harness.move_to((-20.0, 50.0));
    assert!(harness.app.outside_dragging);

    harness.release();
    assert_eq!(harness.app.detached, Some("lib.rs"));
    assert_eq!(harness.app.tabs, ["main.rs", "Cargo.toml"]);
}

#[derive(Default)]
struct Rows {
    first: f32,
}

impl App for Rows {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.scroll().h(100).w(200).children(|ui| {
            for i in 0..20 {
                let row = ui.key(i, |ui| {
                    ui.button(format_args!("Row {i}")).w_fill().response()
                });
                ui.drag_source(&row, || i);
                if i == 0 {
                    self.first = row.rect().y;
                }
            }
        });
    }
}

#[test]
fn a_drag_near_the_edge_of_a_scroll_area_scrolls_it_to_the_end() {
    let mut harness = window(Rows::default());
    let row = harness.get(Role::Button, "Row 0").center();
    harness.press_at(row);
    let top = harness.app.first;
    assert!(
        harness.move_to((row.0, 95.0)).repaint,
        "frames come while it scrolls"
    );
    // And stop at the end.
    harness.settle();
    let last = harness.get(Role::Button, "Row 19").node.bounds().unwrap();
    assert!(
        harness.app.first < top && last.y1 <= 100.5,
        "scrolled to the end"
    );
}

struct Tasks {
    tasks: Vec<&'static str>,
    moves: Vec<(usize, usize)>,
}

impl App for Tasks {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let moved = ui.reorderable(&mut self.tasks, |task| *task).w_fill().show(|ui, task, _| {
            ui.row().h(30).children(|ui| {
                ui.text(*task);
            });
        });
        self.moves.extend(moved);
    }
}

/// The middle of the item showing `task`.
fn task(harness: &Harness<Tasks>, task: &str) -> (f32, f32) {
    harness.get(Role::Label, task).center()
}

fn tasks() -> Harness<Tasks> {
    window(Tasks {
        tasks: vec!["A", "B", "C", "D"],
        moves: Vec::new(),
    })
}

/// An item dragged past the middle of the items after it takes their place when let go, not
/// before; Escape puts it back, and carrying ends if the item is removed.
#[test]
fn a_dragged_item_moves_past_the_middle_of_its_neighbors() {
    let mut harness = tasks();
    let a = task(&harness, "A");
    harness.press_at(a);
    // Its bottom passes the middles of B and C, not of D.
    harness.move_to((a.0, a.1 + 50.0));
    harness.frame();
    assert_eq!(
        harness.app.tasks,
        ["A", "B", "C", "D"],
        "moved only when let go"
    );
    harness.release();
    assert_eq!(
        (harness.app.tasks.as_slice(), harness.app.moves.as_slice()),
        (&["B", "C", "A", "D"][..], &[(0, 2)][..])
    );

    let a = task(&harness, "A");
    harness.press_at(a);
    harness.move_to((a.0, a.1 - 60.0));
    harness.key(Key::Escape);
    harness.release();
    assert_eq!(harness.app.tasks, ["B", "C", "A", "D"]);

    // The application may remove the item it carries.
    let c = task(&harness, "C");
    harness.press_at(c);
    harness.move_to((c.0, c.1 + 40.0));
    harness.app.tasks.retain(|&task| task != "C");
    harness.frame();
    harness.release();
    assert_eq!(harness.app.tasks, ["B", "A", "D"]);
}

/// Each item takes focus, Alt with an arrow moves it, and screen readers know its place.
#[test]
fn alt_and_an_arrow_move_the_focused_item() {
    let mut harness = tasks();
    let c = task(&harness, "C");
    harness.click_at(c);
    harness.ctx.input.shortcuts.push(Shortcut::new(Key::Up).alt());
    harness.key(Key::Up);
    assert_eq!(
        (harness.app.tasks.as_slice(), harness.app.moves.as_slice()),
        (&["A", "C", "B", "D"][..], &[(2, 1)][..])
    );
    assert_eq!(harness.only(Role::List).node.size_of_set(), Some(4));
}

struct LinkApp {
    drag: DragOut,
    shown: bool,
    ended: Vec<DragEnd>,
    clicks: u32,
}

impl App for LinkApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.shown {
            return;
        }
        let link = ui.button("Link").response();
        self.clicks += u32::from(link.clicked());
        self.ended.extend(ui.drag_out(&link, || self.drag.clone()));
    }
}

#[test]
fn dragging_out_hands_the_payload_to_the_system_once_and_reports_how_it_ended() {
    let link = LinkApp {
        drag: DragOut::text("https://example.com"),
        shown: true,
        ended: Vec::new(),
        clicks: 0,
    };
    let mut harness = window(link);
    let at = harness.get(Role::Button, "Link").center();

    // A small movement is a click.
    harness.press_at(at);
    assert!(harness.move_to((at.0 + 2.0, at.1)).drag_out.is_none());
    harness.release();
    assert_eq!(harness.app.clicks, 1);

    // Past the threshold the drag goes to the system, once, and the release is not a click.
    harness.press_at(at);
    let out = harness.move_to((at.0 + 12.0, at.1));
    assert_eq!(out.drag_out, Some(DragOut::text("https://example.com")));
    assert!(harness.move_to((at.0 + 20.0, at.1)).drag_out.is_none());
    harness.release();
    assert_eq!(harness.app.clicks, 1);

    // How it ended is reported on the frame after, once.
    harness.ctx.input.drag_ended = Some(DragEnd::Dropped);
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.ended, [DragEnd::Dropped]);

    // A source that is gone when it ends does not keep the next drag from starting.
    harness.release();
    harness.press_at(at);
    harness.move_to((at.0 + 12.0, at.1));
    harness.app.shown = false;
    harness.ctx.input.drag_ended = Some(DragEnd::Cancelled);
    harness.frame();
    harness.app.shown = true;
    harness.release();
    harness.press_at(at);
    assert!(harness.move_to((at.0 + 12.0, at.1)).drag_out.is_some());

    // A drag of nothing does not start.
    harness.release();
    harness.app.drag = DragOut::text("");
    harness.press_at(at);
    assert!(harness.move_to((at.0 + 12.0, at.1)).drag_out.is_none());
}
