//! Calendar, date picker and time input.

use crate::common::{sized, window};

use cpui::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
use cpui::{App, Date, Key, Locale, Time, Ui};
use cpui_test::Harness;

fn date(year: i32, month: u8, day: u8) -> Option<Date> {
    Some(Date::new(year, month, day).unwrap())
}

struct Month {
    day: Option<Date>,
    min: Option<Date>,
    max: Option<Date>,
    /// Disables weekends and the 10th of March.
    closed: bool,
    changes: u32,
}

impl Month {
    fn on(day: Option<Date>) -> Month {
        Month {
            day,
            min: None,
            max: None,
            closed: false,
            changes: 0,
        }
    }
}

impl App for Month {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let calendar = ui.calendar(&mut self.day);
        let calendar = calendar.when_some(self.min, |c, min| c.min(min));
        let calendar = calendar.when_some(self.max, |c, max| c.max(max));
        let calendar = calendar.when(self.closed, |c| {
            let holiday = date(2026, 3, 10).unwrap();
            c.disabled_weekdays(&[5, 6]).disabled_dates(&[holiday])
        });
        self.changes += u32::from(calendar.changed());
    }
}

fn heading<A: App>(harness: &Harness<A>) -> String {
    let groups = harness.all(Role::Group);
    groups.last().unwrap().name().unwrap().to_owned()
}

/// Day names from the top left.
fn days<A: App>(harness: &Harness<A>) -> Vec<String> {
    (harness.all(Role::Button).iter())
        .filter_map(|button| button.name().map(str::to_owned))
        .filter(|label| label.len() == 10 && label.as_bytes()[4] == b'-')
        .collect()
}

#[test]
fn it_shows_six_weeks_around_the_selected_month() {
    let harness = window(Month::on(date(2026, 3, 9)));
    assert_eq!(heading(&harness), "March 2026");
    let days = days(&harness);
    assert_eq!(days.len(), 42);
    // March 1, 2026 is a Sunday, where English weeks start.
    assert_eq!(
        (days[0].as_str(), days[41].as_str()),
        ("2026-03-01", "2026-04-11")
    );
    let selected = harness.get(Role::Button, "2026-03-09").node;
    assert_eq!(selected.is_selected(), Some(true));
    assert_eq!(
        harness.get(Role::Button, "2026-03-10").node.is_selected(),
        Some(false)
    );
}

#[test]
fn days_outside_the_supported_years_leave_blank_cells() {
    let first = window(Month::on(date(1, 1, 1)));
    let last = window(Month::on(date(9999, 12, 31)));
    let day_bounds =
        |harness: &Harness<Month>, date| harness.get(Role::Button, date).node.bounds().unwrap();
    let first_day = day_bounds(&first, "0001-01-01");
    let last_day = day_bounds(&last, "9999-12-31");
    assert_eq!(
        first_day.x0,
        first_day.x1 - first_day.x0,
        "Monday is in the second column"
    );
    assert_eq!(
        last_day.x0,
        5.0 * (last_day.x1 - last_day.x0),
        "Friday is in the sixth column"
    );
    assert_eq!(days(&first).len(), 41);
    assert_eq!(days(&last).len(), 34);
    let _ = accesskit_consumer::Tree::new(last.ctx.accessibility(), true);
}

#[test]
fn clicking_a_day_selects_it_and_the_arrows_turn_the_month() {
    let mut harness = window(Month::on(date(2026, 3, 9)));
    harness.click(Role::Button, "2026-03-20");
    assert_eq!(
        (harness.app.day, harness.app.changes),
        (date(2026, 3, 20), 1)
    );
    harness.click(Role::Button, "2026-03-20");
    assert_eq!(
        harness.app.changes, 1,
        "clicking the same day again is not a change"
    );
    harness.click(Role::Button, "Next month");
    harness.frame();
    assert_eq!(heading(&harness), "April 2026");
    assert_eq!(
        harness.app.day,
        date(2026, 3, 20),
        "changing the month keeps the value"
    );
    harness.click(Role::Button, "Previous month");
    harness.click(Role::Button, "Previous month");
    harness.frame();
    assert_eq!(heading(&harness), "February 2026");
    // A neighboring month's day selects it and turns the month.
    harness.click(Role::Button, "2026-03-03");
    harness.frame();
    assert_eq!(harness.app.day, date(2026, 3, 3));
    assert_eq!(heading(&harness), "March 2026");
    harness.app.day = date(2027, 12, 25);
    harness.frame();
    harness.frame();
    assert_eq!(heading(&harness), "December 2027");
}

#[test]
fn the_keyboard_moves_by_days_weeks_and_months() {
    let mut harness = window(Month::on(date(2026, 3, 9)));
    harness.click(Role::Button, "2026-03-11");
    for (key, expected) in [
        (Key::Right, date(2026, 3, 12)),
        (Key::Down, date(2026, 3, 19)),
        (Key::Left, date(2026, 3, 18)),
        (Key::Up, date(2026, 3, 11)),
        // March 11 is a Wednesday.
        (Key::Home, date(2026, 3, 8)),
        (Key::End, date(2026, 3, 14)),
        (Key::PageDown, date(2026, 4, 14)),
        (Key::PageUp, date(2026, 3, 14)),
    ] {
        harness.key(key);
        assert_eq!(harness.app.day, expected, "{key:?}");
    }
    harness.app.day = date(2026, 3, 31);
    harness.frame();
    harness.key(Key::Right);
    harness.frame();
    assert_eq!(
        (harness.app.day, heading(&harness).as_str()),
        (date(2026, 4, 1), "April 2026")
    );
}

#[test]
fn days_outside_the_limits_cannot_be_chosen() {
    let mut harness = window(Month {
        min: date(2026, 3, 5),
        max: date(2026, 3, 20),
        ..Month::on(date(2026, 3, 9))
    });
    assert!(harness.get(Role::Button, "2026-03-04").node.is_disabled());
    assert!(!harness.get(Role::Button, "2026-03-05").node.is_disabled());
    harness.click(Role::Button, "2026-03-25");
    assert_eq!(
        (harness.app.day, harness.app.changes),
        (date(2026, 3, 9), 0)
    );
    harness.click(Role::Button, "2026-03-19");
    harness.key(Key::Down);
    assert_eq!(harness.app.day, date(2026, 3, 20));
    harness.key(Key::PageUp);
    assert_eq!(harness.app.day, date(2026, 3, 5));
}

#[test]
fn disabled_dates_and_weekdays_are_passed_over() {
    let mut harness = window(Month {
        closed: true,
        ..Month::on(date(2026, 3, 9))
    });
    // The 7th is a Saturday.
    assert!(harness.get(Role::Button, "2026-03-07").node.is_disabled());
    harness.click(Role::Button, "2026-03-07");
    assert_eq!(harness.app.changes, 0);
    harness.click(Role::Button, "2026-03-06");
    harness.key(Key::Right);
    harness.key(Key::Right);
    assert_eq!(harness.app.day, date(2026, 3, 11));
    harness.key(Key::Left);
    harness.key(Key::Left);
    assert_eq!(harness.app.day, date(2026, 3, 6));
}

#[test]
fn the_locale_names_the_months_and_starts_the_week() {
    let mut harness = window(Month::on(date(2026, 3, 9)));
    harness.ctx.set_locale(Locale::zh_cn());
    harness.frame();
    assert_eq!(heading(&harness), "2026年3月");
    // Chinese weeks start on Monday, so Sunday March 1 ends the first row.
    let days = days(&harness);
    assert_eq!(
        (days[0].as_str(), days[6].as_str()),
        ("2026-02-23", "2026-03-01")
    );
    harness.get(Role::Button, "上个月");
}

struct Picker {
    day: Option<Date>,
    changes: u32,
}

impl App for Picker {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.button("Other");
        let picker = ui.date_picker(&mut self.day);
        self.changes += u32::from(picker.changed());
    }
}

fn open(harness: &mut Harness<Picker>) {
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.frame();
}

#[test]
fn the_picker_shows_the_date_and_closes_on_a_choice() {
    let mut harness = window(Picker {
        day: None,
        changes: 0,
    });
    let node = harness.only(Role::ComboBox).node;
    assert_eq!(
        (node.value(), node.placeholder()),
        (None, Some("Pick a date"))
    );
    harness.app.day = date(2026, 3, 9);
    harness.frame();
    assert_eq!(
        harness.only(Role::ComboBox).node.value(),
        Some("2026-03-09")
    );
    assert!(days(&harness).is_empty());
    open(&mut harness);
    assert_eq!(harness.only(Role::ComboBox).node.is_expanded(), Some(true));
    assert_eq!(days(&harness).len(), 42);
    harness.click(Role::Button, "2026-03-17");
    harness.frame();
    assert_eq!(
        (harness.app.day, harness.app.changes),
        (date(2026, 3, 17), 1)
    );
    assert!(days(&harness).is_empty(), "closes after a pick");
    assert_eq!(
        harness.only(Role::ComboBox).node.value(),
        Some("2026-03-17")
    );
}

#[test]
fn the_picker_works_from_the_keyboard() {
    // Tall enough for the calendar to open below the button.
    let picker = Picker {
        day: date(2026, 3, 9),
        changes: 0,
    };
    let mut harness = sized(picker, 400.0, 600.0);
    open(&mut harness);
    harness.click(Role::Button, "2026-03-10");
    harness.frame();
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(days(&harness).len(), 42);
    assert_eq!(harness.app.day, date(2026, 3, 10));
    harness.key(Key::Down);
    harness.key(Key::Right);
    assert_eq!(harness.app.day, date(2026, 3, 18));
    assert_eq!(days(&harness).len(), 42, "arrow keys do not close it");
    harness.key(Key::Enter);
    harness.frame();
    assert!(days(&harness).is_empty());
    assert_eq!(harness.app.day, date(2026, 3, 18));
    harness.key(Key::Enter);
    harness.frame();
    harness.key(Key::Escape);
    harness.frame();
    assert!(days(&harness).is_empty());
    open(&mut harness);
    harness.click(Role::Button, "Other");
    harness.frame();
    assert!(days(&harness).is_empty());
    assert_eq!(harness.app.day, date(2026, 3, 18));
}

fn range(first: u8, last: u8) -> Option<(Date, Date)> {
    Some((date(2026, 3, first).unwrap(), date(2026, 3, last).unwrap()))
}

struct Span {
    range: Option<(Date, Date)>,
    picker: bool,
    changes: u32,
}

impl Span {
    fn on(range: Option<(Date, Date)>) -> Span {
        Span {
            range,
            picker: false,
            changes: 0,
        }
    }
}

impl App for Span {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let changed = match self.picker {
            true => ui.date_range_picker(&mut self.range).changed(),
            false => ui.calendar_range(&mut self.range).changed(),
        };
        self.changes += u32::from(changed);
    }
}

/// The days drawn as chosen, as days of March.
fn chosen<A: App>(harness: &Harness<A>) -> Vec<String> {
    (harness.all(Role::Button).iter())
        .filter(|button| button.node.is_selected() == Some(true))
        .filter_map(|button| button.name().map(|label| label[8..].to_owned()))
        .collect()
}

#[test]
fn two_clicks_choose_a_range_in_either_order() {
    let mut harness = window(Span::on(range(9, 11)));
    assert_eq!(chosen(&harness), ["09", "10", "11"]);
    harness.click(Role::Button, "2026-03-20");
    harness.frame();
    assert_eq!(
        (harness.app.range, harness.app.changes),
        (range(9, 11), 0),
        "the value waits for the second day"
    );
    assert_eq!(
        chosen(&harness),
        ["20"],
        "the range begun replaces the one shown"
    );
    // The earlier day second: the ends are put in order.
    harness.click(Role::Button, "2026-03-17");
    harness.frame();
    assert_eq!((harness.app.range, harness.app.changes), (range(17, 20), 1));
    assert_eq!(chosen(&harness), ["17", "18", "19", "20"]);
    // The same day twice is that day alone.
    harness.click(Role::Button, "2026-03-05");
    harness.click(Role::Button, "2026-03-05");
    harness.frame();
    assert_eq!((harness.app.range, harness.app.changes), (range(5, 5), 2));
}

#[test]
fn a_range_begun_follows_the_pointer_and_escape_gives_it_up() {
    let mut harness = window(Span::on(range(2, 2)));
    harness.click(Role::Button, "2026-03-10");
    let at = harness.get(Role::Button, "2026-03-13").center();
    harness.move_to(at);
    harness.frame();
    assert_eq!(chosen(&harness), ["10", "11", "12", "13"]);
    assert_eq!(harness.app.range, range(2, 2));
    harness.key(Key::Escape);
    harness.frame();
    assert_eq!(chosen(&harness), ["02"], "the value is shown again");
    assert_eq!((harness.app.range, harness.app.changes), (range(2, 2), 0));
}

#[test]
fn a_range_is_chosen_from_the_keyboard() {
    let mut harness = window(Span::on(range(9, 11)));
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    harness.key(Key::Tab);
    // From the last day of the range.
    harness.key(Key::Right);
    harness.key(Key::Space);
    assert_eq!(harness.app.range, range(9, 11));
    harness.key(Key::Down);
    harness.frame();
    assert_eq!(
        chosen(&harness).len(),
        8,
        "the range reaches to the keyboard's day"
    );
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!((harness.app.range, harness.app.changes), (range(12, 19), 1));
}

#[test]
fn a_range_stays_inside_the_limits() {
    struct Limited(Option<(Date, Date)>);
    impl App for Limited {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let (min, max) = range(5, 20).unwrap();
            ui.calendar_range(&mut self.0).min(min).max(max);
        }
    }
    let mut harness = window(Limited(range(10, 10)));
    assert!(harness.get(Role::Button, "2026-03-04").node.is_disabled());
    harness.click(Role::Button, "2026-03-04");
    harness.click(Role::Button, "2026-03-06");
    harness.click(Role::Button, "2026-03-25");
    assert_eq!(
        harness.app.0,
        range(10, 10),
        "a day outside the limits is not an end"
    );
    harness.click(Role::Button, "2026-03-20");
    assert_eq!(harness.app.0, range(6, 20));
}

#[test]
fn the_range_picker_closes_when_both_ends_are_chosen() {
    let app = Span {
        picker: true,
        ..Span::on(None)
    };
    let mut harness = sized(app, 400.0, 600.0);
    let node = harness.only(Role::ComboBox).node;
    assert_eq!(
        (node.value(), node.placeholder()),
        (None, Some("Pick a date range"))
    );
    let open = |harness: &mut Harness<Span>| {
        harness.click_at(harness.only(Role::ComboBox).center());
        harness.frame();
    };
    harness.app.range = range(9, 11);
    harness.frame();
    open(&mut harness);
    harness.click(Role::Button, "2026-03-17");
    harness.frame();
    assert_eq!(days(&harness).len(), 42, "one end does not close it");
    // Closed halfway, the value is as it was, and the next opening starts again.
    harness.key(Key::Escape);
    harness.frame();
    assert!(days(&harness).is_empty());
    assert_eq!((harness.app.range, harness.app.changes), (range(9, 11), 0));
    open(&mut harness);
    assert_eq!(chosen(&harness), ["09", "10", "11"]);
    harness.click(Role::Button, "2026-03-17");
    harness.click(Role::Button, "2026-03-19");
    harness.frame();
    assert!(days(&harness).is_empty());
    assert_eq!((harness.app.range, harness.app.changes), (range(17, 19), 1));
    let value = harness.only(Role::ComboBox).node;
    assert_eq!(value.value(), Some("2026-03-17 – 2026-03-19"));
}

#[test]
fn dragging_from_one_day_to_another_chooses_the_range() {
    let mut harness = window(Span::on(range(2, 2)));
    let at = |harness: &Harness<Span>, day| harness.get(Role::Button, day).center();
    harness.press_at(at(&harness, "2026-03-10"));
    harness.move_to(at(&harness, "2026-03-12"));
    assert_eq!(
        chosen(&harness),
        ["10", "11", "12"],
        "the range follows the drag"
    );
    // Off the days, the range stays where it reached.
    harness.move_to((1.0, 1.0));
    assert_eq!(chosen(&harness), ["10", "11", "12"]);
    harness.move_to(at(&harness, "2026-03-13"));
    harness.release();
    harness.frame();
    assert_eq!((harness.app.range, harness.app.changes), (range(10, 13), 1));
}

/// A time between 9 and 18, in a field.
#[derive(Default)]
struct Opening {
    time: Option<Time>,
    lost: u32,
}

impl App for Opening {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.field("开门").children(|ui| {
            let time = ui.time_input(&mut self.time).step(15);
            let time = time.min(Time::new(9, 0).unwrap());
            let time = time.max(Time::new(18, 0).unwrap()).response();
            self.lost += u32::from(time.lost_focus());
        });
    }
}

fn typed<A: App>(harness: &mut Harness<A>, text: &str) {
    for c in text.chars() {
        harness.type_text(c.encode_utf8(&mut [0; 4]));
    }
}

#[test]
fn a_time_is_typed_or_stepped_in_its_segments() {
    let mut harness = window(Opening::default());
    harness.ctx.set_locale(Locale::zh_cn());
    harness.frame();
    // The field's label names the whole, and each segment has its own name.
    harness.get(Role::Group, "开门");
    harness.key(Key::Tab);
    // A digit that no other can follow moves on; an input method's full width counts too.
    typed(&mut harness, "９");
    assert_eq!(harness.app.time, None, "the minute is still to come");
    typed(&mut harness, "30");
    assert_eq!(harness.app.time, Time::new(9, 30));
    harness.key(Key::Up);
    assert_eq!(harness.app.time, Time::new(9, 45));
    harness.key(Key::Left);
    typed(&mut harness, "20");
    assert_eq!(harness.app.time, Time::new(18, 0), "kept within the limits");
    assert_eq!(
        harness.app.lost, 0,
        "moving between segments stays in the field"
    );
    harness.key(Key::Backspace);
    assert_eq!(harness.app.time, None);
    // Without the keyboard, the buttons step the segment last focused, the minute here.
    harness.click(Role::Button, Locale::zh_cn().decrease);
    harness.frame();
    assert_eq!(harness.app.time, Time::new(18, 0), "45, kept within");
}

#[test]
fn a_locale_that_counts_to_12_adds_the_morning_or_afternoon() {
    // Written after the time in English, and before it in Traditional Chinese.
    for (locale, keys) in [(Locale::en(), "930p"), (Locale::zh_tw(), "下930")] {
        let mut harness = window(Opening::default());
        harness.ctx.set_locale(locale);
        harness.frame();
        harness.key(Key::Tab);
        for (n, c) in keys.chars().enumerate() {
            typed(&mut harness, c.encode_utf8(&mut [0; 4]));
            if n == 0 && locale.day_period_first {
                harness.key(Key::Right);
            }
        }
        // 21:30, kept to the latest.
        assert_eq!(harness.app.time, Time::new(18, 0), "{keys}");
        let period = harness.get(Role::SpinButton, locale.day_period).node;
        assert_eq!(period.value(), Some(locale.pm), "{keys}");
        // Assistive technology sets the hour as the segment reads: of the afternoon here.
        let request = ActionRequest {
            action: Action::SetValue,
            target_tree: TreeId::ROOT,
            target_node: harness.get(Role::SpinButton, locale.hour).id,
            data: Some(ActionData::Value("3".into())),
        };
        assert!(harness.ctx.accessibility_action(request));
        harness.frame();
        harness.frame();
        assert_eq!(harness.app.time, Time::new(15, 30), "{keys}");
    }
}
