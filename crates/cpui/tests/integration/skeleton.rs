//! Skeletons: a block the size it is given, which pulses only while the theme has motion.

use cpui::accesskit::Role;
use cpui::{App, Style, Theme, Ui};
use cpui_test::{Harness, Setup};

use crate::common::sized;

struct Page;

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(8).w(300)).children(|ui| {
            ui.skeleton();
            ui.skeleton().w(40).h(40).rounded_full();
        });
    }
}

fn frames(motion: f32) -> (bool, usize) {
    let theme = Theme {
        motion,
        ..Theme::light()
    };
    let mut harness = Harness::with(Setup::new().size(300, 200).theme(theme).motion(true), Page);
    let out = harness.frame();
    let background = harness.snapshot().pixels[0];
    let drawn = harness.snapshot().pixels.iter().filter(|&&p| p != background).count();
    (out.repaint, drawn)
}

#[test]
fn it_pulses_only_with_motion() {
    let (repaint, drawn) = frames(0.12);
    assert!(repaint, "asks for the next frame while it pulses");
    // A line 260 wide and one line of text high, and a circle 40 across.
    assert!(drawn > 260 * 14 + 1000, "{drawn} pixels drawn");
    let (repaint, _) = frames(0.0);
    assert!(!repaint, "still without motion");
}

/// Until sized, a skeleton is as high as a line of body text.
#[test]
fn it_is_one_line_of_text_high() {
    struct Lines;
    impl App for Lines {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.container(Style::column().w(300)).children(|ui| {
                ui.skeleton();
                ui.text("Loaded");
            });
        }
    }
    let text = sized(Lines, 300.0, 200.0).get(Role::Label, "Loaded").rect();
    assert_eq!(text.y, text.h, "the text starts one of its own lines down");
}
