//! Selects with many options: only the options near view are built.

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Key, Style, Ui};
use cpui_test::Harness;

/// A select of a thousand options.
struct Thousand {
    selected: usize,
    options: Vec<(usize, String)>,
}

impl Thousand {
    fn new(selected: usize) -> Thousand {
        let options = (0..1000).map(|i| (i, format!("Option {i}"))).collect();
        Thousand { selected, options }
    }
}

impl App for Thousand {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            ui.select(&mut self.selected, &self.options).w(200);
        });
    }
}

fn listed(harness: &Harness<Thousand>) -> Vec<String> {
    let options = harness.all(Role::ListBoxOption);
    options.iter().filter_map(|option| option.name().map(str::to_owned)).collect()
}

#[test]
fn a_long_select_builds_the_options_near_view_and_its_ends() {
    let mut harness = window(Thousand::new(500));
    harness.click_at(harness.only(Role::ComboBox).center());
    let listed = listed(&harness);
    assert!(listed.len() < 60, "built {} options", listed.len());
    for kept in ["Option 0", "Option 1", "Option 500", "Option 999"] {
        assert!(listed.iter().any(|l| l == kept), "{kept} in {listed:?}");
    }
    // Up from the first option wraps to the last.
    harness.key(Key::Down);
    harness.key(Key::Up);
    harness.key(Key::Enter);
    assert_eq!(harness.app.selected, 999);
}

#[test]
fn scrolling_a_long_select_builds_the_options_it_reaches() {
    let mut harness = window(Thousand::new(0));
    harness.click_at(harness.only(Role::ComboBox).center());
    let field = harness.only(Role::ComboBox).rect();
    harness.scroll_at(
        (field.x + 20.0, field.bottom() + 40.0),
        0.0,
        20.0 * 28.0 * 10.0,
    );
    let listed = listed(&harness);
    assert!(listed.len() < 60, "built {} options", listed.len());
    assert!(listed.iter().any(|l| l == "Option 210"), "{listed:?}");
}

#[test]
fn a_press_opens_the_select_and_letting_go_on_an_option_chooses_it() {
    let mut harness = window(Thousand::new(0));
    harness.press_at(harness.only(Role::ComboBox).center());
    assert!(
        !listed(&harness).is_empty(),
        "open while the button is held"
    );
    let option = harness.get(Role::ListBoxOption, "Option 3").center();
    harness.move_to(option);
    harness.release_at(option);
    assert_eq!(harness.app.selected, 3);
    assert!(listed(&harness).is_empty());
}

/// A select as wide as its options, whose labels the test changes.
struct Labels {
    selected: usize,
    labels: Vec<(usize, String)>,
}

impl App for Labels {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            ui.select(&mut self.selected, &self.labels);
        });
    }
}

#[test]
fn the_width_follows_the_labels_as_they_change() {
    let labels = vec![(0, "Tea".to_owned()), (1, "Milk".to_owned())];
    let mut harness = window(Labels {
        selected: 0,
        labels,
    });
    harness.frame();
    let narrow = harness.only(Role::ComboBox).rect().w;
    harness.app.labels[1].1 = "Milk with a long description".to_owned();
    harness.frame();
    harness.frame();
    assert!(
        harness.only(Role::ComboBox).rect().w > narrow + 50.0,
        "{} after {narrow}",
        harness.only(Role::ComboBox).rect().w
    );
}

/// Scrolls an open `Thousand` select by about `rows` options.
fn scroll_list(harness: &mut Harness<Thousand>, rows: f32) {
    let field = harness.only(Role::ComboBox).rect();
    harness.scroll_at((field.x + 20.0, field.bottom() + 40.0), 0.0, rows * 28.0);
}

#[test]
fn the_focused_option_keeps_its_place_when_scrolled_out_of_view() {
    let mut harness = window(Thousand::new(0));
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.key(Key::Down);
    harness.key(Key::Down);
    scroll_list(&mut harness, 400.0);
    // The next option, not the first one near view.
    harness.key(Key::Down);
    harness.key(Key::Enter);
    assert_eq!(harness.app.selected, 2);

    harness.click_at(harness.only(Role::ComboBox).center());
    harness.key(Key::Down);
    scroll_list(&mut harness, 400.0);
    harness.key(Key::Enter);
    assert_eq!(
        harness.app.selected, 0,
        "Enter chooses the focused option out of view"
    );
}

#[test]
fn assistive_technology_hears_how_many_options_there_are() {
    let mut harness = window(Thousand::new(500));
    harness.click_at(harness.only(Role::ComboBox).center());
    let list = harness.all(Role::ListBox).pop().unwrap().node;
    assert_eq!(list.size_of_set(), Some(1000));
    let option = harness.get(Role::ListBoxOption, "Option 500").node;
    assert_eq!(option.position_in_set(), Some(500));
}

/// A select and tabs with their middle choice disabled, and a combobox of several with that one
/// chosen already.
#[derive(Default)]
struct Locked {
    pick: u8,
    tab: u8,
    roles: Vec<u8>,
}

impl App for Locked {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let all = [(0, "甲"), (1, "乙"), (2, "丙")];
        ui.select(&mut self.pick, &all).disabled_options(&[1]);
        ui.tabs(&mut self.tab, &[(0, "一"), (1, "二"), (2, "三")]).disabled_tabs(&[1]);
        ui.multi_combobox(&mut self.roles, &all).disabled_options(&[1]);
    }
}

#[test]
fn disabled_choices_are_passed_over_and_kept() {
    let mut harness = window(Locked {
        roles: vec![1, 0],
        ..Locked::default()
    });
    harness.key(Key::Tab);
    harness.key(Key::Down);
    harness.key(Key::Tab);
    harness.key(Key::Right);
    assert_eq!((harness.app.pick, harness.app.tab), (2, 2));
    assert!(harness.get(Role::Tab, "二").node.is_disabled());
    harness.click(Role::Tab, "二");
    assert_eq!(harness.app.tab, 2);
    // Backspace takes the choice that can be removed, then nothing.
    harness.key(Key::Tab);
    harness.key(Key::Backspace);
    harness.key(Key::Backspace);
    assert_eq!(harness.app.roles, [1]);
    // The list opens past the disabled option, which Enter would otherwise choose again.
    harness.key(Key::Down);
    harness.key(Key::Enter);
    assert_eq!(harness.app.roles, [1, 2]);
}
