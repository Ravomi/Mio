//! Keyboard focus and shortcuts.

use crate::common::{rect_center, sized, window};
use cpui::accesskit::Role;
use cpui::{App, Key, Response, Shortcut, Style, Ui, Widget};
use cpui_test::Harness;

#[derive(Default)]
struct Form {
    name: String,
    clicks: u32,
    agree: bool,
    volume: f64,
    tab: usize,
    fruit: usize,
    dialog: bool,
    dialog_clicks: u32,
    saved: u32,
}

impl App for Form {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.shortcut_pressed(Shortcut::command('s')) {
            self.saved += 1;
        }
        ui.container(Style::column().p(20).gap(10).w(300)).children(|ui| {
            ui.text_input(&mut self.name).placeholder("名字");
            self.clicks += u32::from(ui.button("提交").clicked());
            ui.checkbox(&mut self.agree, "同意");
            ui.slider(&mut self.volume, 0.0..=10.0).step(1.0);
            ui.tabs(&mut self.tab, &[(0, "一"), (1, "二"), (2, "三")]);
            ui.select(&mut self.fruit, &[(0, "苹果"), (1, "香蕉"), (2, "橙子")]);
            let mut clicks = 0;
            if self.dialog {
                ui.open_dialog("dialog");
            }
            ui.dialog("dialog").title("对话框").children(|ui| {
                clicks += u32::from(ui.button("甲").clicked());
                clicks += u32::from(ui.button("乙").clicked());
            });
            self.dialog = ui.is_dialog_open("dialog");
            self.dialog_clicks += clicks;
        });
    }
}

fn form(app: Form) -> Harness<Form> {
    let mut harness = sized(app, 400.0, 400.0);
    harness.frame();
    harness
}

/// Sends `keys` in one frame, then draws an idle one.
fn keys(harness: &mut Harness<Form>, keys: &[Key]) {
    harness.ctx.input.keys.extend_from_slice(keys);
    harness.frame();
    harness.frame();
}

fn tab(harness: &mut Harness<Form>, n: usize, back: bool) {
    harness.hold_shift(back);
    for _ in 0..n {
        keys(harness, &[Key::Tab]);
    }
    harness.hold_shift(false);
}

#[test]
fn tab_moves_focus_in_order_and_space_activates() {
    let mut harness = form(Form::default());
    // The second Tab reaches the button.
    tab(&mut harness, 2, false);
    keys(&mut harness, &[Key::Space]);
    assert_eq!(harness.app.clicks, 1);
    tab(&mut harness, 1, false);
    keys(&mut harness, &[Key::Space]);
    assert!(harness.app.agree);
    tab(&mut harness, 1, true);
    keys(&mut harness, &[Key::Enter]);
    assert_eq!(harness.app.clicks, 2);
    assert_eq!(harness.app.name, "", "the space did not land in the input");
}

#[test]
fn tabbing_into_an_input_selects_its_text() {
    let mut harness = form(Form {
        name: "旧名字".into(),
        ..Form::default()
    });
    tab(&mut harness, 1, false);
    harness.type_text("新");
    assert_eq!(harness.app.name, "新");
}

#[test]
fn arrows_adjust_the_focused_slider_tabs_and_select() {
    let mut harness = form(Form::default());
    tab(&mut harness, 4, false);
    keys(&mut harness, &[Key::Right, Key::Right, Key::Right]);
    assert_eq!(harness.app.volume, 3.0);
    keys(&mut harness, &[Key::End]);
    assert_eq!(harness.app.volume, 10.0);
    tab(&mut harness, 1, false);
    keys(&mut harness, &[Key::Right, Key::Right, Key::Right]);
    assert_eq!(harness.app.tab, 2, "stops at the last one");
    tab(&mut harness, 1, false);
    keys(&mut harness, &[Key::Down]);
    assert_eq!(harness.app.fruit, 1);
    keys(&mut harness, &[Key::Up, Key::Up]);
    assert_eq!(harness.app.fruit, 0);
}

#[test]
fn dialogs_keep_focus_inside() {
    let mut harness = form(Form {
        dialog: true,
        ..Form::default()
    });
    for _ in 0..5 {
        tab(&mut harness, 1, false);
        keys(&mut harness, &[Key::Space]);
    }
    assert_eq!(
        (
            harness.app.dialog_clicks,
            harness.app.clicks,
            harness.app.agree
        ),
        (5, 0, false)
    );
}

#[test]
fn shortcuts_are_reported_to_the_ui() {
    let mut harness = form(Form::default());
    harness.shortcut(Shortcut::command('S'));
    harness.frame();
    assert_eq!(harness.app.saved, 1);
    harness.shortcut(Shortcut::command('s').shift());
    assert_eq!(
        harness.app.saved, 1,
        "with Shift held it is a different shortcut"
    );
}

#[test]
fn clear_focus_takes_the_keyboard_from_widgets_but_not_from_an_open_menu() {
    use cpui::accesskit::Role;

    #[derive(Default)]
    struct Editor {
        query: String,
        typed: String,
        holds: bool,
        focus: bool,
        copied: bool,
    }

    impl App for Editor {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let input = ui.text_input(&mut self.query).response();
            if std::mem::take(&mut self.focus) {
                ui.focus(&input);
            }
            // Before the menu, and every frame, as an app that has the keyboard does.
            if self.holds {
                ui.clear_focus();
                self.typed.push_str(&ui.input().text);
            }
            let more = ui.button("More").response();
            ui.dropdown_menu(&more).children(|ui| {
                self.copied |= ui.menu_item("Copy").clicked();
            });
            if ui.button("Settings").clicked() {
                ui.open_dialog("settings");
            }
            ui.dialog("settings").title("Settings").children(|ui| {
                if ui.button("Done").clicked() {
                    ui.close_dialog("settings");
                }
            });
        }
    }

    let mut harness = window(Editor::default());
    harness.app.focus = true;
    assert!(harness.frame().ime);
    harness.app.holds = true;
    assert!(!harness.frame().ime, "the input method closes at once");
    harness.type_text("a");
    assert_eq!(
        (harness.app.query.as_str(), harness.app.typed.as_str()),
        ("", "a")
    );

    harness.click(Role::Button, "More");
    harness.key(Key::Down);
    harness.key(Key::Enter);
    assert!(
        harness.app.copied,
        "the menu is still used from the keyboard"
    );

    // A request that waits for the dialog to close is dropped with the focus.
    harness.app.holds = false;
    harness.click(Role::Button, "Settings");
    (harness.app.holds, harness.app.focus) = (true, true);
    harness.frame();
    harness.app.holds = false;
    harness.click(Role::Button, "Done");
    assert!(!harness.frame().ime);

    harness.app.focus = true;
    assert!(harness.frame().ime, "the input can take the focus again");
}

#[test]
fn tab_passes_over_a_widget_that_is_no_tab_stop() {
    use cpui::accesskit::Role;

    #[derive(Default)]
    struct Bar(Vec<&'static str>);
    impl App for Bar {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.0.clear();
            for (label, stop) in [("Close", false), ("Save", true), ("Open", true)] {
                if ui.button(label).tab_stop(stop).response().focused() {
                    self.0.push(label);
                }
            }
        }
    }

    let mut harness = window(Bar::default());
    let tab = |harness: &mut Harness<Bar>, back: bool| {
        harness.hold_shift(back);
        harness.key(Key::Tab);
        harness.hold_shift(false);
        harness.frame();
        harness.app.0.clone()
    };
    assert_eq!(tab(&mut harness, false), ["Save"]);
    assert_eq!(
        tab(&mut harness, true),
        ["Open"],
        "back past it, round to the end"
    );
    harness.click(Role::Button, "Close");
    assert_eq!(harness.app.0, ["Close"], "a press still focuses it");
    assert_eq!(
        tab(&mut harness, false),
        ["Save"],
        "and Tab goes on to its neighbor"
    );
}

#[test]
fn a_focus_ring_the_window_edge_would_cut_goes_inside() {
    // A window button drawn on a canvas, filled by its own painting.
    struct Corner(cpui::Rect);
    impl App for Corner {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.container(Style::row().w_fill().justify_end()).children(|ui| {
                let button = ui.canvas(46, 32).focusable().paint(|p| {
                    let (w, h) = p.size();
                    p.rect(cpui::Rect::new(0.0, 0.0, w, h), p.theme().muted);
                });
                self.0 = button.rect();
            });
        }
    }

    let mut harness = sized(Corner(cpui::Rect::default()), 200.0, 100.0);
    // The button's last column, at its middle.
    let (x, y) = (
        (harness.app.0.right() - 1.0) as u32,
        (harness.app.0.y + harness.app.0.h / 2.0) as u32,
    );
    let at = |harness: &Harness<Corner>| {
        let image = harness.snapshot();
        image.pixels[(y * image.width + x) as usize]
    };
    let before = at(&harness);
    harness.key(Key::Tab);
    assert_ne!(
        at(&harness),
        before,
        "the ring shows inside the button, over its fill"
    );
}

#[test]
fn a_focus_ring_a_scroll_area_would_cut_goes_inside() {
    // A button drawn on a canvas, in a scroll area as tall as it is, plus `pad` around it.
    struct Strip(f32, cpui::Rect);
    impl App for Strip {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.container(Style::column().p(20)).children(|ui| {
                ui.scroll().w(120).h(32.0 + 2.0 * self.0).p(self.0).children(|ui| {
                    let button = ui.canvas(46, 32).focusable().paint(|p| {
                        let (w, h) = p.size();
                        p.rect(cpui::Rect::new(0.0, 0.0, w, h), p.theme().muted);
                    });
                    self.1 = button.rect();
                });
            });
        }
    }

    // Whether focusing the button changes the first row of its fill, where an inside ring draws.
    let ring_inside = |pad: f32| {
        let mut harness = sized(Strip(pad, cpui::Rect::default()), 200.0, 100.0);
        let at = |harness: &Harness<Strip>| {
            let image = harness.snapshot();
            let (x, y) = (
                (harness.app.1.x + harness.app.1.w / 2.0) as u32,
                harness.app.1.y as u32,
            );
            image.pixels[(y * image.width + x) as usize]
        };
        let before = at(&harness);
        harness.key(Key::Tab);
        at(&harness) != before
    };
    assert!(ring_inside(0.0), "the area's edge would cut it");
    assert!(!ring_inside(4.0), "room around the button keeps it outside");
}

/// A field and a button as one widget of the app's own, returning the button's response.
struct Search<'a>(&'a mut String, &'a mut Vec<&'static str>);

impl Widget for Search<'_> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        ui.text_input(self.0);
        let go = ui.button("搜索").response();
        if go.focused() || go.lost_focus() {
            self.1.push("search");
        }
        go
    }
}

/// A combobox, whose input holds the keyboard for it, between a text input and a slider of two
/// thumbs.
#[derive(Default)]
struct Told {
    name: String,
    fruit: usize,
    low: f64,
    high: f64,
    query: String,
    lost: Vec<&'static str>,
    released: Vec<&'static str>,
}

impl App for Told {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let name = ui.text_input(&mut self.name).response();
        let fruit = ui.combobox(&mut self.fruit, &[(0, "苹果"), (1, "香蕉")]);
        let fruit = fruit.response();
        let volume = ui.range_slider(&mut self.low, &mut self.high, 0.0..=10.0);
        let volume = volume.aria_label("音量").response();
        ui.add(Search(&mut self.query, &mut self.lost));
        for (widget, response) in [("name", name), ("fruit", fruit), ("volume", volume)] {
            if response.lost_focus() {
                self.lost.push(widget);
            }
            if response.released() {
                self.released.push(widget);
            }
        }
    }
}

#[test]
fn widgets_are_told_when_the_keyboard_leaves_and_when_a_press_ends() {
    let mut harness = window(Told::default());
    // Into the name, then through its edit menu and out of it again.
    harness.key(Key::Tab);
    harness.secondary_click_at(harness.all(Role::TextInput)[0].center());
    harness.key(Key::Down);
    harness.key(Key::Escape);
    harness.frame();
    assert!(harness.app.lost.is_empty(), "the menu is the name's own");
    // On to the combobox, down its list and choosing there, then on.
    for key in [Key::Tab, Key::Down, Key::Down, Key::Enter, Key::Tab] {
        harness.key(key);
        harness.frame();
    }
    assert_eq!(harness.app.lost, ["name", "fruit"], "once each, on leaving");
    // From one thumb to the other is not leaving.
    harness.key(Key::Tab);
    harness.frame();
    assert_eq!(harness.app.lost, ["name", "fruit"]);
    // Typing in the app's own widget says nothing of the button beside the field.
    harness.key(Key::Tab);
    harness.type_text("a");
    assert_eq!(harness.app.query, "a");
    assert_eq!(harness.app.lost, ["name", "fruit", "volume"]);
    // Dragged and let go far from the slider.
    let at = harness.get(Role::Group, "音量").center();
    harness.press_at(at);
    harness.move_to((390.0, 290.0));
    assert!(harness.app.released.is_empty(), "still held");
    harness.release();
    harness.frame();
    assert_eq!(harness.app.released, ["volume"]);
}

/// Widgets whose own id is no Tab stop, and items that Tab passes over, each below the fold of a
/// dialog, where focus asked for waits for layout and then scrolls.
#[derive(Default)]
struct Deep {
    which: u8,
    at: Option<cpui::Time>,
    fruit: usize,
    row: Option<u8>,
    opened: bool,
    ask: bool,
    scrolled: f32,
    asked: Option<cpui::Response>,
}

impl App for Deep {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !std::mem::replace(&mut self.opened, true) {
            ui.open_dialog("d");
        }
        ui.dialog("d").title("Deep").children(|ui| {
            let area = ui.scroll().h(100).children_with_response(|ui| {
                ui.column().h(200).children(|_| {});
                let options = [(0, "Apple"), (1, "Pear")];
                match self.which {
                    0 => ui.time_input(&mut self.at).response(),
                    1 => ui.combobox(&mut self.fruit, &options).response(),
                    2 => {
                        ui.radio(&mut self.fruit, 0, "Apple");
                        ui.radio(&mut self.fruit, 1, "Pear").response()
                    }
                    _ => {
                        let mut second = None;
                        ui.tree(&mut self.row).children(|tree| {
                            tree.item(0, "one").show();
                            second = Some(tree.item(1, "two").show());
                        });
                        second.expect("declared")
                    }
                }
            });
            (self.asked, self.scrolled) = (Some(area.0), ui.scroll_offset(&area.1));
            if std::mem::take(&mut self.ask) {
                ui.focus(&area.0);
            }
        });
    }
}

#[test]
fn focus_asked_of_a_widget_reaches_its_part_or_item_and_scrolls_to_it() {
    for which in 0..4 {
        let app = Deep {
            which,
            ..Deep::default()
        };
        let mut harness = window(app);
        harness.app.ask = true;
        for _ in 0..3 {
            harness.frame();
        }
        assert!(
            harness.app.asked.is_some_and(|r| r.focused()),
            "widget {which}"
        );
        // The 100 pixel area reaches past the 200 above the widget.
        assert!(
            harness.app.scrolled > 120.0,
            "widget {which}: {}",
            harness.app.scrolled
        );
    }
}

#[test]
fn a_secondary_press_on_a_part_is_one_on_the_widget() {
    #[derive(Default)]
    struct Month {
        date: Option<cpui::Date>,
        rect: cpui::Rect,
        pressed: bool,
    }
    impl App for Month {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let calendar = ui.calendar(&mut self.date).response();
            self.rect = calendar.rect();
            self.pressed |= calendar.secondary_clicked();
        }
    }
    let mut harness = window(Month::default());
    harness.secondary_click_at(rect_center(harness.app.rect));
    assert!(harness.app.pressed);
}
