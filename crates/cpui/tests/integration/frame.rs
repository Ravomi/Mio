//! Frame flow, cursors, secondary and middle clicks and clicks in a row, scrollbars and wakeups.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::common::sized;
use cpui::accesskit::{Action, ActionRequest, Role, TreeId};
use cpui::{App, Attention, CursorIcon, Key, Style, Ui, Waker};
use cpui_test::Harness;

#[derive(Default)]
struct Counter {
    count: u32,
    name: String,
    double: u32,
    middle: u32,
    /// The click count of each click.
    runs: Vec<u32>,
    menu: Vec<&'static str>,
    first_row: usize,
}

impl App for Counter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(300)).children(|ui| {
            ui.heading(format_args!("计数 {}", self.count));
            let button = ui.button("加一").response();
            self.count += u32::from(button.clicked());
            self.double += u32::from(button.double_clicked());
            self.middle += u32::from(button.middle_clicked());
            if button.clicked() {
                self.runs.push(button.clicks());
            }
            ui.context_menu(&button).children(|ui| {
                for item in ["复制", "删除"] {
                    if ui.menu_item(item).clicked() {
                        self.menu.push(item);
                    }
                }
            });
            ui.text_input(&mut self.name).placeholder("名字");
            let mut first = usize::MAX;
            let list = Style::column().w_fill().h(100);
            ui.list(1000).row_height(20.0).style(list).show(|ui, row| {
                first = first.min(row);
                ui.text(format_args!("第 {row} 行"));
            });
            self.first_row = first;
        });
    }
}

fn counter() -> Harness<Counter> {
    sized(Counter::default(), 400.0, 400.0)
}

trait CounterExt {
    fn heading(&self) -> String;
}

impl CounterExt for Harness<Counter> {
    fn heading(&self) -> String {
        self.only(Role::Heading).node.label().unwrap().to_owned()
    }
}

#[test]
fn the_presented_frame_reflects_state_changed_by_its_input() {
    let mut harness = counter();
    let at = harness.get(Role::Button, "加一").center();
    harness.click_at(at);
    // The heading, declared first, already shows the count in the release frame.
    assert_eq!(
        (harness.app.count, harness.heading().as_str()),
        (1, "计数 1")
    );
}

#[test]
fn clicks_in_a_row_are_counted_until_a_pause() {
    let mut harness = counter();
    let at = harness.get(Role::Button, "加一").center();
    for pause in [0, 200, 200, 600] {
        harness.advance(Duration::from_millis(pause));
        harness.click_at(at);
    }
    assert_eq!(harness.app.runs, [1, 2, 3, 1]);
    assert_eq!(
        (harness.app.count, harness.app.double),
        (4, 1),
        "only the second is a double click"
    );
}

#[test]
fn keyboard_and_assistive_clicks_count_one_even_after_a_double_click() {
    let mut harness = counter();
    let at = harness.get(Role::Button, "加一").center();
    harness.click_at(at);
    harness.click_at(at);
    let target_node = harness.get(Role::Button, "加一").id;
    let click = ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node,
        data: None,
    };
    assert!(harness.ctx.accessibility_action(click));
    harness.frame();
    harness.key(Key::Space);
    assert_eq!(harness.app.runs, [1, 2, 1, 1]);
    assert_eq!(harness.app.double, 1);
}

#[test]
fn hovering_a_text_input_shows_the_text_cursor() {
    let mut harness = counter();
    assert_eq!(harness.frame().cursor, CursorIcon::Default);
    assert!(!harness.ctx.pointer_grabbed());
    let input = harness.only(Role::TextInput).center();
    assert_eq!(harness.move_to(input).cursor, CursorIcon::Text);
}

#[test]
fn secondary_click_opens_a_menu_that_closes_on_choice() {
    let mut harness = counter();
    let at = harness.get(Role::Button, "加一").center();
    harness.secondary_click_at(at);
    let menu = |harness: &Harness<Counter>| {
        let menu = harness.all(Role::Menu).pop()?;
        menu.node.bounds()
    };
    let bounds = menu(&harness).expect("the menu is open");
    assert_eq!(
        (bounds.x0 as f32, bounds.y0 as f32),
        at,
        "the menu is at the pointer"
    );
    harness.click_at((bounds.x0 as f32 + 20.0, bounds.y1 as f32 - 12.0));
    assert_eq!(harness.app.menu, ["删除"]);
    assert!(menu(&harness).is_none());
    assert_eq!(
        harness.app.count, 0,
        "clicking a menu item does not click the button below"
    );
}

#[test]
fn a_middle_click_is_released_on_the_widget_it_was_pressed_on() {
    let mut harness = counter();
    let on = harness.get(Role::Button, "加一").center();
    let mut middle = |to: (f32, f32)| {
        harness.ctx.input.pointer = Some(on);
        (
            harness.ctx.input.middle_pressed,
            harness.ctx.input.middle_down,
        ) = (true, true);
        harness.frame();
        harness.ctx.input.pointer = Some(to);
        (
            harness.ctx.input.middle_released,
            harness.ctx.input.middle_down,
        ) = (true, false);
        harness.frame();
    };
    middle(on);
    middle((on.0, on.1 + 200.0));
    assert_eq!((harness.app.middle, harness.app.count), (1, 0));
}

#[test]
fn arrow_keys_and_enter_choose_a_menu_item() {
    let mut harness = counter();
    harness.secondary_click_at(harness.get(Role::Button, "加一").center());
    for key in [cpui::Key::Down, cpui::Key::Down, cpui::Key::Enter] {
        harness.key(key);
    }
    assert_eq!(harness.app.menu, ["删除"]);
    assert!(harness.all(Role::Menu).is_empty());
    assert_eq!(harness.app.count, 0);
}

#[test]
fn always_on_top_requests_reach_the_frame_they_were_made_in() {
    struct Pin(Option<bool>);
    impl App for Pin {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if let Some(pinned) = self.0.take() {
                ui.set_always_on_top(pinned);
            }
        }
    }
    let mut harness = sized(Pin(None), 100.0, 100.0);
    assert_eq!(harness.output().always_on_top, None);
    harness.app.0 = Some(true);
    assert_eq!(harness.frame().always_on_top, Some(true));
    assert_eq!(harness.frame().always_on_top, None, "sent once");
    harness.app.0 = Some(false);
    assert_eq!(harness.frame().always_on_top, Some(false));
}

#[test]
fn focus_and_attention_requests_reach_the_frame_they_were_made_in() {
    #[derive(Default)]
    struct Waiting(u32);
    impl App for Waiting {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            match std::mem::take(&mut self.0) {
                1 => ui.request_attention(Attention::Critical),
                2 => {
                    // The last request of the frame wins.
                    ui.request_attention(Attention::Informational);
                    ui.cancel_attention();
                    ui.focus_window();
                }
                _ => {}
            }
        }
    }
    let mut harness = sized(Waiting(0), 100.0, 100.0);
    let idle = harness.output();
    assert!(!idle.focus_window && idle.attention.is_none());
    harness.app.0 = 1;
    let asked = harness.frame();
    assert_eq!(asked.attention, Some(Some(Attention::Critical)));
    assert!(!asked.focus_window);
    assert!(harness.frame().attention.is_none(), "sent once");
    harness.app.0 = 2;
    let done = harness.frame();
    assert_eq!(done.attention, Some(None));
    assert!(done.focus_window);
    assert!(!harness.frame().focus_window, "sent once");
}

#[test]
fn a_title_and_badge_set_every_frame_reach_the_window_when_they_change() {
    struct Inbox(u32);
    impl App for Inbox {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.set_title(format_args!("Inbox ({})", self.0));
            if self.0 > 0 {
                ui.set_badge(self.0);
            } else {
                ui.clear_badge();
            }
        }
    }
    let mut harness = sized(Inbox(3), 100.0, 100.0);
    let first = harness.output();
    assert_eq!(first.title.as_deref(), Some("Inbox (3)"));
    assert_eq!(first.badge, Some(Some("3".to_owned())));
    let again = harness.frame();
    assert_eq!((again.title, again.badge), (None, None), "unchanged");
    harness.app.0 = 12;
    let more = harness.frame();
    assert_eq!(more.title.as_deref(), Some("Inbox (12)"));
    assert_eq!(more.badge, Some(Some("12".to_owned())), "a longer text");
    harness.app.0 = 1;
    let fewer = harness.frame();
    assert_eq!(fewer.badge, Some(Some("1".to_owned())), "a shorter one");
    harness.app.0 = 0;
    let read = harness.frame();
    assert_eq!(read.badge, Some(None));
    assert_eq!(harness.frame().badge, None, "cleared once");
}

#[test]
fn dropped_files_and_fullscreen_requests_pass_through() {
    struct Drop(Vec<std::path::PathBuf>, bool, Vec<String>);
    impl App for Drop {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.0.extend_from_slice(ui.dropped_files());
            self.1 = ui.files_hovering();
            self.2.extend(ui.dropped_text().map(str::to_owned));
            if !ui.dropped_files().is_empty() {
                ui.set_fullscreen(true);
            }
        }
    }
    // A window reports files in the input itself.
    let mut harness = sized(Drop(Vec::new(), false, Vec::new()), 100.0, 100.0);
    harness.ctx.input.file_hover = true;
    let hovering = harness.frame();
    assert!(harness.app.1 && hovering.fullscreen.is_none());
    harness.ctx.input.file_hover = false;
    harness.ctx.input.dropped.push("/tmp/a.txt".into());
    let dropped = harness.frame();
    assert_eq!(harness.app.0, [std::path::PathBuf::from("/tmp/a.txt")]);
    assert_eq!(dropped.fullscreen, Some(true));
    harness.ctx.input.dropped_text = Some("hi".into());
    harness.frame();
    assert_eq!(harness.app.2, ["hi"]);
    harness.frame();
    assert_eq!(
        harness.app.0.len(),
        1,
        "dropped files are reported for one frame"
    );
    assert_eq!(harness.app.2.len(), 1, "and text for one frame");
}

#[test]
fn dragging_the_scrollbar_scrolls_the_list() {
    let mut harness = counter();
    let input = harness.only(Role::TextInput).rect();
    // The list is below the input, its scrollbar at the right.
    let (right, top) = (input.right(), input.bottom() + 10.0);
    harness.move_to((right - 5.0, top + 6.0));
    assert!(
        harness.ctx.pointer_grabbed(),
        "the scrollbar handles its own drag"
    );
    harness.press();
    assert_eq!(harness.app.first_row, 0);
    harness.move_to((right - 5.0, top + 6.0 + 38.0));
    // Track 96, thumb 24: just over half of the 72 travel scrolls just over halfway.
    assert!(
        (480..560).contains(&harness.app.first_row),
        "{}",
        harness.app.first_row
    );
}

#[test]
fn wakers_quit_and_title_reach_the_window_layer() {
    /// Passes built, and whether to wake and quit in the next.
    struct Commands(u32, bool);
    impl App for Commands {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.0 += 1;
            ui.set_title(format_args!("第 {} 帧", self.0));
            if std::mem::take(&mut self.1) {
                ui.waker().wake();
                ui.quit();
            }
        }
    }
    let mut harness = sized(Commands(0, false), 100.0, 100.0);
    let woken = Arc::new(AtomicU32::new(0));
    let counter = Arc::clone(&woken);
    harness.ctx.set_waker(Waker::new(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    }));
    harness.app.1 = true;
    let asked = harness.frame();
    assert!(woken.load(Ordering::Relaxed) >= 1);
    assert!(asked.quit);
    assert!(asked.title.is_some_and(|t| t.starts_with("第 ")));
    assert!(
        !harness.frame().quit,
        "the quit request is reported for one frame"
    );
}

#[derive(Default)]
struct Strip {
    first: f32,
}

impl App for Strip {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).w(240)).children(|ui| {
            ui.scroll().style(Style::row().w_fill().gap(10)).children(|ui| {
                for i in 0..10 {
                    let button = ui.key(i, |ui| ui.button(i).w(80).response());
                    if i == 0 {
                        self.first = button.rect().x;
                    }
                }
            });
        });
    }
}

#[test]
fn rows_scroll_sideways_with_either_wheel_axis() {
    let mut harness = sized(Strip::default(), 300.0, 200.0);
    assert_eq!(harness.app.first, 20.0);
    harness.scroll_at((100.0, 30.0), 150.0, 0.0);
    harness.frame();
    assert_eq!(harness.app.first, -130.0);
    // With no vertical scroll area, the wheel scrolls it, up to 890 - 200.
    harness.scroll_at((100.0, 30.0), 0.0, 1000.0);
    harness.frame();
    assert_eq!(harness.app.first, 20.0 - 690.0);
}
