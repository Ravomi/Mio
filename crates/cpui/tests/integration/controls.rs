//! Radios, collapsibles, number inputs and tables.

use std::time::Duration;

use crate::common::{sized, window};

use cpui::accesskit::{Role, Toggled};
use cpui::{Align, App, Key, Style, TableColumn, Theme, Ui};
use cpui_test::Harness;

#[derive(Default)]
struct Page {
    plan: u8,
    open: bool,
    body_built: u32,
    amount: f64,
    amount_changes: u32,
    picked: Option<usize>,
    activated: Option<usize>,
    row_clicks: u32,
    selection_changes: u32,
    enter_leaked: bool,
    menu_open: bool,
    hovered_row: Option<usize>,
    removed: Option<usize>,
    cells: Vec<(usize, usize)>,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.cells.clear();
        ui.container(Style::column().p(20).gap(10).w(360)).children(|ui| {
            for (value, name) in [(0u8, "免费"), (1, "专业"), (2, "团队")] {
                ui.radio(&mut self.plan, value, name);
            }
            let open = ui.collapsible("高级设置").children(|ui| {
                self.body_built += 1;
                ui.text("折叠的内容");
            });
            self.open = open.is_some();
            let amount = ui.number_input(&mut self.amount, 0.0..=10.0).response();
            self.amount_changes += u32::from(amount.changed());
            let columns = [
                TableColumn::new("名称"),
                TableColumn::new("大小").w(80).align(Align::End),
            ];
            let cells = &mut self.cells;
            let table = ui.table(&columns, 100).row_height(20.0).h(120);
            let result = table.selected(&mut self.picked).show(|row, i| {
                for column in 0..2 {
                    cells.push((i, column));
                    row.text(format_args!("{i}-{column}"));
                }
                row.tooltip(format_args!("第 {i} 行"));
            });
            if result.activated().is_some() {
                self.activated = result.activated();
            }
            self.row_clicks += u32::from(result.response().clicked());
            self.selection_changes += u32::from(result.response().changed());
            self.enter_leaked |= ui.key_pressed(Key::Enter);
            let menu = ui.context_menu(&result.response());
            let remove = menu.children(|ui| ui.menu_item("删除").clicked());
            self.menu_open = remove.is_some();
            self.hovered_row = result.hovered();
            if remove == Some(true) {
                self.removed = self.picked;
            }
        });
    }
}

fn page() -> Harness<Page> {
    let app = Page {
        amount: 5.0,
        ..Page::default()
    };
    sized(app, 400.0, 500.0)
}

#[test]
fn radios_select_one_value() {
    let mut harness = page();
    assert_eq!(
        harness.get(Role::RadioButton, "免费").node.toggled(),
        Some(Toggled::True)
    );
    harness.click(Role::RadioButton, "团队");
    assert_eq!(harness.app.plan, 2);
    assert_eq!(
        harness.get(Role::RadioButton, "团队").node.toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        harness.get(Role::RadioButton, "免费").node.toggled(),
        Some(Toggled::False)
    );
}

#[test]
fn collapsing_builds_its_body_only_when_open() {
    let mut harness = page();
    assert_eq!(harness.app.body_built, 0);
    let header = harness.get(Role::Button, "高级设置").node;
    assert_eq!(header.is_expanded(), Some(false));
    harness.click(Role::Button, "高级设置");
    assert!(harness.app.open && harness.app.body_built > 0);
    assert_eq!(
        harness.get(Role::Button, "高级设置").node.is_expanded(),
        Some(true)
    );
}

/// Content is built until collapsing finishes.
#[test]
fn collapsing_animates_its_height() {
    let mut harness = page();
    // The harness turns transitions off.
    harness.ctx.set_themes(Theme::light(), Theme::dark());
    let below = |harness: &Harness<Page>| harness.only(Role::SpinButton).node.bounds().unwrap().y0;
    let mut step = |harness: &mut Harness<Page>| {
        harness.advance(Duration::from_millis(20));
        below(harness)
    };
    let closed = step(&mut harness);
    let header = harness.get(Role::Button, "高级设置").center();
    let click = |harness: &mut Harness<Page>, step: &mut dyn FnMut(&mut Harness<Page>) -> f64| {
        harness.ctx.input.pointer = Some(header);
        (harness.ctx.input.pressed, harness.ctx.input.down) = (true, true);
        step(harness);
        (harness.ctx.input.released, harness.ctx.input.down) = (true, false);
    };
    click(&mut harness, &mut step);
    let opening: Vec<f64> = (0..3).map(|_| step(&mut harness)).collect();
    assert!(
        opening.windows(2).all(|w| w[0] < w[1]) && closed < opening[0],
        "widgets below move down frame by frame while opening: {closed} {opening:?}"
    );
    let open = (0..20).map(|_| step(&mut harness)).last().unwrap();
    assert!(opening[2] < open);
    assert_eq!(
        step(&mut harness),
        open,
        "nothing moves after the transition ends"
    );

    click(&mut harness, &mut step);
    let closing = step(&mut harness);
    assert!(
        closed < closing && closing < open,
        "halfway closed: {closing}"
    );
    assert!(harness.app.open, "content stays while closing");
    let built = harness.app.body_built;
    let path: Vec<f64> = (0..20).map(|_| step(&mut harness)).collect();
    // No jump at the last step: the gap collapses with the height.
    let last = (path.windows(2).map(|w| w[0] - w[1])).rfind(|&moved| moved > 0.0);
    assert!(
        last.unwrap() < (open - closed) / 3.0,
        "frames while closing: {closing} {path:?}"
    );
    let end = path[19];
    assert_eq!(end, closed, "back in place once closed");
    assert!(!harness.app.open);
    step(&mut harness);
    assert!(harness.app.body_built > built);
    let settled = harness.app.body_built;
    step(&mut harness);
    assert_eq!(
        harness.app.body_built, settled,
        "content is not built once closed"
    );
}

#[test]
fn number_input_steps_parses_and_clamps() {
    let mut harness = page();
    harness.click(Role::Button, "Increase");
    assert_eq!((harness.app.amount, harness.app.amount_changes), (6.0, 1));
    // Valid input applies at once; out of range clamps.
    let input = harness.only(Role::SpinButton).node;
    assert_eq!(input.value(), Some("6"));
    assert_eq!(input.numeric_value(), Some(6.0));
    assert_eq!(
        (input.min_numeric_value(), input.max_numeric_value()),
        (Some(0.0), Some(10.0))
    );
    harness.click_at(harness.only(Role::SpinButton).center());
    harness.key(Key::SelectAll);
    harness.type_text("3.5");
    assert_eq!(harness.app.amount, 3.5);
    harness.key(Key::SelectAll);
    harness.type_text("abc");
    assert_eq!(harness.app.amount, 3.5, "not a number keeps the old value");
    harness.key(Key::SelectAll);
    harness.type_text("99");
    assert_eq!(harness.app.amount, 10.0);
    harness.key(Key::Down);
    assert_eq!(harness.app.amount, 9.0);
}

#[test]
fn table_builds_visible_rows_and_reports_clicks() {
    let mut harness = page();
    let rows: Vec<usize> = harness.app.cells.iter().map(|&(row, _)| row).collect();
    assert_eq!(rows.first(), Some(&0));
    assert!(
        rows.iter().all(|&row| row < 8),
        "only visible rows are built: {rows:?}"
    );
    assert!(harness.app.cells.contains(&(0, 1)));
    harness.click_at(row_point(&harness, 2));
    assert_eq!(harness.app.picked, Some(2));
}

#[test]
fn arrow_keys_move_the_table_selection_and_keep_it_visible() {
    let mut harness = page();
    harness.click_at(row_point(&harness, 0));
    assert_eq!(harness.app.picked, Some(0));
    for _ in 0..3 {
        harness.key(Key::Down);
    }
    assert_eq!(harness.app.picked, Some(3));
    harness.key(Key::End);
    assert_eq!(harness.app.picked, Some(99));
    harness.frame();
    assert!(
        harness.app.cells.contains(&(99, 0)),
        "{:?}",
        harness.app.cells.last()
    );
    harness.key(Key::Up);
    assert_eq!(harness.app.picked, Some(98));
}

#[test]
fn page_keys_and_a_selection_set_by_the_app_keep_the_row_visible() {
    let mut harness = page();
    harness.click_at(row_point(&harness, 0));
    harness.key(Key::PageDown);
    // About 4 rows are visible, one page.
    let page = harness.app.picked.unwrap();
    assert!((3..=5).contains(&page), "{page}");
    harness.key(Key::PageDown);
    assert_eq!(harness.app.picked, Some(2 * page));
    harness.key(Key::PageUp);
    assert_eq!(harness.app.picked, Some(page));
    harness.app.picked = Some(60);
    harness.frame();
    harness.frame();
    assert!(
        harness.app.cells.contains(&(60, 0)),
        "{:?}",
        harness.app.cells.first()
    );
}

/// `off` disables the group; one more checkbox is disabled by itself.
#[derive(Default)]
struct Locked {
    off: bool,
    name: String,
    agree: bool,
    plan: u8,
    volume: f64,
    fruit: usize,
    amount: f64,
    clicks: u32,
    alone: bool,
}

impl App for Locked {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(360)).children(|ui| {
            ui.container(Style::default()).disabled(self.off).children(|ui| {
                ui.text_input(&mut self.name).placeholder("名字");
                ui.checkbox(&mut self.agree, "同意");
                ui.radio(&mut self.plan, 1, "专业");
                ui.slider(&mut self.volume, 0.0..=10.0);
                ui.select(&mut self.fruit, &[(0, "苹果"), (1, "香蕉")]);
                ui.number_input(&mut self.amount, 0.0..=10.0);
                self.clicks += u32::from(ui.button("提交").clicked());
            });
            ui.checkbox(&mut self.alone, "单独停用").disabled(true);
        });
    }
}

#[test]
fn a_disabled_scope_ignores_pointer_and_keyboard() {
    let mut harness = sized(
        Locked {
            off: true,
            ..Locked::default()
        },
        400.0,
        500.0,
    );
    let roles = [
        Role::TextInput,
        Role::CheckBox,
        Role::RadioButton,
        Role::Slider,
        Role::ComboBox,
        Role::Button,
    ];
    for role in roles {
        let first = harness.all(role).swap_remove(0);
        assert!(
            first.node.is_disabled(),
            "{role:?} should be marked disabled"
        );
        harness.click_at(first.center());
    }
    for _ in 0..4 {
        harness.key(Key::Tab);
        harness.ctx.input.keys.push(Key::Space);
        harness.type_text("x");
    }
    let app = &harness.app;
    assert_eq!((app.name.as_str(), app.agree, app.plan), ("", false, 0));
    assert_eq!(
        (app.volume, app.fruit, app.amount, app.clicks),
        (0.0, 0, 0.0, 0)
    );
    assert!(
        !app.alone,
        "a checkbox disabled on its own does not respond"
    );
}

#[test]
fn the_same_widgets_respond_when_the_scope_is_enabled() {
    let mut harness = sized(Locked::default(), 400.0, 500.0);
    for role in [Role::CheckBox, Role::RadioButton] {
        let first = harness.all(role).swap_remove(0);
        assert!(!first.node.is_disabled());
        harness.click_at(first.center());
    }
    assert!(harness.app.agree && harness.app.plan == 1);
    let boxes: Vec<bool> = (harness.all(Role::CheckBox).iter())
        .map(|checkbox| checkbox.node.is_disabled())
        .collect();
    assert_eq!(boxes, [false, true]);
}

#[derive(Default)]
struct Filled {
    text: String,
    number: f64,
    level: f64,
    choice: usize,
    widths: [f32; 5],
}

impl App for Filled {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().w(300).gap(8)).children(|ui| {
            let button = ui.button("确定").w_fill().response();
            let text = ui.text_input(&mut self.text).w_fill().response();
            let slider = ui.slider(&mut self.level, 0.0..=1.0).w_fill().response();
            let options = [(0, "甲"), (1, "乙")];
            let select = ui.select(&mut self.choice, &options).w_fill().response();
            let number = ui.number_input(&mut self.number, 0.0..=9.0).w_fill().response();
            self.widths = [button, text, slider, select, number].map(|r| r.rect().w);
        });
    }
}

#[test]
fn w_fill_makes_each_control_take_the_container_width() {
    let mut harness = window(Filled::default());
    harness.frame();
    let [button, text, slider, select, number] = harness.app.widths;
    assert_eq!([button, text, slider, select], [300.0; 4]);
    assert!((200.0..300.0).contains(&number), "{number}");
}

/// A point in row `row`: a 20 px header, a 1 px line, then 20 px rows.
fn row_point(harness: &Harness<Page>, row: usize) -> (f32, f32) {
    let b = harness.only(Role::Table).node.bounds().unwrap();
    (
        b.x0 as f32 + 40.0,
        b.y0 as f32 + 21.0 + (row as f32 + 0.5) * 20.0,
    )
}

#[test]
fn double_click_activates_a_table_row() {
    let mut harness = page();
    let at = row_point(&harness, 2);
    harness.click_at(at);
    assert_eq!((harness.app.picked, harness.app.activated), (Some(2), None));
    harness.click_at(at);
    assert_eq!(
        (harness.app.picked, harness.app.activated),
        (Some(2), Some(2))
    );
    assert_eq!(
        (harness.app.row_clicks, harness.app.selection_changes),
        (2, 1)
    );
}

#[test]
fn enter_activates_the_selected_row_and_is_not_passed_on() {
    let mut harness = page();
    harness.click_at(row_point(&harness, 0));
    harness.key(Key::Down);
    // Arrow selection is not a click.
    assert_eq!((harness.app.picked, harness.app.row_clicks), (Some(1), 1));
    harness.key(Key::Enter);
    assert_eq!(harness.app.activated, Some(1));
    assert!(
        !harness.app.enter_leaked,
        "enter still reached the ui after the table"
    );
}

#[test]
fn secondary_click_selects_the_row_and_opens_the_table_menu() {
    let mut harness = page();
    harness.secondary_click_at(row_point(&harness, 3));
    harness.frame();
    assert_eq!((harness.app.picked, harness.app.activated), (Some(3), None));
    assert!(harness.app.menu_open);
    assert_eq!(harness.app.row_clicks, 0);

    harness.click_at(harness.only(Role::MenuItem).center());
    harness.frame();
    assert_eq!(harness.app.removed, Some(3));
    assert!(!harness.app.menu_open);
}

#[test]
fn a_hovered_row_shows_its_own_tooltip() {
    let mut harness = page();
    let tooltip = |harness: &Harness<Page>| {
        let tip = harness.all(Role::Tooltip).pop()?;
        let mut texts = harness.all(Role::Label).into_iter();
        let text = texts.find(|text| tip.node.children().contains(&text.id))?;
        text.name().map(str::to_owned)
    };
    harness.move_to(row_point(&harness, 1));
    harness.frame();
    assert_eq!(harness.app.hovered_row, Some(1));
    assert_eq!(tooltip(&harness), None, "not shown before the hover delay");

    harness.advance(Duration::from_millis(600));
    assert_eq!(tooltip(&harness).as_deref(), Some("第 1 行"));

    // Right after one tooltip the next shows without the wait.
    harness.move_to(row_point(&harness, 2));
    harness.frame();
    assert_eq!(harness.app.hovered_row, Some(2));
    assert_eq!(tooltip(&harness).as_deref(), Some("第 2 行"));

    // Away for a while, the wait is back.
    harness.leave();
    harness.advance(Duration::from_millis(2400));
    harness.move_to(row_point(&harness, 1));
    harness.frame();
    assert_eq!(tooltip(&harness), None);
    harness.advance(Duration::from_millis(400));
    assert_eq!(tooltip(&harness).as_deref(), Some("第 1 行"));
}

#[derive(Default)]
struct Listing {
    list: Option<cpui::Response>,
    menu: bool,
    count: u64,
}

impl App for Listing {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let list = ui.list(100).row_height(20.0).h(200).show(|ui, row| {
            ui.button(format_args!("第 {row} 行")).ghost().small();
        });
        self.menu |= ui
            .context_menu(&list)
            .children(|ui| ui.menu_item("全部复制").clicked())
            .is_some();
        self.list = Some(list);
        ui.slider(&mut self.count, 0..=1000).step(1);
    }
}

#[test]
fn a_list_reports_the_pointer_over_its_rows_and_opens_its_menu() {
    let mut harness = sized(Listing::default(), 300.0, 300.0);
    let r = harness.app.list.unwrap().rect();
    assert!(r.h > 100.0, "{r:?}");
    // A button in a row counts as over the list.
    let on = (r.x + 20.0, r.y + 10.0);
    harness.move_to(on);
    harness.frame();
    assert!(harness.app.list.unwrap().hovered());
    harness.secondary_click_at(on);
    harness.frame();
    assert!(harness.app.menu, "right click opens the list's menu");
}
