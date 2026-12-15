//! App requests: focus, the clipboard and timed redraws.

use std::time::Duration;

use cpui::{App, ClipboardImage, Response, Shortcut, Ui};
use cpui_test::Harness;

use crate::common::sized;

#[derive(Default)]
struct Search {
    query: String,
    other: String,
    /// Last frame's search box.
    search: Option<Response>,
    copied: u32,
}

impl App for Search {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.shortcut_pressed(Shortcut::command('f'))
            && let Some(search) = &self.search
        {
            ui.focus(search);
        }
        ui.text_input(&mut self.other);
        self.search = Some(ui.text_input(&mut self.query).response());
        if ui.shortcut_pressed(Shortcut::command('k')) {
            ui.copy_text(format_args!("copied {}", self.copied));
            self.copied += 1;
        }
    }
}

fn setup() -> Harness<Search> {
    sized(Search::default(), 300.0, 200.0)
}

#[test]
fn focus_moves_to_the_widget_within_the_same_frame() {
    let mut harness = setup();
    harness.type_text("lost");
    assert_eq!(
        (harness.app.query.as_str(), harness.app.other.as_str()),
        ("", "")
    );
    // Focus moves first, so text typed in the same frame lands in the search box.
    harness.ctx.input.shortcuts.push(Shortcut::command('f'));
    harness.type_text("db");
    assert_eq!(harness.app.query, "db");
    assert_eq!(harness.app.other, "");
}

#[test]
fn copy_text_reaches_the_frame_output() {
    let mut harness = setup();
    let output = harness.frame();
    assert_eq!(output.clipboard, None);
    let output = harness.shortcut(Shortcut::command('k'));
    assert_eq!(output.clipboard.as_deref(), Some("copied 0"));
    let output = harness.frame();
    assert_eq!(output.clipboard, None, "written only once");
}

#[test]
fn a_timed_redraw_waits_for_the_earliest_request() {
    struct Clock;
    impl App for Clock {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.request_repaint_after(Duration::from_secs(60));
            ui.request_repaint_after(Duration::from_secs(1));
        }
    }
    let mut harness = sized(Clock, 300.0, 200.0);
    let output = harness.frame();
    let now = harness.now();
    assert_eq!(output.wake, Some(now + Duration::from_secs(1)));
    assert!(!output.repaint, "no frame before it");
}

#[test]
fn the_clipboard_returns_what_was_copied_earlier_in_the_frame() {
    /// Copies text, then an image when it has one, and reads both back.
    struct Copy {
        image: Option<ClipboardImage>,
        read: (Option<String>, Option<ClipboardImage>),
    }
    impl App for Copy {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.copy_text("first\nsecond");
            if let Some(image) = self.image.clone() {
                ui.copy_image(image);
            }
            self.read = (ui.clipboard_text(), ui.clipboard_image());
        }
    }
    let png = cpui_render::png::encode(1, 1, &[37, 99, 235, 255]);
    let image = ClipboardImage::from_png(png).unwrap();

    let copy = Copy {
        image: None,
        read: (None, None),
    };
    let mut harness = sized(copy, 100.0, 100.0);
    let output = harness.frame();
    assert_eq!(harness.app.read.0.as_deref(), Some("first\nsecond"));
    assert_eq!(output.clipboard.as_deref(), Some("first\nsecond"));
    // The image copied after the text takes its place.
    harness.app.image = Some(image.clone());
    let output = harness.frame();
    assert_eq!(harness.app.read, (None, Some(image.clone())));
    assert_eq!(
        (output.clipboard, output.clipboard_image),
        (None, Some(image))
    );
}

#[derive(Default)]
struct Long {
    values: Vec<String>,
    inputs: Vec<cpui::Rect>,
    /// Input to focus next frame.
    focus: Option<usize>,
    responses: Vec<Response>,
}

impl App for Long {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if self.values.is_empty() {
            self.values = vec![String::new(); 20];
        }
        if let Some(i) = self.focus.take()
            && let Some(response) = self.responses.get(i)
        {
            ui.focus(response);
        }
        let mut responses = Vec::new();
        ui.scroll().w_fill().fill().gap(8).children(|ui| {
            for value in &mut self.values {
                responses.push(ui.text_input(value).response());
            }
        });
        self.inputs = responses.iter().map(Response::rect).collect();
        self.responses = responses;
    }
}

fn long() -> Harness<Long> {
    let mut harness = sized(Long::default(), 300.0, 300.0);
    harness.frame();
    harness
}

/// `covered` is the height hidden at the bottom of the 300 px scroll area.
fn visible(item: cpui::Rect, covered: f32) -> bool {
    item.y >= 0.0 && item.bottom() <= 300.0 - covered
}

#[test]
fn focusing_a_widget_scrolls_it_into_view() {
    let mut harness = long();
    assert!(!visible(harness.app.inputs[15], 0.0));
    harness.app.focus = Some(15);
    harness.frame();
    harness.frame();
    assert!(
        visible(harness.app.inputs[15], 0.0),
        "{:?}",
        harness.app.inputs[15]
    );
}

#[test]
fn a_shrinking_window_keeps_the_focused_input_in_view() {
    let mut harness = long();
    harness.app.focus = Some(6);
    harness.frame();
    harness.frame();
    assert!(visible(harness.app.inputs[6], 0.0));
    assert!(
        !visible(harness.app.inputs[6], 200.0),
        "{:?}",
        harness.app.inputs[6]
    );
    // The keyboard covers the bottom 200 px.
    harness.ctx.set_insets(cpui::Edges {
        bottom: 200.0,
        ..cpui::Edges::default()
    });
    harness.frame();
    harness.frame();
    assert!(
        visible(harness.app.inputs[6], 200.0),
        "{:?}",
        harness.app.inputs[6]
    );
}

#[test]
fn a_pointer_press_does_not_scroll() {
    let mut harness = long();
    // Click the top edge of the partly visible input.
    let i = harness.app.inputs.iter().position(|r| r.bottom() > 300.0).unwrap();
    let before = harness.app.inputs[i];
    harness.move_to((before.x + 10.0, before.y + 4.0));
    harness.press();
    harness.release();
    harness.frame();
    assert_eq!(
        harness.app.inputs[i], before,
        "no scrolling when focus comes from the pointer"
    );
}
