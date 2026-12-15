//! Canvases and areas drawn in `App::paint` that take text: the input method, typed text and
//! editing keys reach only the focused widget.

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Frame, Key, Rect, Style, Ui};
use cpui_test::Harness;

/// The tag of the area drawn in `App::paint`.
const DOC: u32 = 7;

#[derive(Default)]
struct Notes {
    note: String,
    /// The text of the area drawn in `App::paint`.
    doc: String,
    field: String,
    /// Report a caret to the input method.
    caret: bool,
    /// The composition the canvas last drew.
    drawn: String,
    /// The composition `ui` last kept for `App::paint` to draw.
    composed: String,
    painted: bool,
    /// Backspaces seen by the rest of the window.
    backspaces: u32,
}

impl App for Notes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(320)).children(|ui| {
            let (drawn, caret) = (&mut self.drawn, self.caret);
            let editor = ui.canvas(280, 24).ime().aria_label("Note").paint(|p| {
                *drawn = p.ime().map(|ime| ime.preedit().to_owned()).unwrap_or_default();
                if caret {
                    p.ime_caret(Rect::new(40.0, 2.0, 1.0, 20.0));
                }
            });
            if let Some(ime) = ui.ime_on(&editor) {
                self.note.push_str(ime.text());
            }
            if ui.key_pressed_on(&editor, Key::Backspace) {
                self.note.pop();
            }
            let doc = ui.custom_area(DOC, 280, 24).ime().aria_label("Doc").response();
            self.composed.clear();
            if let Some(ime) = ui.ime_on(&doc) {
                self.doc.push_str(ime.text());
                self.composed.push_str(ime.preedit());
                if caret {
                    ui.set_ime_caret(&doc, Rect::new(40.0, 2.0, 1.0, 20.0));
                }
            }
            if ui.key_pressed_on(&doc, Key::Backspace) {
                self.doc.pop();
            }
            ui.text_input(&mut self.field);
            if ui.key_pressed(Key::Backspace) {
                self.backspaces += 1;
            }
        });
    }

    fn paint(&mut self, tag: u32, _frame: &mut Frame<'_>, _rect: Rect) {
        self.painted |= tag == DOC;
    }
}

fn notes(caret: bool) -> Harness<Notes> {
    let mut harness = window(Notes {
        caret,
        ..Notes::default()
    });
    harness.click(Role::Image, "Note");
    harness
}

#[test]
fn a_focused_canvas_composes_at_its_caret_and_commits_once() {
    let mut harness = notes(true);
    let out = harness.compose("ni hao");
    let canvas = harness.get(Role::Image, "Note").rect();
    assert!(out.ime, "a focused canvas that takes text enables the IME");
    let area = Rect::new(canvas.x + 40.0, canvas.y + 2.0, 1.0, 20.0);
    assert_eq!(out.ime_area, Some(area), "candidates open at its caret");
    assert_eq!(harness.app.drawn, "ni hao");
    assert_eq!(harness.app.note, "", "the composition is not text yet");

    harness.type_text("你好");
    harness.frame();
    assert_eq!(
        (harness.app.note.as_str(), harness.app.drawn.as_str()),
        ("你好", "")
    );
    assert_eq!(
        harness.app.field, "",
        "only the focused widget takes the text"
    );
}

#[test]
fn an_area_drawn_in_paint_takes_text_like_a_canvas() {
    let mut harness = notes(true);
    harness.click(Role::Image, "Doc");
    assert!(harness.app.painted);
    let out = harness.compose("zhong");
    let area = harness.get(Role::Image, "Doc").rect();
    let caret = Rect::new(area.x + 40.0, area.y + 2.0, 1.0, 20.0);
    assert_eq!(out.ime_area, Some(caret), "candidates open at its caret");
    assert_eq!(
        (harness.app.composed.as_str(), harness.app.drawn.as_str()),
        ("zhong", "")
    );

    harness.type_text("中文");
    harness.key(Key::Backspace);
    assert_eq!(
        (harness.app.doc.as_str(), harness.app.note.as_str()),
        ("中", "")
    );
    assert_eq!(
        harness.app.backspaces, 0,
        "the area claims the editing keys"
    );
    harness.app.caret = false;
    assert_eq!(
        harness.frame().ime_area,
        Some(area),
        "without a caret, at the area"
    );
}

#[test]
fn candidates_open_at_the_canvas_without_a_caret() {
    let mut harness = notes(false);
    let out = harness.frame();
    assert_eq!(out.ime_area, Some(harness.get(Role::Image, "Note").rect()));
}

#[test]
fn text_and_editing_keys_reach_only_the_focused_widget() {
    let mut harness = notes(true);
    harness.type_text("ab");
    harness.key(Key::Backspace);
    assert_eq!(harness.app.note, "a");
    assert_eq!(
        harness.app.backspaces, 0,
        "the canvas claims the editing keys"
    );

    harness.click_at(harness.only(Role::TextInput).center());
    let out = harness.compose("x");
    assert_eq!(
        harness.app.drawn, "",
        "an unfocused canvas gets no composition"
    );
    let area = out.ime_area.unwrap();
    assert!(
        harness.only(Role::TextInput).rect().contains(area.x, area.y),
        "{area:?}"
    );
    harness.type_text("c");
    assert_eq!(
        (harness.app.note.as_str(), harness.app.field.as_str()),
        ("a", "c")
    );
}

#[test]
fn a_canvas_sees_keys_and_text_in_the_order_they_arrived() {
    let mut harness = notes(true);
    harness.ctx.input.text.push_str("ab");
    harness.ctx.input.push_key(Key::Backspace);
    harness.type_text("c");
    assert_eq!(harness.app.note, "ac");
}

#[test]
fn moving_focus_away_turns_the_input_method_off() {
    let mut harness = notes(true);
    assert!(harness.frame().ime);
    harness.click_at((390.0, 290.0));
    let out = harness.frame();
    assert!(!out.ime && out.ime_area.is_none());
    harness.type_text("a");
    assert_eq!(harness.app.note, "");
}
