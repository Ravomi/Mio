//! Icons stay in bounds and sharp, take no pointer in buttons, and icon-only buttons keep names.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Color, IconName, Rect, Theme, Ui};
use cpui_test::{Harness, Setup};

#[derive(Default)]
struct Page {
    icon: Rect,
    hovered: bool,
    button: Rect,
    clicks: u32,
    text_button: Rect,
    square: Rect,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.row().gap(8).children(|ui| {
            let icon = ui.icon(IconName::Folder).text_color(Color::hex(0xff0000)).response();
            (self.icon, self.hovered) = (icon.rect(), icon.hovered());
            let button = ui.button("新建").icon(IconName::Plus).response();
            self.button = button.rect();
            self.clicks += u32::from(button.clicked());
            self.text_button = ui.button("文字").response().rect();
            let square = ui.button("刷新").icon(IconName::Refresh).icon_only();
            self.square = square.tooltip("刷新").response().rect();
        });
    }
}

fn page() -> Harness<Page> {
    let mut harness = sized(Page::default(), 400.0, 100.0);
    harness.frame();
    harness
}

/// How many pixels of `rect` are close to `color`.
fn count(harness: &Harness<Page>, rect: Rect, color: u32) -> usize {
    let image = harness.snapshot();
    let near = |p: u32, shift: u32| ((p >> shift) & 0xff).abs_diff((color >> shift) & 0xff) < 60;
    let mut n = 0;
    for y in rect.y as u32..rect.bottom() as u32 {
        for x in rect.x as u32..rect.right() as u32 {
            let p = image.pixels[(y * image.width + x) as usize];
            n += usize::from(near(p, 16) && near(p, 8) && near(p, 0));
        }
    }
    n
}

#[test]
fn an_icon_is_sized_by_the_text_and_takes_its_color() {
    let harness = page();
    // Two pixels larger than the text by default.
    let side = Theme::light().font_size + 2.0;
    assert_eq!((harness.app.icon.w, harness.app.icon.h), (side, side));
    assert!(
        count(&harness, harness.app.icon, 0xff0000) > 20,
        "the icon was not drawn"
    );
}

#[test]
fn an_icon_reports_hover_for_tooltips() {
    let mut harness = page();
    let r = harness.app.icon;
    harness.move_to((r.x + 8.0, r.y + 8.0));
    assert!(harness.app.hovered);
}

#[test]
fn clicking_the_icon_inside_a_button_clicks_the_button() {
    let mut harness = page();
    let r = harness.app.button;
    // The icon follows the button's left padding.
    harness.press_at((r.x + 14.0 + 8.0, r.y + r.h / 2.0));
    harness.release();
    assert_eq!(harness.app.clicks, 1);
}

#[test]
fn an_icon_only_button_is_square_and_keeps_its_name() {
    let harness = page();
    let (square, text) = (harness.app.square, harness.app.text_button);
    assert_eq!(square.w, square.h);
    assert_eq!(square.h, text.h, "as tall as a text button");
    let buttons = harness.all(Role::Button);
    let names: Vec<&str> = buttons.iter().filter_map(|button| button.name()).collect();
    assert_eq!(names, ["新建", "文字", "刷新"]);
}

#[test]
fn every_icon_draws_within_its_square_at_every_size() {
    for &name in IconName::ALL {
        struct One(IconName, f32);
        impl App for One {
            fn ui(&mut self, ui: &mut Ui<'_>) {
                ui.column().p(4).children(|ui| {
                    ui.icon(self.0).size(self.1).text_color(Color::hex(0x000000));
                });
            }
        }
        for (size, scale) in [(12.0, 1.0), (14.0, 1.0), (16.0, 2.0), (24.0, 2.0)] {
            let setup = Setup::new().size(40, 40).scale(scale);
            let harness = Harness::with(setup, One(name, size));
            let image = harness.snapshot();
            let square = (4.0 * scale) as u32..((4.0 + size) * scale) as u32;
            let (mut inked, mut outside) = (0, 0);
            for (i, &p) in image.pixels.iter().enumerate() {
                let (x, y) = (i as u32 % image.width, i as u32 / image.width);
                inked += 0xff - (p & 0xff);
                let within = square.contains(&x) && square.contains(&y);
                outside += usize::from(!within && p & 0xff < 0xff);
            }
            // The three dots of "more" have little over a pixel's worth of ink at the smallest.
            assert!(inked > 0xff, "{name:?} barely draws at {size}");
            assert_eq!(outside, 0, "{name:?} leaves its square at {size} ×{scale}");
        }
    }
}

#[test]
fn a_straight_line_of_an_icon_falls_on_whole_pixels() {
    struct Dash;
    impl App for Dash {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.icon(IconName::Minus).size(16).text_color(Color::hex(0x000000));
        }
    }
    for scale in [1.0, 1.25] {
        let harness = Harness::with(Setup::new().size(24, 24).scale(scale), Dash);
        let image = harness.snapshot();
        // Down the middle, across the one line: a full pixel and at most one in part, rather
        // than two grey ones.
        let x = (8.0 * scale) as u32;
        let column = (0..image.height).map(|y| image.pixels[(y * image.width + x) as usize] & 0xff);
        let ink: Vec<u32> = column.filter(|&v| v < 0xf0).collect();
        assert!(ink.contains(&0) && ink.len() <= 2, "×{scale}: {ink:?}");
    }
}
