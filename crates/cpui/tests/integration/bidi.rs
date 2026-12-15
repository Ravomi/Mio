//! Right-to-left text: alignment, hit testing and editing.

use crate::common::sized;
use cpui::{App, Key, Style, Ui};
use cpui_test::{Harness, Role};

struct Page {
    value: String,
    wrapped: bool,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(360)).children(|ui| {
            ui.text("שלום עולם").w_fill().selectable();
            ui.text_input(&mut self.value)
                .when(self.wrapped, |input| input.multiline(4).w(120));
        });
    }
}

fn page(value: &str) -> Harness<Page> {
    let app = Page {
        value: value.into(),
        wrapped: false,
    };
    sized(app, 400.0, 200.0)
}

trait PageExt {
    fn focus_input(&mut self);
    fn copied(&mut self) -> Option<String>;
    fn caret(&mut self) -> usize;
    fn drawn(&mut self) -> (f32, f32);
}

impl PageExt for Harness<Page> {
    fn focus_input(&mut self) {
        self.click_at(
            self.only(if self.app.wrapped {
                cpui::accesskit::Role::MultilineTextInput
            } else {
                cpui::accesskit::Role::TextInput
            })
            .center(),
        );
    }

    /// Copies the selection and returns the clipboard text.
    fn copied(&mut self) -> Option<String> {
        self.key(Key::Copy).clipboard
    }

    /// The caret's byte offset: a zero-width word joiner is typed there. Typing changes where
    /// the caret is drawn, so a walk starts over before each reading.
    fn caret(&mut self) -> usize {
        self.type_text("\u{2060}");
        self.app.value.find('\u{2060}').expect("typed at the caret")
    }

    /// Where the caret is drawn: the input method's caret area, read without editing.
    fn drawn(&mut self) -> (f32, f32) {
        let area = self.frame().ime_area.expect("a focused input reports its caret");
        (area.x, area.y)
    }
}

/// Presses the `setup` keys in an input holding `text`, then `key` until the caret stops moving.
/// Returns each stop's offset and where its caret is drawn.
fn walk(text: &str, wrapped: bool, setup: &[Key], key: Key) -> Vec<(usize, (f32, f32))> {
    let start = |presses: usize| {
        let mut harness = page(text);
        harness.app.wrapped = wrapped;
        harness.frame();
        harness.focus_input();
        for &key in setup {
            harness.key(key);
        }
        for _ in 0..presses {
            harness.key(key);
        }
        let drawn = harness.drawn();
        (harness.caret(), drawn)
    };
    let mut seen = vec![start(0)];
    for presses in 1..2 * text.chars().count() + 4 {
        let stop = start(presses);
        if seen.last() == Some(&stop) {
            break;
        }
        seen.push(stop);
    }
    seen
}

#[test]
fn a_right_to_left_label_starts_at_the_right() {
    let mut harness = page("");
    // Dragging left from the right edge over the first word selects the logical start.
    harness.press_at((338.0, 28.0));
    harness.move_to((280.0, 28.0));
    harness.release();
    let copied = harness.copied().unwrap_or_default();
    assert!(
        !copied.is_empty() && "שלום עולם".starts_with(&copied),
        "{copied:?}"
    );
}

#[test]
fn clicking_left_of_hebrew_in_an_input_puts_the_caret_at_its_end() {
    let mut harness = page("שלום");
    let input = harness.only(Role::TextInput).rect();
    // In a right-to-left paragraph the end is on the left.
    harness.click_at((input.x + 13.0, input.y + input.h / 2.0));
    harness.type_text("א");
    assert_eq!(harness.app.value, "שלוםא");
}

#[test]
fn horizontal_arrows_follow_the_visual_order_of_hebrew_graphemes() {
    let mut harness = page("ש\u{05b8}לום");
    let input = harness.only(Role::TextInput).rect();
    harness.click_at((input.x + input.w - 12.0, input.y + input.h / 2.0));
    harness.key(Key::Left);
    harness.type_text("א");
    assert_eq!(harness.app.value, "ש\u{05b8}אלום");
    harness.key(Key::Right);
    harness.type_text("ב");
    assert_eq!(harness.app.value, "ש\u{05b8}באלום");
}

#[test]
fn horizontal_arrows_skip_duplicate_visual_positions_in_mixed_text() {
    let mut harness = page("abc אבג def");
    harness.focus_input();
    harness.key(Key::Home);
    let mut previous = harness.frame().ime_area.unwrap().x;
    for _ in 0..8 {
        let x = harness.key(Key::Right).ime_area.unwrap().x;
        assert!(
            x > previous,
            "the caret stayed at {previous} or went backwards to {x}"
        );
        previous = x;
    }
}

#[test]
fn right_can_cross_a_soft_wrap_in_right_to_left_text() {
    let text = "א".repeat(44);
    let mut harness = page(&text);
    harness.app.wrapped = true;
    harness.frame();
    harness.focus_input();
    harness.key(Key::SelectAll);
    harness.key(Key::Left);
    harness.type_text("!");
    assert_eq!(
        harness.app.value,
        format!("{text}!"),
        "Left collapses to the RTL end across lines"
    );

    for _ in 0..50 {
        harness.key(Key::Right);
    }
    harness.type_text("^");
    assert_eq!(harness.app.value, format!("^{text}!"));
}

#[test]
fn left_can_cross_a_soft_wrap_in_a_mixed_paragraph() {
    let text = format!("a {}", "א".repeat(44));
    let mut harness = page(&text);
    harness.app.wrapped = true;
    harness.frame();
    harness.focus_input();
    harness.key(Key::SelectAll);
    harness.key(Key::Right);
    harness.type_text("!");
    assert_eq!(harness.app.value, format!("{text}!"));

    for _ in 0..60 {
        harness.key(Key::Left);
    }
    harness.type_text("^");
    assert_eq!(harness.app.value, format!("^{text}!"));
}

#[test]
fn shift_and_selection_collapse_follow_the_visual_direction() {
    let mut harness = page("ש\u{05b8}לום");
    harness.focus_input();
    harness.key(Key::Home);
    harness.hold_shift(true);
    harness.key(Key::Left);
    harness.hold_shift(false);
    assert_eq!(harness.copied().as_deref(), Some("ש\u{05b8}"));

    harness.key(Key::Left);
    harness.type_text("!");
    assert_eq!(harness.app.value, "ש\u{05b8}!לום");
}

#[test]
fn word_arrows_move_in_the_same_visual_direction_as_character_arrows() {
    let mut harness = page("שלום עולם");
    harness.focus_input();
    harness.key(Key::Home);
    harness.key(Key::WordLeft);
    harness.type_text("!");
    assert_eq!(harness.app.value, "שלום! עולם");
    harness.key(Key::WordRight);
    harness.type_text("^");
    assert_eq!(harness.app.value, "^שלום! עולם");
}

#[test]
fn typing_after_arabic_keeps_the_text_in_order() {
    let mut harness = page("");
    let _input = harness.only(Role::TextInput).rect();
    harness.click_at(harness.only(Role::TextInput).center());
    harness.type_text("مرحبا");
    harness.type_text(" 123");
    assert_eq!(harness.app.value, "مرحبا 123");
    harness.key(Key::Home);
    harness.type_text("x");
    assert_eq!(harness.app.value, "xمرحبا 123");
}

#[test]
fn arrows_reach_inside_right_to_left_runs_that_start_or_end_a_wrapped_row() {
    // Wraps after the first Hebrew word, and puts the second one alone on a row.
    let text = "abc אבגדהוזחטי def ghi jkl מנסעפצקרשת mno";
    let runs = ["אבגדהוזחטי", "מנסעפצקרשת"].map(|run| {
        let start = text.find(run).unwrap();
        start..start + run.len()
    });
    for (collapse, key, from, to) in [
        (Key::Left, Key::Right, 0, text.len()),
        (Key::Right, Key::Left, text.len(), 0),
    ] {
        let seen: Vec<usize> =
            walk(text, true, &[Key::SelectAll, collapse], key).iter().map(|s| s.0).collect();
        assert_eq!(
            (seen[0], seen[seen.len() - 1]),
            (from, to),
            "{key:?} in {seen:?}"
        );
        for run in &runs {
            for (i, _) in text[run.clone()].char_indices().skip(1) {
                let inside = run.start + i;
                assert!(seen.contains(&inside), "{key:?} skips {inside} in {seen:?}");
            }
        }
    }
}

#[test]
fn arrows_cross_paragraphs_of_both_directions_without_turning_back() {
    let text = "first line\n\nאבג דהו\nlast";
    for (collapse, key, from, to) in [
        (Key::Left, Key::Right, 0, text.len()),
        (Key::Right, Key::Left, text.len(), 0),
    ] {
        let seen = walk(text, true, &[Key::SelectAll, collapse], key);
        let offsets: Vec<usize> = seen.iter().map(|s| s.0).collect();
        assert_eq!(
            (offsets[0], offsets[offsets.len() - 1]),
            (from, to),
            "{key:?} in {offsets:?}"
        );
        let mut places: Vec<_> = seen.iter().map(|s| s.1).collect();
        places.sort_by(|a, b| a.partial_cmp(b).unwrap());
        places.dedup();
        assert_eq!(
            places.len(),
            seen.len(),
            "{key:?} turns back in {offsets:?}"
        );
        let mut visited = offsets.clone();
        visited.sort_unstable();
        visited.dedup();
        assert_eq!(
            visited.len(),
            text.chars().count() + 1,
            "{key:?} skips in {offsets:?}"
        );
    }
}

#[test]
fn arrows_stop_at_both_places_where_the_direction_changes() {
    // A right-to-left paragraph ending in Latin: after the space and before `a` are one offset
    // drawn at two places, and after `c`, the paragraph's end, shares one of them.
    let text = "אבגד abc";
    let leftward = walk(text, false, &[Key::SelectAll, Key::Right], Key::Left);
    let far_left = vec![Key::Left; leftward.len() - 1];
    let rightward = walk(text, false, &far_left, Key::Right);
    let mut offsets = Vec::new();
    for (key, seen) in [(Key::Left, &leftward), (Key::Right, &rightward)] {
        let mut places: Vec<_> = seen.iter().map(|s| s.1).collect();
        places.sort_by(|a, b| a.partial_cmp(b).unwrap());
        places.dedup();
        // Every edge of the eight characters, each once.
        assert_eq!((seen.len(), places.len()), (9, 9), "{key:?} in {seen:?}");
        offsets.extend(seen.iter().map(|s| s.0));
    }
    offsets.sort_unstable();
    offsets.dedup();
    assert_eq!(offsets.len(), text.chars().count() + 1, "{offsets:?}");
}

#[test]
fn the_far_side_of_a_direction_change_takes_typing_and_clicks() {
    let text = "אבגד abc";
    // From the right end, Left crosses the Hebrew, the space and `c`, `b` and `a`.
    let far_left = walk(text, false, &[Key::SelectAll, Key::Right], Key::Left)
        .last()
        .copied()
        .unwrap();
    assert_eq!(far_left.0, text.find('a').unwrap());
    let mut harness = page(text);
    harness.frame();
    harness.focus_input();
    harness.key(Key::SelectAll);
    harness.key(Key::Right);
    for _ in 0..8 {
        harness.key(Key::Left);
    }
    assert_eq!(harness.drawn(), far_left.1, "drawn before `a`");
    harness.type_text("x");
    assert_eq!(harness.app.value, "אבגד xabc");

    // A click there puts the caret there too, not after `c`.
    let mut harness = page(text);
    harness.frame();
    let (x, y) = far_left.1;
    harness.click_at((x + 1.0, y + 8.0));
    assert_eq!(harness.drawn(), far_left.1, "drawn where clicked");
    harness.type_text("x");
    assert_eq!(harness.app.value, "אבגד xabc");
}

#[test]
fn a_collapsed_selection_keeps_its_edge_where_directions_meet() {
    // Selecting from the end leftwards across `c`, `b` and `a` leaves the Hebrew and the space
    // selected, with the caret left of `a`. Left collapses to the selection's left edge, after
    // the space, not to where the caret was drawn outside it.
    let text = "אבגד abc";
    // Where the space ends, as after `c`: Select All and Left put the caret there.
    let edge = walk(text, false, &[Key::SelectAll, Key::Left], Key::Right)[0].1;
    let mut harness = page(text);
    harness.frame();
    harness.focus_input();
    harness.key(Key::SelectAll);
    harness.hold_shift(true);
    for _ in 0..3 {
        harness.key(Key::Left);
    }
    harness.hold_shift(false);
    assert_ne!(harness.drawn(), edge, "the caret is left of `a`");
    harness.key(Key::Left);
    assert_eq!(harness.drawn(), edge);
    harness.type_text("ה");
    assert_eq!(harness.app.value, "אבגד הabc");
}
