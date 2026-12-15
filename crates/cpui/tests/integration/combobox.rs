//! Comboboxes: typing in the field filters the options, for one value or several.

use std::cell::Cell;
use std::fmt;

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{App, Key, Sizing, Ui};
use cpui_test::Harness;

const FRUITS: [(u8, &str); 5] = [
    (1, "Apple"),
    (2, "Apricot"),
    (3, "Banana"),
    (4, "Cherry"),
    (5, "Grape"),
];

#[derive(Default)]
struct Page {
    fruit: u8,
    changes: u32,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        // The button above keeps the list below the combobox.
        ui.button("Other");
        let combobox = ui.combobox(&mut self.fruit, &FRUITS).placeholder("Pick");
        self.changes += u32::from(combobox.w(200).changed());
    }
}

fn options(harness: &Harness<impl App>) -> Vec<String> {
    (harness.all(Role::ListBoxOption).iter())
        .map(|option| option.name().unwrap().to_owned())
        .collect()
}

fn open(harness: &mut Harness<impl App>) {
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.frame();
}

#[test]
fn it_shows_the_placeholder_until_a_value_matches() {
    let mut harness = window(Page::default());
    let node = harness.only(Role::ComboBox).node;
    assert_eq!((node.value(), node.placeholder()), (None, Some("Pick")));
    assert_eq!(node.is_expanded(), Some(false));
    harness.app.fruit = 3;
    harness.frame();
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("Banana"));
}

#[test]
fn a_closed_unfocused_combobox_skips_match_formatting() {
    struct Label {
        text: &'static str,
        formats: Cell<usize>,
    }

    impl fmt::Display for Label {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            self.formats.set(self.formats.get() + 1);
            f.write_str(self.text)
        }
    }

    struct Picker {
        selected: Vec<u8>,
        multiple: bool,
        width: Option<Sizing>,
        options: [(u8, Label); 2],
    }

    impl App for Picker {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.column().w(260).children(|ui| {
                let field = if self.multiple {
                    ui.multi_combobox(&mut self.selected, &self.options)
                } else {
                    ui.combobox(&mut self.selected[0], &self.options)
                };
                field.when_some(self.width, |field, width| field.w(width));
            });
        }
    }

    for (width, multiple, formats) in [
        (Some(Sizing::Fixed(200.0)), false, 0),
        (Some(Sizing::FILL), false, 0),
        (Some(Sizing::Percent(0.75)), false, 0),
        (None, true, 0),
        (None, false, 1), // Automatic width still checks its measurement cache.
    ] {
        let mut harness = window(Picker {
            selected: vec![1],
            multiple,
            width,
            options: [(1, "Apple"), (2, "Pear")].map(|(id, text)| {
                (
                    id,
                    Label {
                        text,
                        formats: Cell::new(0),
                    },
                )
            }),
        });
        harness.app.options[1].1.formats.set(0);
        harness.frame();
        let field = harness.only(Role::ComboBox);
        assert_eq!(field.node.is_expanded(), Some(false));
        assert_eq!(
            harness.app.options[1].1.formats.get(),
            formats,
            "unselected label formats with width {width:?}, multiple: {multiple}"
        );

        harness.app.options[1].1.text = "Green pear";
        harness.click_at(field.center());
        harness.frame();
        harness.click(Role::ListBoxOption, "Green pear");
        let expected: &[u8] = if multiple { &[1, 2] } else { &[2] };
        assert_eq!(harness.app.selected, expected);
    }
}

#[test]
fn typing_filters_the_options_ignoring_case() {
    let mut harness = window(Page::default());
    open(&mut harness);
    assert_eq!(harness.only(Role::ComboBox).node.is_expanded(), Some(true));
    assert_eq!(options(&harness).len(), 5);
    harness.type_text("AP");
    harness.frame();
    assert_eq!(options(&harness), ["Apple", "Apricot", "Grape"]);
    harness.type_text("r");
    harness.frame();
    assert_eq!(options(&harness), ["Apricot"]);
    harness.type_text("zz");
    harness.frame();
    assert!(options(&harness).is_empty());
    harness.get(Role::Label, "No results");
    assert_eq!(
        (harness.app.fruit, harness.app.changes),
        (0, 0),
        "filtering does not change the value"
    );
}

#[test]
fn composing_does_not_filter_until_mixed_text_is_committed() {
    #[derive(Default)]
    struct Picker {
        selected: u8,
    }

    impl App for Picker {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.button("Other");
            ui.combobox(
                &mut self.selected,
                &[
                    (1, "工具Tool"),
                    (2, "Tool软件Kit"),
                    (3, "TOOL软件下载"),
                    (4, "tool"),
                ],
            );
        }
    }

    let mut harness = window(Picker::default());
    open(&mut harness);
    harness.type_text("tOOL");
    harness.frame();
    assert_eq!(
        options(&harness),
        ["工具Tool", "Tool软件Kit", "TOOL软件下载", "tool"]
    );

    let preedit = "ruanjian";
    assert!(harness.compose(preedit).ime);
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("tOOL"));
    assert_eq!(
        options(&harness),
        ["工具Tool", "Tool软件Kit", "TOOL软件下载", "tool"]
    );

    harness.type_text("软件");
    harness.frame();
    assert_eq!(options(&harness), ["Tool软件Kit", "TOOL软件下载"]);

    harness.type_text("kIT");
    harness.frame();
    assert_eq!(options(&harness), ["Tool软件Kit"]);
    harness.key(Key::Enter);
    assert_eq!(harness.app.selected, 2);
}

#[test]
fn keys_the_list_takes_leave_the_typing_order_intact() {
    let mut harness = window(Page::default());
    open(&mut harness);
    // In one frame: the list takes Down, and Backspace still removes the `x` typed before it.
    harness.ctx.input.text.push_str("ap");
    harness.ctx.input.push_key(Key::Down);
    harness.ctx.input.text.push('x');
    harness.ctx.input.push_key(Key::Backspace);
    harness.type_text("r");
    harness.frame();
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("apr"));
}

#[test]
fn han_queries_match_contiguous_text_in_mixed_labels() {
    #[derive(Default)]
    struct Picker(usize);

    impl App for Picker {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.button("Other");
            ui.combobox(
                &mut self.0,
                &[
                    (1, "工具Kit"),
                    (2, "工具CATALOG"),
                    (3, "工Tool具"),
                    (4, "Device工具Kit"),
                ],
            )
            .w(200);
        }
    }

    let mut harness = window(Picker::default());
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.frame();

    let preedit = "gongju";
    assert!(harness.compose(preedit).ime);
    assert_eq!(harness.only(Role::ListBox).node.size_of_set(), Some(4));
    harness.compose("");

    harness.type_text("工具");
    assert_eq!(
        options(&harness),
        ["工具Kit", "工具CATALOG", "Device工具Kit"]
    );
    harness.type_text("kIT");
    assert_eq!(options(&harness), ["工具Kit", "Device工具Kit"]);
    harness.key(Key::Down);
    harness.key(Key::Enter);
    assert_eq!(harness.app.0, 4);
}

#[test]
fn arrows_move_through_the_matches_and_enter_chooses() {
    let mut harness = window(Page::default());
    open(&mut harness);
    harness.type_text("a");
    harness.frame();
    assert_eq!(options(&harness), ["Apple", "Apricot", "Banana", "Grape"]);
    harness.key(Key::Down);
    harness.key(Key::Down);
    harness.key(Key::Up);
    harness.key(Key::Enter);
    assert_eq!((harness.app.fruit, harness.app.changes), (2, 1));
    let node = harness.only(Role::ComboBox).node;
    assert_eq!(
        (node.value(), node.is_expanded()),
        (Some("Apricot"), Some(false))
    );
    assert!(
        options(&harness).is_empty(),
        "the list closes after a selection"
    );
    // Focus stays: an arrow shows every option again, with the current one highlighted.
    harness.key(Key::Down);
    harness.frame();
    assert_eq!(options(&harness).len(), 5);
    assert_eq!(
        harness.app.fruit, 2,
        "the arrow that opens it does not move"
    );
    harness.key(Key::Down);
    harness.key(Key::Enter);
    assert_eq!(harness.app.fruit, 3);
}

#[test]
fn clicking_an_option_chooses_it() {
    let mut harness = window(Page::default());
    open(&mut harness);
    harness.click(Role::ListBoxOption, "Cherry");
    harness.frame();
    assert_eq!((harness.app.fruit, harness.app.changes), (4, 1));
    open(&mut harness);
    let selected: Vec<_> = (harness.all(Role::ListBoxOption).into_iter())
        .filter(|option| option.node.is_selected() == Some(true))
        .map(|option| option.name().unwrap().to_owned())
        .collect();
    assert_eq!(selected, ["Cherry"]);
    // Choosing the same option is not a change.
    harness.click(Role::ListBoxOption, "Cherry");
    harness.frame();
    assert_eq!(harness.app.changes, 1);
}

#[test]
fn escape_and_a_press_outside_close_it_without_choosing() {
    let mut harness = window(Page::default());
    open(&mut harness);
    harness.type_text("ban");
    harness.key(Key::Escape);
    harness.frame();
    assert!(options(&harness).is_empty());
    assert_eq!(harness.app.fruit, 0);
    open(&mut harness);
    assert_eq!(options(&harness).len(), 5);
    harness.click(Role::Button, "Other");
    harness.frame();
    assert!(options(&harness).is_empty());
    assert_eq!((harness.app.fruit, harness.app.changes), (0, 0));
}

#[test]
fn typing_in_the_closed_field_opens_the_list() {
    let mut harness = window(Page::default());
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    assert_eq!(harness.only(Role::ComboBox).node.is_expanded(), Some(false));
    harness.type_text("ch");
    harness.frame();
    assert_eq!(options(&harness), ["Cherry"]);
    harness.key(Key::Enter);
    assert_eq!(harness.app.fruit, 4);
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("Cherry"));
}

#[test]
fn closing_without_choosing_puts_the_chosen_option_back() {
    let mut harness = window(Page {
        fruit: 3,
        ..Page::default()
    });
    open(&mut harness);
    // The chosen text is selected, so typing replaces it; every option shows until then.
    assert_eq!(options(&harness).len(), 5);
    harness.type_text("gr");
    harness.frame();
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("gr"));
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("Banana"));
    assert_eq!((harness.app.fruit, harness.app.changes), (3, 0));
    // Closing the list leaves the keyboard in the field.
    assert_eq!(harness.focused(), Some(harness.only(Role::ComboBox)));
}

#[derive(Default)]
struct Many {
    fruits: Vec<u8>,
    changes: u32,
}

impl App for Many {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.button("Other");
        let combobox = ui.multi_combobox(&mut self.fruits, &FRUITS).placeholder("Pick");
        self.changes += u32::from(combobox.changed());
    }
}

#[test]
fn several_options_are_chosen_and_removed() {
    let mut harness = window(Many::default());
    let field = harness.only(Role::ComboBox);
    assert_eq!(field.node.placeholder(), Some("Pick"));
    harness.click_at(field.center());
    harness.frame();
    harness.click(Role::ListBoxOption, "Banana");
    harness.frame();
    // The list stays open for the next one.
    harness.click(Role::ListBoxOption, "Apple");
    harness.frame();
    assert_eq!(
        (harness.app.fruits.clone(), harness.app.changes),
        (vec![3, 1], 2)
    );
    assert_eq!(harness.only(Role::ComboBox).node.is_expanded(), Some(true));
    // Typing filters, Enter chooses, and the text is cleared for the next search.
    harness.type_text("gr");
    harness.frame();
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(harness.app.fruits, [3, 1, 5]);
    assert_eq!(harness.only(Role::ComboBox).node.value(), None);
    // Choosing a chosen option removes it.
    harness.click(Role::ListBoxOption, "Apple");
    harness.frame();
    assert_eq!(harness.app.fruits, [3, 5]);
    // Backspace in the empty field removes the last one.
    harness.key(Key::Backspace);
    assert_eq!(harness.app.fruits, [3]);
    // Each chosen option has a button that removes it.
    let remove = (harness.all(Role::Button).into_iter())
        .find(|button| button.node.description() == Some("Banana"));
    harness.click_at(remove.expect("a button to remove Banana").center());
    harness.frame();
    assert!(harness.app.fruits.is_empty());
    assert_eq!(harness.only(Role::ComboBox).node.is_expanded(), Some(true));
    assert_eq!(harness.app.changes, 6);
}

/// Tags the user may create: the app adds each one to its options and chooses it.
#[derive(Default)]
struct Tags {
    known: Vec<(String, String)>,
    chosen: Vec<String>,
    created: Option<String>,
    made: Vec<String>,
}

impl App for Tags {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.button("Other");
        ui.multi_combobox(&mut self.chosen, &self.known)
            .creatable(&mut self.created)
            .changed();
        if let Some(name) = self.created.take() {
            self.known.push((name.clone(), name.clone()));
            self.chosen.push(name.clone());
            self.made.push(name);
        }
    }
}

#[test]
fn a_typed_text_that_matches_no_option_is_offered_as_a_new_one() {
    let known = ["Apple", "Apricot"].map(|name| (name.to_owned(), name.to_owned()));
    let mut harness = window(Tags {
        known: known.into(),
        ..Tags::default()
    });
    open(&mut harness);
    // Text that names an option, whatever its case, offers nothing: Enter chooses the option.
    harness.type_text("APPLE");
    harness.frame();
    assert_eq!(options(&harness), ["Apple"]);
    harness.key(Key::Enter);
    assert_eq!((harness.app.chosen.len(), harness.app.made.len()), (1, 0));
    // Text some options contain adds a row after them, reached with the arrow keys.
    harness.type_text("ap");
    harness.frame();
    assert_eq!(options(&harness), ["Apple", "Apricot", "Create “ap”"]);
    harness.key(Key::Down);
    harness.key(Key::Down);
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(harness.app.made, ["ap"]);
    // The field is cleared and the list stays open with the new option in it.
    assert_eq!(harness.only(Role::ComboBox).node.value(), None);
    assert_eq!(options(&harness), ["Apple", "Apricot", "ap"]);
    // With no match the row is the only one, the spaces around the text are left out, and a
    // click is as good as Enter.
    harness.type_text(" Fig ");
    harness.frame();
    assert_eq!(options(&harness), ["Create “Fig”"]);
    harness.key(Key::Enter);
    harness.type_text("Kiwi");
    harness.frame();
    harness.click(Role::ListBoxOption, "Create “Kiwi”");
    harness.frame();
    assert_eq!(harness.app.made, ["ap", "Fig", "Kiwi"]);
}

#[test]
fn a_click_on_the_arrow_or_a_check_is_on_the_field_or_its_option() {
    let mut harness = window(Many::default());
    // The arrow is past the end of the text, and a check at the end of its option.
    let text = harness.only(Role::ComboBox).node.bounds().unwrap();
    harness.click_at((text.x1 as f32 + 13.0, (text.y0 + text.y1) as f32 / 2.0));
    assert_eq!(harness.only(Role::ComboBox).node.is_expanded(), Some(true));
    harness.click(Role::ListBoxOption, "Banana");
    harness.frame();
    let option = harness.get(Role::ListBoxOption, "Banana").node.bounds().unwrap();
    harness.click_at((
        option.x1 as f32 - 13.0,
        (option.y0 + option.y1) as f32 / 2.0,
    ));
    assert!(harness.app.fruits.is_empty());
}

struct NumberedLabel {
    number: usize,
    formats: Cell<usize>,
}

impl fmt::Display for NumberedLabel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.formats.set(self.formats.get() + 1);
        write!(f, "Option {}", self.number)
    }
}

/// A combobox of a thousand options.
struct Thousand {
    value: usize,
    options: Vec<(usize, NumberedLabel)>,
}

impl App for Thousand {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.button("Other");
        ui.combobox(&mut self.value, &self.options).w(200);
    }
}

#[test]
fn a_long_list_builds_and_formats_the_options_near_view_and_follows_the_keyboard() {
    let options = (0..1000)
        .map(|i| {
            (
                i,
                NumberedLabel {
                    number: i,
                    formats: Cell::new(0),
                },
            )
        })
        .collect();
    let mut harness = window(Thousand { value: 0, options });
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.frame();
    assert_eq!(harness.only(Role::ListBox).node.size_of_set(), Some(1000));
    for (_, label) in &harness.app.options {
        label.formats.set(0);
    }
    harness.frame();
    let formats: usize = harness.app.options.iter().map(|(_, label)| label.formats.get()).sum();
    assert!(formats < 60, "formatted {formats} labels");

    let built = |harness: &Harness<Thousand>| harness.all(Role::ListBoxOption).len();
    assert!(built(&harness) < 60, "built {} options", built(&harness));
    for _ in 0..100 {
        harness.key(Key::Down);
    }
    assert!(built(&harness) < 60);
    assert_eq!(
        harness.get(Role::ListBoxOption, "Option 100").node.position_in_set(),
        Some(100)
    );
    harness.key(Key::Enter);
    assert_eq!(harness.app.value, 100);

    // Opening with a selection further down and then clearing a query both restore all rows.
    harness.key(Key::Down);
    assert_eq!(
        harness.get(Role::ListBoxOption, "Option 100").node.is_selected(),
        Some(true)
    );
    harness.type_text("999");
    harness.frame();
    assert_eq!(harness.only(Role::ListBox).node.size_of_set(), Some(1));
    for _ in 0..3 {
        harness.key(Key::Backspace);
    }
    assert_eq!(harness.only(Role::ListBox).node.size_of_set(), Some(1000));
    harness.app.options.clear();
    harness.frame();
    assert_eq!(harness.only(Role::ListBox).node.size_of_set(), Some(0));
    harness.key(Key::Enter);
    assert_eq!(harness.app.value, 100);
}

#[test]
fn a_field_over_a_combobox_scrolled_out_of_view_takes_the_press() {
    #[derive(Default)]
    struct Scrolled {
        name: String,
        fruit: u8,
    }

    impl App for Scrolled {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.text_input(&mut self.name).w(200);
            ui.scroll().h(80).children(|ui| {
                ui.combobox(&mut self.fruit, &FRUITS).w(200);
                ui.column().h(200);
            });
        }
    }

    let mut harness = window(Scrolled::default());
    // The combobox scrolls up under the field.
    harness.scroll_at((50.0, 60.0), 0.0, 40.0);
    harness.click_at(harness.only(Role::TextInput).center());
    harness.type_text("Kiwi");
    assert_eq!(harness.app.name, "Kiwi");
}
