//! Selecting and copying labels, and double-click word selection in inputs.

use crate::common::window;
use cpui::{App, Key, Rect, Style, Ui};
use cpui_test::Harness;

struct Page {
    name: String,
    input: Rect,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(360)).children(|ui| {
            ui.text("hello world 你好").selectable();
            ui.text("不可选中的文字");
            self.input = ui.text_input(&mut self.name).response().rect();
        });
    }
}

fn page() -> Harness<Page> {
    window(Page {
        name: "alpha beta".into(),
        input: Rect::new(0.0, 0.0, 0.0, 0.0),
    })
}

fn press(harness: &mut Harness<Page>, at: (f32, f32)) {
    harness.press_at(at);
}

fn copied(harness: &mut Harness<Page>) -> Option<String> {
    harness.key(Key::Copy).clipboard
}

#[test]
fn dragging_across_a_selectable_label_selects_its_text() {
    let mut harness = page();
    press(&mut harness, (20.0, 28.0));
    harness.move_to((370.0, 28.0));
    harness.release();
    assert_eq!(copied(&mut harness).as_deref(), Some("hello world 你好"));
    press(&mut harness, (200.0, 250.0));
    harness.release();
    assert_eq!(copied(&mut harness), None);
}

#[test]
fn double_click_selects_a_word_and_triple_click_everything() {
    let mut harness = page();
    for _ in 0..2 {
        press(&mut harness, (30.0, 28.0));
        harness.release();
    }
    assert_eq!(copied(&mut harness).as_deref(), Some("hello"));
    press(&mut harness, (30.0, 28.0));
    harness.release();
    assert_eq!(copied(&mut harness).as_deref(), Some("hello world 你好"));
}

#[test]
fn plain_labels_are_not_selectable() {
    let mut harness = page();
    press(&mut harness, (20.0, 55.0));
    harness.move_to((200.0, 55.0));
    harness.release();
    assert_eq!(copied(&mut harness), None);
}

#[test]
fn double_click_in_a_text_input_keeps_the_whole_word() {
    let mut harness = page();
    let at = (
        harness.app.input.x + 16.0,
        harness.app.input.y + harness.app.input.h / 2.0,
    );
    for _ in 0..2 {
        press(&mut harness, at);
        harness.release();
    }
    assert_eq!(copied(&mut harness).as_deref(), Some("alpha"));
}
