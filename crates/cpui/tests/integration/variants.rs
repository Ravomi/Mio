//! Indeterminate checkboxes, line tabs, range sliders, sidebar items and unframed inputs.

use crate::common::window;
use cpui::accesskit::{Action, AriaCurrent, Role, Toggled};
use cpui::{App, IconName, Key, Ui};
use cpui_test::Harness;

struct Boxes {
    items: [bool; 3],
    changes: u32,
}

impl App for Boxes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let count = self.items.iter().filter(|on| **on).count();
        let mut all = count == self.items.len();
        let some = count > 0 && !all;
        if ui.checkbox(&mut all, "All").indeterminate(some).changed() {
            self.items.fill(all);
            self.changes += 1;
        }
        for (i, item) in self.items.iter_mut().enumerate() {
            ui.checkbox(item, format_args!("Item {i}"));
        }
    }
}

#[test]
fn an_indeterminate_checkbox_reports_mixed_and_checks_when_clicked() {
    let mut harness = window(Boxes {
        items: [true, false, false],
        changes: 0,
    });
    assert_eq!(
        harness.get(Role::CheckBox, "All").node.toggled(),
        Some(Toggled::Mixed)
    );
    harness.click(Role::CheckBox, "All");
    harness.frame();
    assert_eq!((harness.app.items, harness.app.changes), ([true; 3], 1));
    assert_eq!(
        harness.get(Role::CheckBox, "All").node.toggled(),
        Some(Toggled::True)
    );
    harness.click(Role::CheckBox, "All");
    harness.frame();
    assert_eq!(harness.app.items, [false; 3]);
    assert_eq!(
        harness.get(Role::CheckBox, "All").node.toggled(),
        Some(Toggled::False)
    );
    harness.click(Role::CheckBox, "Item 1");
    harness.frame();
    assert_eq!(
        harness.get(Role::CheckBox, "All").node.toggled(),
        Some(Toggled::Mixed)
    );
}

struct Pages {
    page: u8,
    line: bool,
}

impl App for Pages {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let tabs = [(0, "One"), (1, "Two"), (2, "Three")];
        let line = self.line;
        ui.tabs(&mut self.page, &tabs).when(line, |t| t.line());
    }
}

#[test]
fn line_tabs_switch_like_the_default_ones_and_are_as_tall() {
    let mut plain = window(Pages {
        page: 0,
        line: false,
    });
    let mut harness = window(Pages {
        page: 0,
        line: true,
    });
    let height = |harness: &Harness<Pages>| {
        let b = harness.only(Role::TabList).node.bounds().unwrap();
        b.y1 - b.y0
    };
    assert_eq!(height(&harness), height(&plain));
    for harness in [&mut plain, &mut harness] {
        harness.click(Role::Tab, "Three");
        assert_eq!(harness.app.page, 2);
        harness.key(Key::Tab);
        harness.key(Key::Left);
        assert_eq!(harness.app.page, 1);
        assert_eq!(harness.get(Role::Tab, "Two").node.is_selected(), Some(true));
    }
    // Text is vertically centered, as in the default style.
    let middle = |harness: &Harness<Pages>| harness.get(Role::Tab, "Two").center().1;
    assert!((middle(&harness) - middle(&plain)).abs() <= 1.0);
}

struct Range {
    low: i32,
    high: i32,
    changes: u32,
}

impl App for Range {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // 216 wide minus the 16 thumb: 2 px of track per unit.
        let slider = ui.range_slider(&mut self.low, &mut self.high, 0..=100);
        self.changes += u32::from(slider.w(216).changed());
    }
}

/// (value, min, max) of both thumbs.
fn thumbs(harness: &Harness<Range>) -> Vec<(f64, f64, f64)> {
    (harness.all(Role::Slider).iter())
        .map(|thumb| {
            let n = &thumb.node;
            let value = n.numeric_value().unwrap();
            (
                value,
                n.min_numeric_value().unwrap(),
                n.max_numeric_value().unwrap(),
            )
        })
        .collect()
}

fn drag(harness: &mut Harness<Range>, value: f32, to: f32) {
    let b = harness.get(Role::Slider, "Minimum").node.bounds().unwrap();
    let x = |value: f32| b.x0 as f32 + 8.0 + 2.0 * value;
    let y = ((b.y0 + b.y1) / 2.0) as f32;
    harness.press_at((x(value), y));
    harness.move_to((x(to), y));
    harness.release();
}

#[test]
fn a_range_slider_moves_the_nearer_thumb_and_keeps_them_in_order() {
    let mut harness = window(Range {
        low: 20,
        high: 80,
        changes: 0,
    });
    assert_eq!(thumbs(&harness), [(20.0, 0.0, 80.0), (80.0, 20.0, 100.0)]);
    drag(&mut harness, 30.0, 40.0);
    assert_eq!((harness.app.low, harness.app.high), (40, 80));
    drag(&mut harness, 70.0, 90.0);
    assert_eq!((harness.app.low, harness.app.high), (40, 90));
    // The high thumb cannot pass the low one.
    drag(&mut harness, 90.0, 10.0);
    assert_eq!((harness.app.low, harness.app.high), (40, 40));
    // When they coincide, pressing right grabs the high one and left the low one.
    drag(&mut harness, 45.0, 60.0);
    assert_eq!((harness.app.low, harness.app.high), (40, 60));
    drag(&mut harness, 35.0, 30.0);
    assert_eq!((harness.app.low, harness.app.high), (30, 60));
    let changes = harness.app.changes;
    harness.frame();
    assert_eq!(harness.app.changes, changes, "no change reported when idle");
}

#[test]
fn each_thumb_of_a_range_slider_takes_the_keyboard() {
    let mut harness = window(Range {
        low: 20,
        high: 22,
        changes: 0,
    });
    harness.key(Key::Tab);
    harness.key(Key::Right);
    harness.key(Key::Right);
    harness.key(Key::Right);
    assert_eq!(
        (harness.app.low, harness.app.high),
        (22, 22),
        "stops at the other thumb"
    );
    harness.key(Key::Home);
    assert_eq!(harness.app.low, 0);
    harness.key(Key::Tab);
    harness.key(Key::Right);
    assert_eq!((harness.app.low, harness.app.high), (0, 23));
    harness.key(Key::End);
    assert_eq!(harness.app.high, 100);
    harness.key(Key::Home);
    assert_eq!((harness.app.low, harness.app.high), (0, 0));
}

#[test]
fn a_range_slider_names_its_thumbs_and_takes_its_own_name_as_a_whole() {
    struct Priced;
    impl App for Priced {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let (mut low, mut high) = (1, 9);
            ui.field("Price").children(|ui| {
                ui.range_slider(&mut low, &mut high, 0..=10);
            });
        }
    }
    let harness = window(Priced);
    let whole = harness.get(Role::Group, "Price").node;
    let thumbs = [
        harness.get(Role::Slider, "Minimum").id,
        harness.get(Role::Slider, "Maximum").id,
    ];
    assert_eq!(whole.children(), thumbs);
}

#[derive(Default)]
struct Nav {
    page: u8,
    changes: u32,
}

impl App for Nav {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w(200).gap(2).children(|ui| {
            ui.sidebar_label("Mail");
            let inbox = ui.sidebar_item(&mut self.page, 0, "Inbox");
            self.changes += u32::from(inbox.icon(IconName::Mail).badge(12).changed());
            self.changes += u32::from(ui.sidebar_item(&mut self.page, 1, "Archive").changed());
            let muted = ui.sidebar_item(&mut self.page, 2, "Spam").disabled(true);
            self.changes += u32::from(muted.changed());
        });
    }
}

#[test]
fn sidebar_items_select_their_value_and_fill_the_width() {
    let mut harness = window(Nav::default());
    let inbox = harness.get(Role::Link, "Inbox").node;
    assert_eq!(inbox.aria_current(), Some(AriaCurrent::Page));
    assert_eq!(inbox.is_selected(), None, "links are current, not selected");
    assert_eq!(
        inbox.description(),
        Some("12"),
        "the count is the description"
    );
    let b = inbox.bounds().unwrap();
    assert_eq!(b.x1 - b.x0, 200.0);
    harness.click(Role::Link, "Archive");
    assert_eq!((harness.app.page, harness.app.changes), (1, 1));
    let current =
        |harness: &Harness<Nav>, label| harness.get(Role::Link, label).node.aria_current();
    assert_eq!(current(&harness, "Archive"), Some(AriaCurrent::Page));
    assert_eq!(current(&harness, "Inbox"), None);
    harness.click(Role::Link, "Archive");
    assert_eq!(
        harness.app.changes, 1,
        "clicking the selected item again is not a change"
    );
    harness.click(Role::Link, "Spam");
    assert_eq!(harness.app.page, 1);
    harness.key(Key::Tab);
    harness.key(Key::Enter);
    assert_eq!((harness.app.page, harness.app.changes), (0, 2));
}

#[test]
fn sidebar_items_are_links_not_tabs() {
    let harness = window(Nav::default());
    assert!(
        harness.all(Role::Tab).is_empty(),
        "no tab outside a tab list"
    );
    let inbox = harness.get(Role::Link, "Inbox").node;
    assert!(inbox.supports_action(Action::Click) && inbox.supports_action(Action::Focus));
    assert!(inbox.children().is_empty(), "the link speaks for its text");
    assert!(!harness.get(Role::Link, "Spam").node.supports_action(Action::Click));
}

#[derive(Default)]
struct Composer {
    message: String,
    input: cpui::Rect,
    caret: Option<cpui::Rect>,
}

impl App for Composer {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w(200).p(8).bordered().children(|ui| {
            let input = ui.textarea(&mut self.message).multiline(2).w_fill().unframed();
            let input = input.response();
            self.input = input.rect();
            self.caret = ui.text_selection(&input).map(|s| s.caret_rect);
        });
    }
}

#[test]
fn an_unframed_input_puts_its_text_at_its_edge_and_stays_an_input() {
    let mut harness = window(Composer::default());
    harness.click_at(harness.only(Role::MultilineTextInput).center());
    let (input, caret) = (harness.app.input, harness.app.caret.unwrap());
    assert_eq!((caret.x, caret.y), (input.x, input.y), "no padding");
    harness.type_text("Hi");
    assert_eq!(harness.app.message, "Hi");
}
