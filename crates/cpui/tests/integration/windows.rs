//! Windows: open and close requests, the host's report of open windows, a window's place on the
//! screen, and a bar of the app's own that works as the title bar, with its buttons.

use std::time::Duration;

use crate::common::{sized, window};
use cpui::accesskit::Role;
use cpui::{App, FrameOutput, Options, Rect, TitleBarInsets, Ui, Window};
use cpui_test::Harness;

#[derive(Default)]
struct Page {
    built_for: Vec<Window>,
    settings_open: bool,
    open: Rect,
    done: Rect,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.built_for.push(ui.window());
        self.settings_open = ui.is_window_open(Window::named("settings"));
        if ui.window() == Window::named("settings") {
            let done = ui.button("完成").response();
            self.done = done.rect();
            if done.clicked() {
                ui.close_window();
            }
            return;
        }
        let open = ui.button("设置").response();
        self.open = open.rect();
        if open.clicked() {
            ui.open_window(
                Window::named("settings"),
                Options::new("设置").size(300, 200),
            );
        }
    }
}

#[test]
fn a_click_requests_a_window_with_its_options() {
    let mut harness = sized(Page::default(), 300.0, 200.0);
    assert_eq!(harness.app.built_for.last(), Some(&Window::MAIN));
    assert!(!harness.app.settings_open);

    let output = harness.click_at((harness.app.open.x + 4.0, harness.app.open.y + 4.0));
    let (window, options) = &output.open_windows[0];
    assert_eq!(*window, Window::named("settings"));
    assert_eq!(
        (options.title.as_str(), options.size),
        ("设置", (300.0, 200.0))
    );
    assert!(!output.close_window);
    // Reported once.
    assert!(harness.frame().open_windows.is_empty());
}

#[test]
fn a_window_builds_its_own_interface_and_can_close_itself() {
    let settings = Window::named("settings");
    let mut harness = sized(Page::default(), 300.0, 200.0);
    harness.ctx.set_windows(settings, &[Window::MAIN, settings]);
    harness.frame();
    assert_eq!(harness.app.built_for.last(), Some(&settings));
    assert!(harness.app.settings_open);

    let output = harness.click_at((harness.app.done.x + 4.0, harness.app.done.y + 4.0));
    assert!(output.close_window);
    assert!(output.open_windows.is_empty());
}

#[test]
fn a_window_reads_where_it_is_and_asks_to_move_resize_and_let_the_pointer_through() {
    #[derive(Default)]
    struct Overlay {
        seen: Option<(f32, f32)>,
        locked: bool,
    }
    impl App for Overlay {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.seen = ui.window_position();
            if self.locked {
                ui.set_click_through(true);
                ui.set_window_position(40, 60);
                ui.set_window_size(320, 120);
            }
        }
    }

    let mut harness = sized(Overlay::default(), 300.0, 200.0);
    let output = harness.frame();
    assert_eq!(harness.app.seen, None, "unknown until the host tells");
    let asked = (
        output.click_through,
        output.window_position,
        output.window_size,
    );
    assert_eq!(asked, (None, None, None));

    harness.ctx.set_window_position(Some((120.0, 80.0)));
    harness.app.locked = true;
    let output = harness.frame();
    assert_eq!(harness.app.seen, Some((120.0, 80.0)));
    let asked = (
        output.click_through,
        output.window_position,
        output.window_size,
    );
    assert_eq!(
        asked,
        (Some(true), Some((40.0, 60.0)), Some((320.0, 120.0)))
    );
}

/// A bar at the top of the window, with a button in it.
#[derive(Default)]
struct Bar {
    insets: TitleBarInsets,
    off: bool,
    clicks: u32,
}

impl App for Bar {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let bar = ui.title_bar_insets();
        self.insets = bar;
        let row = ui.row().w_fill().min_h(bar.height).pl(bar.left).pr(bar.right);
        row.disabled(self.off).drag_window().children(|ui| {
            self.clicks += u32::from(ui.button("Sidebar").clicked());
        });
    }
}

/// Empty space in the bar, right of its button.
const EMPTY: (f32, f32) = (300.0, 14.0);

fn bar(off: bool) -> Harness<Bar> {
    let mut harness = window(Bar {
        off,
        ..Bar::default()
    });
    harness.ctx.set_title_bar_insets(TitleBarInsets::new(78.0, 12.0, 28.0));
    // Rects are read from the layout of the frame before.
    harness.frame();
    harness.frame();
    harness
}

/// Presses at `at`, then moves the pointer; returns the output of the move.
fn drag(harness: &mut Harness<Bar>, at: (f32, f32)) -> FrameOutput {
    assert!(
        !harness.press_at(at).drag_window,
        "not before the pointer moves"
    );
    harness.move_to((at.0 + 4.0, at.1))
}

/// Two clicks at `at`, a moment apart; returns the output of the second release.
fn double_click(harness: &mut Harness<Bar>, at: (f32, f32)) -> FrameOutput {
    harness.click_at(at);
    harness.advance(Duration::from_millis(200));
    harness.click_at(at)
}

#[test]
fn a_title_bar_keeps_its_controls_clear_of_the_window_buttons() {
    let harness = bar(false);
    assert_eq!(harness.app.insets, TitleBarInsets::new(78.0, 12.0, 28.0));
    assert_eq!(harness.get(Role::Button, "Sidebar").rect().x, 78.0);
    // Its buttons keep the pointer from the edges that resize the window; its empty space not.
    let (x, y) = harness.get(Role::Button, "Sidebar").center();
    assert!(harness.ctx.title_bar_widget_at(x, y));
    assert!(!harness.ctx.title_bar_widget_at(EMPTY.0, EMPTY.1));
}

#[test]
fn dragging_the_empty_title_bar_moves_the_window() {
    let mut harness = bar(false);
    assert!(drag(&mut harness, EMPTY).drag_window);
    assert!(!harness.frame().drag_window, "requested once");
    harness.release();

    let button = harness.get(Role::Button, "Sidebar").center();
    assert!(
        !drag(&mut harness, button).drag_window,
        "the button keeps the drag"
    );
    harness.release();
    assert_eq!(harness.app.clicks, 1);
}

#[test]
fn a_double_click_on_the_empty_title_bar_is_the_title_bars() {
    let mut harness = bar(false);
    assert!(double_click(&mut harness, EMPTY).title_bar_double_click);
    assert!(!harness.frame().title_bar_double_click, "requested once");
    let button = harness.get(Role::Button, "Sidebar").center();
    harness.advance(Duration::from_secs(1));
    assert!(!double_click(&mut harness, button).title_bar_double_click);
    assert_eq!(harness.app.clicks, 2, "the button keeps its clicks");
}

#[test]
fn a_right_click_on_the_empty_title_bar_shows_the_window_menu() {
    let mut harness = bar(false);
    let right_click =
        |harness: &mut Harness<Bar>, at: (f32, f32)| harness.secondary_click_at(at).window_menu;
    assert_eq!(right_click(&mut harness, EMPTY), Some(EMPTY));
    let button = harness.get(Role::Button, "Sidebar").center();
    assert_eq!(
        right_click(&mut harness, button),
        None,
        "not over its buttons"
    );
}

#[test]
fn what_only_moves_the_window_keeps_its_clicks() {
    /// The body of a small floating window: dragged it moves the window, and its clicks are its
    /// own.
    #[derive(Default)]
    struct Body {
        clicks: u32,
        secondary: u32,
    }

    impl App for Body {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let (_, body) = ui.column().w(48).h(48).children_with_response(|_| {});
            if body.pressed() {
                ui.drag_window();
            }
            self.clicks += u32::from(body.clicked());
            self.secondary += u32::from(body.secondary_clicked());
        }
    }

    let mut harness = window(Body::default());
    harness.frame();
    harness.frame();
    let at = (20.0, 20.0);
    let press = |harness: &mut Harness<Body>| harness.press_at(at).drag_window;
    let release = |harness: &mut Harness<Body>| {
        harness.release();
        harness.app.clicks
    };

    // Let go no further than a click moves, a press is a click.
    assert!(!press(&mut harness));
    assert!(!harness.move_to((at.0 + 2.0, at.1)).drag_window);
    assert_eq!(release(&mut harness), 1);
    // Moved further, it moves the window, once, and ends in no click.
    assert!(!press(&mut harness));
    assert!(harness.move_to((at.0 + 8.0, at.1)).drag_window);
    assert!(!harness.frame().drag_window);
    assert_eq!(release(&mut harness), 1);
    // A right click is the body's, with no window menu.
    assert_eq!(
        (
            harness.secondary_click_at(at).window_menu,
            harness.app.secondary
        ),
        (None, 1)
    );
}

#[test]
fn a_disabled_title_bar_leaves_the_window_alone() {
    let mut harness = bar(true);
    assert!(!double_click(&mut harness, EMPTY).title_bar_double_click);
    assert!(!drag(&mut harness, EMPTY).drag_window);
}

#[test]
fn title_bar_buttons_control_the_window_and_follow_its_state() {
    #[derive(Default)]
    struct Buttons {
        focused: bool,
    }
    impl App for Buttons {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.focused = ui.window_focused();
            if ui.button("Minimize").clicked() {
                ui.minimize_window();
            }
            let maximized = ui.window_maximized();
            let maximize = ui.button(if maximized { "Restore" } else { "Maximize" });
            if maximize.maximize_button().clicked() {
                ui.set_window_maximized(!maximized);
            }
        }
    }

    let mut harness = window(Buttons::default());
    assert!(harness.app.focused, "focused until the host tells");
    let click = |harness: &mut Harness<Buttons>, label: &str| {
        let output = harness.click_at(harness.get(Role::Button, label).center());
        (output.minimize_window, output.window_maximized)
    };
    let button = harness.get(Role::Button, "Maximize").node.bounds().unwrap();
    let snap = harness.ctx.maximize_button().expect("where Windows offers Snap Layouts");
    assert_eq!((snap.x, snap.y), (button.x0 as f32, button.y0 as f32));
    assert_eq!(click(&mut harness, "Maximize"), (false, Some(true)));
    harness.ctx.set_window_maximized(true);
    harness.frame();
    assert_eq!(click(&mut harness, "Restore"), (false, Some(false)));
    assert_eq!(click(&mut harness, "Minimize"), (true, None));

    harness.ctx.set_window_focused(false);
    harness.frame();
    assert!(!harness.app.focused);
}
