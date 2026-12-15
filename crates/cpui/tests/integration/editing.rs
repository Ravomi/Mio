//! Input editing.

use std::ops::Range;
use std::time::Duration;

use cpui::{App, FrameOutput, Key, Rect, ScrollMetrics, Shortcut, Style, TextSelection, Theme, Ui};
use cpui_test::Harness;

use crate::common::{sized, window};

#[derive(Default)]
struct Form {
    value: String,
    multiline: bool,
    password: bool,
    read_only: bool,
    max_length: Option<usize>,
    search: bool,
    input: Rect,
    changed: u32,
    submitted: u32,
    pasted: u32,
    /// Keys taken before the input every pass.
    take: Vec<Key>,
    /// Asked of the input once, in this order.
    replace: Option<(Range<usize>, String)>,
    select: Option<Range<usize>>,
    /// Read every pass.
    selection: Option<TextSelection>,
    scroll: Option<ScrollMetrics>,
}

impl App for Form {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).w(320)).children(|ui| {
            let multiline = self.multiline;
            for &key in &self.take {
                ui.take_key(key);
            }
            let input = ui.text_input(&mut self.value);
            let input = input.when(self.password, |i| i.password());
            let input = input.when(self.read_only, |i| i.read_only());
            let input = input.when_some(self.max_length, |i, n| i.max_length(n));
            let input = input.when(self.search, |i| i.icon(cpui::IconName::Search).clearable());
            let r = input.when(multiline, |i| i.multiline(3)).response();
            self.input = r.rect();
            self.changed += u32::from(r.changed());
            self.submitted += u32::from(r.submitted());
            self.pasted += u32::from(r.pasted());
            if let Some((range, text)) = self.replace.take() {
                ui.replace_text(&r, range, &text);
            }
            if let Some(range) = self.select.take() {
                ui.select_text(&r, range);
            }
            (self.selection, self.scroll) = (ui.text_selection(&r), ui.scroll_metrics(&r));
        });
    }
}

/// Runs a form holding `value` in a 600 × 400 window.
fn form(value: &str, multiline: bool) -> Harness<Form> {
    let form = Form {
        value: value.into(),
        multiline,
        ..Form::default()
    };
    sized(form, 600.0, 400.0)
}

trait FormExt {
    fn single_click(&mut self, at: (f32, f32));
    fn focus(&mut self);
    fn keys(&mut self, keys: &[Key]) -> FrameOutput;
    fn shift_keys(&mut self, keys: &[Key]) -> FrameOutput;
}

impl FormExt for Harness<Form> {
    /// Clicks at `at` a second after anything before, so that it starts no double click.
    fn single_click(&mut self, at: (f32, f32)) {
        self.advance(Duration::from_secs(1));
        self.click_at(at);
    }

    fn focus(&mut self) {
        let r = self.app.input;
        self.single_click((r.right() - 4.0, r.y + 12.0));
    }

    fn keys(&mut self, keys: &[Key]) -> FrameOutput {
        self.ctx.input.keys.extend_from_slice(keys);
        self.frame()
    }

    fn shift_keys(&mut self, keys: &[Key]) -> FrameOutput {
        self.hold_shift(true);
        let output = self.keys(keys);
        self.hold_shift(false);
        output
    }
}

#[test]
fn select_all_then_typing_replaces_everything() {
    let mut harness = form("旧的内容", false);
    harness.focus();
    harness.keys(&[Key::SelectAll]);
    harness.type_text("新");
    assert_eq!(harness.app.value, "新");
    assert!(harness.app.changed > 0);
}

#[test]
fn keys_and_text_apply_in_the_order_they_arrived() {
    // Each step is a key or text, delivered in one frame or one per frame.
    enum Step {
        Key(Key),
        Text(&'static str),
    }
    use Step::{Key as K, Text as T};
    for (steps, expected) in [
        (&[K(Key::Backspace), T("x")][..], "Ax"),
        (&[T("x"), K(Key::Backspace)], "AB"),
        (
            &[T("x"), K(Key::Left), T("y"), K(Key::End), T("z")],
            "AByxz",
        ),
        (
            &[
                K(Key::Backspace),
                K(Key::Backspace),
                T("xy"),
                K(Key::Backspace),
            ],
            "x",
        ),
        // Space arrives both as a key and as text.
        (&[K(Key::Backspace), K(Key::Space), T(" "), T("x")], "A x"),
    ] {
        for split in [false, true] {
            let mut harness = form("AB", false);
            harness.focus();
            harness.keys(&[Key::End]);
            for step in steps {
                match step {
                    K(key) => harness.ctx.input.push_key(*key),
                    T(text) => harness.ctx.input.text.push_str(text),
                }
                if split {
                    harness.frame();
                }
            }
            harness.frame();
            assert_eq!(harness.app.value, expected, "split: {split}");
        }
    }
}

#[test]
fn input_beyond_the_passes_of_a_frame_waits_for_the_next() {
    let mut harness = form("AB", false);
    harness.focus();
    harness.keys(&[Key::End]);
    for c in ['a', 'b', 'c', 'd', 'e'] {
        harness.ctx.input.text.push(c);
        harness.ctx.input.push_key(Key::Backspace);
    }
    let out = harness.type_text("f");
    assert!(out.repaint, "the rest is drawn right away");
    assert_ne!(harness.app.value, "ABf");
    harness.frame();
    harness.frame();
    assert_eq!(harness.app.value, "ABf");
}

#[test]
fn keys_pushed_directly_come_after_the_frames_text() {
    let mut harness = form("AB", false);
    harness.focus();
    harness.keys(&[Key::End]);
    harness.ctx.input.keys.push(Key::Backspace);
    harness.type_text("x");
    assert_eq!(harness.app.value, "AB");
}

/// Three inputs; Enter in the first sends its text and empties it.
#[derive(Default)]
struct Chat {
    inputs: [String; 3],
    sent: Vec<String>,
}

impl App for Chat {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(10).w(320)).children(|ui| {
            let [first, second, third] = &mut self.inputs;
            if ui.text_input(first).autofocus().response().submitted() {
                self.sent.push(std::mem::take(first));
            }
            ui.text_input(second);
            ui.text_input(third);
        });
    }
}

#[test]
fn text_typed_after_tab_goes_to_the_next_input() {
    let mut harness = window(Chat::default());
    for (i, text) in ["a", "b", "c"].into_iter().enumerate() {
        if i > 0 {
            harness.ctx.input.push_key(Key::Tab);
        }
        harness.ctx.input.text.push_str(text);
    }
    harness.frame();
    assert_eq!(harness.app.inputs, ["a", "b", "c"]);
}

#[test]
fn text_typed_after_enter_follows_what_enter_did() {
    let mut harness = window(Chat::default());
    harness.ctx.input.text.push_str("hi");
    harness.ctx.input.push_key(Key::Enter);
    harness.type_text("x");
    assert_eq!(
        (harness.app.sent.as_slice(), harness.app.inputs[0].as_str()),
        (&["hi".to_owned()][..], "x")
    );
}

#[test]
fn shift_arrows_select_and_words_move_by_word() {
    let mut harness = form("hello big world", false);
    harness.focus();
    // Select the last word and type over it.
    harness.shift_keys(&[Key::WordLeft]);
    harness.type_text("there");
    assert_eq!(harness.app.value, "hello big there");
    // Selects the r.
    harness.keys(&[Key::Left, Key::Left]);
    harness.shift_keys(&[Key::Right]);
    harness.keys(&[Key::Backspace]);
    assert_eq!(harness.app.value, "hello big thee");
}

#[test]
fn copy_and_cut_fill_the_clipboard_and_paste_flattens_newlines() {
    let mut harness = form("剪切这几个字", false);
    harness.focus();
    harness.shift_keys(&[Key::Left, Key::Left, Key::Left]);
    let copied = harness.keys(&[Key::Copy]).clipboard;
    assert_eq!(copied.as_deref(), Some("几个字"));
    assert_eq!(
        harness.app.value, "剪切这几个字",
        "copying leaves the text unchanged"
    );
    let cut = harness.keys(&[Key::Cut]).clipboard;
    assert_eq!(cut.as_deref(), Some("几个字"));
    assert_eq!(harness.app.value, "剪切这");
    // Without a selection, Copy and Cut do nothing.
    assert_eq!(harness.keys(&[Key::Copy, Key::Cut]).clipboard, None);
    // Pasted newlines become spaces in a single-line input.
    harness.type_text("第一行\n第二行");
    assert_eq!(harness.app.value, "剪切这第一行 第二行");
}

#[test]
fn clicking_places_the_caret_and_double_click_selects_a_word() {
    let mut harness = form("alpha beta", false);
    let r = harness.app.input;
    harness.single_click((r.x + 11.0, r.y + 12.0));
    harness.type_text(">");
    assert_eq!(harness.app.value, ">alpha beta");
    let at = (r.x + 10.0 + 60.0, r.y + 12.0);
    harness.single_click(at);
    harness.advance(Duration::from_millis(100));
    harness.click_at(at);
    harness.type_text("gamma");
    assert_eq!(harness.app.value, ">alpha gamma");
}

#[test]
fn long_text_scrolls_to_keep_the_caret_visible() {
    let mut harness = form("", false);
    harness.focus();
    harness.type_text(&"很长的一行文字".repeat(10));
    harness.frame();
    let ime = harness.frame().ime_area.unwrap();
    let r = harness.app.input;
    assert!(ime.x > r.x && ime.x < r.right(), "{ime:?} {r:?}");
    harness.keys(&[Key::Home]);
    let ime = harness.frame().ime_area.unwrap();
    assert!(ime.x < r.x + 20.0, "{ime:?}");
}

#[test]
fn multiline_inputs_insert_newlines_and_move_between_lines() {
    let mut harness = form("", true);
    assert!(
        harness.app.input.h > 60.0,
        "three lines tall: {:?}",
        harness.app.input
    );
    harness.focus();
    harness.type_text("第一行");
    harness.keys(&[Key::Enter]);
    harness.type_text("第二行");
    assert_eq!(harness.app.value, "第一行\n第二行");
    // The text lands near the end of the first line.
    harness.keys(&[Key::Up]);
    harness.keys(&[Key::End]);
    harness.type_text("！");
    assert_eq!(harness.app.value, "第一行！\n第二行");
    harness.keys(&[Key::Down, Key::Home]);
    harness.type_text("→");
    assert_eq!(harness.app.value, "第一行！\n→第二行");
}

/// Lines kept from the last frame follow an edit that rewraps the paragraph above.
#[test]
fn moving_between_lines_follows_edits_that_rewrap() {
    let mut harness = form("top\nbottom", true);
    harness.focus();
    harness.type_text(&" wrapped".repeat(30));
    harness.keys(&[Key::Down; 12]);
    harness.keys(&[Key::Home]);
    harness.type_text("→");
    assert!(
        harness.app.value.ends_with("\n→bottom"),
        "{:?}",
        harness.app.value
    );
    harness.keys(&[Key::Up; 12]);
    harness.keys(&[Key::Home]);
    harness.type_text("↑");
    assert!(
        harness.app.value.starts_with("↑top wrapped"),
        "{:?}",
        harness.app.value
    );
}

#[test]
fn dragging_selects_text() {
    let mut harness = form("drag to select", false);
    let r = harness.app.input;
    let y = r.y + 12.0;
    harness.press_at((r.x + 11.0, y));
    // Dragging past the right edge selects to the end.
    harness.move_to((r.right() + 40.0, y));
    harness.release();
    harness.type_text("x");
    assert_eq!(harness.app.value, "x");
}

#[test]
fn passwords_are_masked_and_cannot_be_copied() {
    use cpui::accesskit::Role;
    let mut harness = form("密码ab", false);
    harness.app.password = true;
    harness.frame();
    let shown = |harness: &Harness<Form>| {
        harness.only(Role::PasswordInput).node.value().unwrap().to_owned()
    };
    assert_eq!(
        shown(&harness),
        "••••",
        "one dot per character, hidden from assistive technology too"
    );
    harness.focus();
    harness.type_text("c");
    assert_eq!(
        (harness.app.value.as_str(), shown(&harness).as_str()),
        ("密码abc", "•••••")
    );
    harness.keys(&[Key::SelectAll]);
    assert_eq!(harness.keys(&[Key::Copy]).clipboard, None);
    let cut = harness.keys(&[Key::Cut]).clipboard;
    assert_eq!((cut, harness.app.value.as_str()), (None, "密码abc"));
    // Arrows move by characters.
    harness.keys(&[Key::End, Key::Left, Key::Left, Key::Left, Key::Backspace]);
    assert_eq!(harness.app.value, "密abc");
    let r = harness.app.input;
    harness.single_click((r.x + 11.0, r.y + 12.0));
    harness.type_text("<");
    harness.single_click((r.right() - 4.0, r.y + 12.0));
    harness.type_text(">");
    assert_eq!(harness.app.value, "<密abc>");
    // A double click selects everything, not a word.
    harness.app.value = "one two".into();
    harness.frame();
    harness.single_click((r.x + 14.0, r.y + 12.0));
    harness.advance(Duration::from_millis(100));
    harness.click_at((r.x + 14.0, r.y + 12.0));
    harness.type_text("x");
    assert_eq!(harness.app.value, "x");
    harness.app.value = "a".repeat(200);
    harness.frame();
    assert_eq!(shown(&harness).chars().count(), 200);
    harness.keys(&[Key::End]);
    harness.type_text("b");
    assert!(harness.app.value.ends_with("ab") && harness.app.value.len() == 201);
}

/// A paste is reported once, with the text the clipboard held or without, as when it held an
/// image; a read-only input takes none.
#[test]
fn pastes_are_reported_with_or_without_text() {
    let mut harness = form("", false);
    harness.focus();
    harness.shortcut(Shortcut::command('v'));
    assert_eq!((harness.app.pasted, harness.app.changed), (1, 0));
    harness.ctx.input.shortcuts.push(Shortcut::command('v'));
    harness.type_text("粘贴");
    assert_eq!(
        (harness.app.pasted, harness.app.value.as_str()),
        (2, "粘贴")
    );
    harness.app.read_only = true;
    harness.shortcut(Shortcut::command('v'));
    assert_eq!(harness.app.pasted, 2);
}

/// Focus, selection and copy work; nothing changes the text.
#[test]
fn read_only_inputs_can_be_copied_but_not_changed() {
    use cpui::accesskit::Role;
    let mut harness = form("只读的内容", false);
    harness.app.read_only = true;
    harness.frame();
    assert!(harness.only(Role::TextInput).node.is_read_only());
    harness.focus();
    harness.type_text("新");
    harness.keys(&[Key::Backspace, Key::Delete, Key::Enter]);
    harness.keys(&[Key::SelectAll]);
    let cut = harness.keys(&[Key::Cut]).clipboard;
    assert_eq!((cut, harness.app.changed), (None, 0));
    harness.type_text("替换");
    assert_eq!(harness.app.value, "只读的内容");
    let copied = harness.keys(&[Key::Copy]).clipboard;
    assert_eq!(copied.as_deref(), Some("只读的内容"));
}

#[test]
fn only_an_editable_input_asks_for_the_input_method() {
    use cpui::accesskit::Role;
    let mut harness = form("ab", false);
    harness.focus();
    let out = harness.frame();
    assert!(
        out.ime && out.ime_area.is_some(),
        "an editable input enables the IME"
    );

    harness.app.read_only = true;
    let out = harness.frame();
    assert!(
        !out.ime && out.ime_area.is_none(),
        "a read-only input leaves the IME off"
    );
    assert_eq!(
        harness.focused(),
        Some(harness.only(Role::TextInput)),
        "it keeps focus"
    );
    let drawn = |harness: &mut Harness<Form>| {
        harness.frame();
        harness.snapshot().pixels.clone()
    };
    let before = drawn(&mut harness);
    harness.compose("nihao");
    assert_eq!(drawn(&mut harness), before, "composition does not show");
    harness.app.read_only = false;
    let editable = drawn(&mut harness);
    harness.compose("");
    assert_ne!(
        drawn(&mut harness),
        editable,
        "but does in an editable input"
    );
    harness.app.read_only = true;
    harness.keys(&[Key::SelectAll]);
    let copied = harness.keys(&[Key::Copy]).clipboard;
    assert_eq!(copied.as_deref(), Some("ab"), "it can still be copied");
}

/// The limit counts characters; replacing a selection frees room.
#[test]
fn max_length_stops_typing_and_pasting_at_the_limit() {
    let mut harness = form("中文", false);
    harness.app.max_length = Some(4);
    harness.focus();
    harness.type_text("abc");
    assert_eq!(
        harness.app.value, "中文ab",
        "room for only two more characters"
    );
    let changes = harness.app.changed;
    harness.type_text("x");
    assert_eq!(
        (harness.app.value.as_str(), harness.app.changed),
        ("中文ab", changes)
    );
    harness.shift_keys(&[Key::Left, Key::Left]);
    harness.type_text("xyz");
    assert_eq!(harness.app.value, "中文xy");
    // Already overlong text stays; it only cannot grow.
    harness.app.value = "已经超过四个字".into();
    harness.frame();
    harness.keys(&[Key::End]);
    harness.type_text("!");
    assert_eq!(harness.app.value, "已经超过四个字");
    harness.keys(&[Key::Backspace]);
    assert_eq!(harness.app.value, "已经超过四个");
}

/// Clicks land on the right character beside the icon. The clear button shows only with text,
/// empties it, reports a change and keeps focus.
#[test]
fn inputs_with_an_icon_can_be_cleared() {
    use cpui::accesskit::Role;
    let mut harness = form("alpha beta", false);
    let plain = harness.app.input;
    harness.app.search = true;
    harness.frame();
    harness.frame();
    let r = harness.app.input;
    assert!(
        r.x > plain.x + 10.0 && r.right() < plain.right() - 10.0,
        "both sides make room"
    );
    harness.single_click((r.x + 1.0, r.y + 12.0));
    harness.type_text(">");
    assert_eq!(harness.app.value, ">alpha beta");
    // Clicking the icon also focuses.
    harness.keys(&[Key::Escape]);
    harness.single_click((plain.x + 12.0, r.y + 12.0));
    harness.keys(&[Key::SelectAll]);
    harness.type_text("abc");
    assert_eq!(harness.app.value, "abc");

    let clear =
        |harness: &Harness<Form>| harness.find(Role::Button, "Clear").map(|clear| clear.center());
    let changes = harness.app.changed;
    let at = clear(&harness).expect("clear button shown when there is text");
    harness.single_click(at);
    assert_eq!(harness.app.value, "");
    assert_eq!(harness.app.changed, changes + 1);
    assert!(
        clear(&harness).is_none(),
        "clear button disappears once empty"
    );
    harness.type_text("x");
    assert_eq!(harness.app.value, "x", "focus stays in the input");
}

/// The column of the accent caret along the input's middle line, borders excluded.
fn caret_column(harness: &mut Harness<Form>) -> usize {
    harness.frame();
    let image = harness.snapshot();
    let accent = {
        let c = Theme::light().accent;
        let channel = |v: f32| (v * 255.0).round() as u32;
        (channel(c.r) << 16) | (channel(c.g) << 8) | channel(c.b)
    };
    let r = harness.app.input;
    let y = (r.y + r.h / 2.0) as usize;
    let row = &image.pixels[y * image.width as usize..][..image.width as usize];
    let (from, to) = ((r.x + 4.0) as usize, (r.right() - 4.0) as usize);
    (from..to).find(|&x| row[x] & 0x00ff_ffff == accent).expect("caret not found")
}

/// Without a position, or one off a character boundary, the caret is at the end.
#[test]
fn the_caret_follows_the_input_method_inside_the_composition() {
    let mut harness = form("ab", false);
    harness.focus();
    harness.keys(&[Key::End]);
    let plain = caret_column(&mut harness);
    harness.compose("nihao");
    let end = caret_column(&mut harness);
    assert!(
        end > plain,
        "preedit text sits at the caret, with the caret after it"
    );
    harness.ctx.input.preedit_cursor = Some((2, 2));
    let middle = caret_column(&mut harness);
    harness.ctx.input.preedit_cursor = Some((0, 0));
    let start = caret_column(&mut harness);
    assert!(start < middle && middle < end, "{start} {middle} {end}");
    assert_eq!(
        start, plain,
        "at the start of the preedit it matches the original caret"
    );
    // A segment being converted: the caret is at its end.
    harness.ctx.input.preedit_cursor = Some((0, 2));
    assert_eq!(caret_column(&mut harness), middle);
    harness.compose("你好");
    let end = caret_column(&mut harness);
    for invalid in [(1, 1), (0, 4), (9, 9), (3, 0)] {
        harness.ctx.input.preedit_cursor = Some(invalid);
        assert_eq!(caret_column(&mut harness), end, "{invalid:?}");
    }
    harness.ctx.input.preedit_cursor = Some((3, 3));
    assert!(caret_column(&mut harness) < end);
}

#[test]
fn enter_does_not_submit_a_multiline_input_that_cannot_take_a_newline() {
    for (read_only, max_length) in [(true, None), (false, Some(2))] {
        let mut harness = form("ab", true);
        (harness.app.read_only, harness.app.max_length) = (read_only, max_length);
        harness.focus();
        harness.keys(&[Key::End, Key::Enter]);
        assert_eq!(harness.app.value, "ab");
        assert_eq!(
            harness.app.submitted, 0,
            "read_only {read_only}, max_length {max_length:?}"
        );
    }
    // A single line still submits, read-only included.
    let mut harness = form("ab", false);
    harness.app.read_only = true;
    harness.focus();
    harness.keys(&[Key::Enter]);
    assert_eq!(harness.app.submitted, 1);
}

/// Sets the focused input's value the way assistive technology does.
fn set_by_assistive_technology(harness: &mut Harness<Form>, text: &str) {
    use cpui::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
    let target = (harness.all(Role::TextInput).pop())
        .or_else(|| harness.all(Role::MultilineTextInput).pop())
        .unwrap()
        .id;
    assert!(harness.ctx.accessibility_action(ActionRequest {
        action: Action::SetValue,
        target_tree: TreeId::ROOT,
        target_node: target,
        data: Some(ActionData::Value(text.into())),
    }));
    harness.frame();
}

#[test]
fn a_value_set_by_assistive_technology_obeys_the_input_limits() {
    let mut harness = form("", false);
    harness.app.max_length = Some(5);
    harness.frame();
    set_by_assistive_technology(&mut harness, "a\r\nb\ncdefg");
    assert_eq!(harness.app.value, "a b c");
    assert_eq!(harness.app.changed, 1);
    // The same value again is not a change.
    set_by_assistive_technology(&mut harness, "a b c");
    assert_eq!(harness.app.changed, 1);

    let mut harness = form("", true);
    set_by_assistive_technology(&mut harness, "a\r\nb");
    assert_eq!(harness.app.value, "a\nb");
}

#[test]
fn input_methods_compose_after_trailing_spaces_in_multiline_inputs() {
    // At the end of a paragraph, the caret moves past a typed space.
    let mut harness = form("", true);
    harness.focus();
    harness.type_text("hello");
    let ime_x = |harness: &mut Harness<Form>| harness.frame().ime_area.unwrap().x;
    let before = ime_x(&mut harness);
    harness.type_text(" ");
    assert!(ime_x(&mut harness) > before, "the caret passes the space");
    harness.compose("ni");
    harness.type_text("你");
    assert_eq!(harness.app.value, "hello 你");

    // On a line of spaces, before a newline, and among spaces where a line wraps.
    let prefix = "a".repeat(28);
    let inside = [vec![Key::Up, Key::Home], vec![Key::Right; prefix.len() + 1]].concat();
    for (value, keys, composed) in [
        ("   ".to_owned(), vec![], "   你".to_owned()),
        (
            "hello \nworld".to_owned(),
            vec![Key::Up, Key::End],
            "hello 你\nworld".to_owned(),
        ),
        (
            format!("{prefix}   next"),
            inside,
            format!("{prefix} 你  next"),
        ),
    ] {
        let mut harness = form(&value, true);
        harness.focus();
        harness.keys(&keys);
        harness.compose("ni");
        harness.type_text("你");
        assert_eq!(harness.app.value, composed);
    }
}

#[test]
fn the_caret_reaches_past_trailing_spaces_in_multiline_inputs() {
    let mut harness = form("hello ", true);
    harness.focus();
    harness.keys(&[Key::Home, Key::End]);
    harness.type_text("world");
    assert_eq!(harness.app.value, "hello world");

    let mut harness = form("hello ", true);
    let r = harness.app.input;
    harness.single_click((r.right() - 6.0, r.y + 12.0));
    harness.type_text("world");
    assert_eq!(harness.app.value, "hello world");

    // Spaces hanging past the edge where the line wraps keep the caret inside.
    let mut harness = form(&format!("{}{}", "a".repeat(28), " ".repeat(30)), true);
    harness.focus();
    harness.keys(&[Key::End]);
    let caret = harness.frame().ime_area.unwrap();
    assert!(caret.right() <= harness.app.input.right(), "{caret:?}");
}

/// Typing undoes as one step and a paste as another.
#[test]
fn undo_takes_back_typing_and_pastes() {
    let mut harness = form("", false);
    harness.focus();
    harness.type_text("he");
    harness.type_text("llo");
    harness.ctx.input.shortcuts.push(Shortcut::command('v'));
    harness.type_text(" world");
    harness.keys(&[Key::Undo]);
    assert_eq!(harness.app.value, "hello");
    harness.keys(&[Key::Undo]);
    assert_eq!(harness.app.value, "");
}

#[test]
fn the_app_reads_replaces_and_selects_text_in_steps_of_its_own() {
    let mut harness = form("", false);
    harness.focus();
    harness.type_text("Some words");
    let selection = harness.app.selection.unwrap();
    assert_eq!((selection.caret, selection.range()), (10, 10..10));
    let (caret, input) = (selection.caret_rect, harness.app.input);
    assert!(caret.x > input.x && caret.right() < input.right() && caret.y > input.y);

    // A toolbar wraps the first word and keeps it selected; typing replaces it.
    (harness.app.replace, harness.app.select) = (Some((0..4, "**Some**".into())), Some(2..6));
    harness.frame();
    assert_eq!(harness.app.value, "**Some** words");
    assert_eq!(harness.app.selection.unwrap().range(), 2..6);
    harness.type_text("Many");
    assert_eq!(harness.app.value, "**Many** words");
    for before in ["**Some** words", "Some words", ""] {
        harness.keys(&[Key::Undo]);
        assert_eq!(harness.app.value, before);
    }
}

#[test]
fn a_key_taken_before_the_input_does_not_reach_it() {
    let mut harness = form("", true);
    harness.focus();
    harness.app.take = vec![Key::Enter];
    harness.keys(&[Key::Enter]);
    assert_eq!(harness.app.value, "");
    harness.app.take.clear();
    harness.keys(&[Key::Enter]);
    assert_eq!(harness.app.value, "\n");
}

#[test]
fn a_multiline_input_scrolls_by_wheel_and_back_to_the_caret_when_it_moves() {
    let lines = (1..=20).map(|n| format!("Line {n}")).collect::<Vec<_>>().join("\n");
    let mut harness = form(&lines, true);
    let scroll = harness.app.scroll.unwrap();
    assert!(
        scroll.offset == 0.0 && scroll.max_offset() > 100.0,
        "{scroll:?}"
    );

    // The wheel scrolls the text, not the caret.
    let input = harness.app.input;
    harness.scroll_at((input.x + 20.0, input.y + 20.0), 0.0, 40.0);
    harness.frame();
    assert_eq!(harness.app.scroll.unwrap().offset, 40.0);
    assert_eq!(harness.app.selection.unwrap().caret, lines.len());

    // Moving the caret brings it into view: to the first line, then the last.
    for (at, scrolled) in [(0, false), (lines.len(), true)] {
        harness.app.select = Some(at..at);
        harness.frame();
        harness.frame();
        assert_eq!(harness.app.scroll.unwrap().offset > 0.0, scrolled);
        let caret = harness.app.selection.unwrap().caret_rect;
        assert!(
            caret.y >= input.y && caret.bottom() <= input.bottom(),
            "{caret:?}"
        );
    }

    // A wheel does not move the text of a single line sideways.
    let mut harness = form(&"A long line ".repeat(10), false);
    let input = harness.app.input;
    harness.scroll_at((input.x + 20.0, input.y + 10.0), 0.0, 40.0);
    assert_eq!(harness.app.scroll.unwrap().offset, 0.0);
}

#[test]
fn highlights_paint_behind_their_bytes_but_not_behind_a_passwords_dots() {
    struct Found {
        value: String,
        password: bool,
    }
    impl App for Found {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let matches = self.value.match_indices("tent").map(|(at, s)| at..at + s.len());
            let matches: Vec<_> = matches.collect();
            let mut input = ui.text_input(&mut self.value).w(300);
            if self.password {
                input = input.password();
            }
            for range in matches {
                input = input.highlight(range, cpui::Color::hex(0x00ff00));
            }
        }
    }

    let found = Found {
        value: "tent and tent".into(),
        password: false,
    };
    let mut harness = sized(found, 320.0, 60.0);
    // Runs of columns with the highlight in them.
    let runs = |harness: &mut Harness<Found>| {
        harness.frame();
        let image = harness.snapshot();
        let green = |x: u32| {
            (0..image.height)
                .any(|y| image.pixels[(y * image.width + x) as usize] & 0xffffff == 0x00ff00)
        };
        (0..image.width).filter(|&x| green(x) && (x == 0 || !green(x - 1))).count()
    };
    assert_eq!(runs(&mut harness), 2, "one behind each match");
    harness.app.password = true;
    assert_eq!(runs(&mut harness), 0);
}

/// A message box that grows to three rows, near the bottom of a page.
#[derive(Default)]
struct Message {
    text: String,
    scrolled: f32,
}

impl App for Message {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.scroll().fill().children(|ui| {
            ui.column().h(250).children(|_| {});
            let area = ui.textarea(&mut self.text).multiline(1).max_rows(3);
            let area = area.aria_label("信息").response();
            self.scrolled = ui.scroll_offset(&area);
        });
    }
}

#[test]
fn a_multiline_input_grows_with_its_text_up_to_its_limit() {
    let mut harness = crate::common::window(Message::default());
    let bounds = |harness: &cpui_test::Harness<Message>| {
        let node = harness.get(cpui::accesskit::Role::MultilineTextInput, "信息").node;
        node.bounds().unwrap()
    };
    let height = |harness: &cpui_test::Harness<Message>| bounds(harness).y1 - bounds(harness).y0;
    let one = height(&harness);
    harness.key(Key::Tab);
    harness.key(Key::Enter);
    let row = height(&harness) - one;
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(
        (height(&harness) - one, harness.app.scrolled),
        (2.0 * row, 0.0),
        "all shows"
    );
    harness.key(Key::Enter);
    harness.frame();
    assert_eq!(height(&harness) - one, 2.0 * row, "no taller than three");
    assert!(harness.app.scrolled > 0.0);
    assert!(
        bounds(&harness).y1 <= 300.0,
        "the page follows the caret as the box grows"
    );
    harness.app.text.clear();
    harness.frame();
    assert_eq!(height(&harness), one);
    // A composition grows it too, and the page follows that as well.
    harness.compose(&"zhongwen shurufa ".repeat(8));
    harness.frame();
    assert!(height(&harness) > one && bounds(&harness).y1 <= 300.0);
}

/// A notepad: a text area between a header and a status line, with a limit on its growing that
/// its height overrides.
#[derive(Default)]
struct Notepad {
    text: String,
    metrics: Option<ScrollMetrics>,
}

impl App for Notepad {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().fill().children(|ui| {
            ui.text("Header");
            let area = ui.textarea(&mut self.text).h_fill().max_rows(200).aria_label("正文");
            let area = area.response();
            self.metrics = ui.scroll_metrics(&area);
            ui.text("Status");
        });
    }
}

#[test]
fn a_multiline_input_takes_the_remaining_height() {
    use cpui::accesskit::Role;
    type Pad = cpui_test::Harness<Notepad>;
    let area = |harness: &Pad| harness.get(Role::MultilineTextInput, "正文").node.bounds().unwrap();
    let status = |harness: &Pad| harness.all(Role::Label).pop().unwrap().node.bounds().unwrap();
    let mut harness = crate::common::window(Notepad::default());
    let empty = area(&harness);
    assert_eq!(
        status(&harness).y1,
        300.0,
        "the status line is at the bottom of the window"
    );
    // Long text scrolls inside it and does not push the status line out.
    harness.app.text = "line\n".repeat(100);
    harness.frame();
    harness.scroll_at((empty.x0 as f32 + 20.0, empty.y0 as f32 + 20.0), 0.0, 40.0);
    harness.frame();
    assert_eq!(area(&harness).y1, empty.y1);
    assert_eq!(harness.app.metrics.unwrap().offset, 40.0);
    // A press in the space below shorter text puts the caret at its end.
    harness.app.text = "one\ntwo".to_owned();
    harness.frame();
    harness.click_at((empty.x1 as f32 - 40.0, empty.y1 as f32 - 10.0));
    harness.type_text("!");
    assert_eq!(harness.app.text, "one\ntwo!");
}

/// Code in an input whose lines are not wrapped.
#[derive(Default)]
struct Source {
    code: String,
    across: Option<ScrollMetrics>,
    down: f32,
    caret: usize,
    selected: usize,
}

impl App for Source {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let area = ui.textarea(&mut self.code).mono().no_wrap().w(200);
        let area = area.response();
        self.across = ui.scroll_metrics_x(&area);
        self.down = ui.scroll_offset(&area);
        let selection = ui.text_selection(&area);
        (self.caret, self.selected) = selection.map_or((0, 0), |s| (s.caret, s.range().len()));
    }
}

#[test]
fn unwrapped_lines_scroll_across_with_the_caret() {
    let code = "x\nlet total = first + second + third + fourth;".to_owned();
    let source = Source {
        code,
        ..Source::default()
    };
    let mut harness = crate::common::window(source);
    harness.frame();
    let offset = |harness: &cpui_test::Harness<Source>| harness.app.across.unwrap().offset;
    // Tab leaves the caret at the end, selecting nothing, and brings it into view.
    harness.key(Key::Tab);
    harness.frame();
    assert_eq!(harness.app.selected, 0);
    assert!(offset(&harness) > 0.0, "scrolled across");
    // A short line above shows from its start, not from where the caret is on it.
    harness.key(Key::Up);
    harness.frame();
    assert_eq!(offset(&harness), 0.0);
}

/// A line too long for its input, above notes that wrap.
#[derive(Default)]
struct Narrow {
    line: String,
    notes: String,
    jump: Option<f32>,
    metrics: [Option<ScrollMetrics>; 2],
}

impl App for Narrow {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let line = ui.text_input(&mut self.line).autofocus().w(200).response();
        if let Some(offset) = self.jump.take() {
            ui.set_scroll_offset(&line, offset);
        }
        let notes = ui.textarea(&mut self.notes).w(200).response();
        self.metrics = [ui.scroll_metrics(&line), ui.scroll_metrics(&notes)];
    }
}

fn narrow() -> cpui_test::Harness<Narrow> {
    let line = "a line of text that is longer than its input".to_owned();
    let app = Narrow {
        line,
        ..Narrow::default()
    };
    let mut harness = crate::common::window(app);
    harness.frame();
    harness
}

#[test]
fn autofocus_and_caret_keys_show_the_caret() {
    let mut harness = narrow();
    let offset = |harness: &cpui_test::Harness<Narrow>| harness.app.metrics[0].unwrap().offset;
    let end = offset(&harness);
    assert!(end > 0.0, "autofocus shows the end, where the caret is");
    harness.app.jump = Some(0.0);
    harness.frame();
    assert_eq!(offset(&harness), 0.0);
    // The caret is already at the end: the key still shows it.
    harness.key(Key::End);
    harness.frame();
    assert_eq!(offset(&harness), end);
}

#[test]
fn a_scrolled_line_is_drawn_by_whole_pixels() {
    let mut harness = narrow();
    let mut drawn_at = |offset: f32| {
        harness.app.jump = Some(offset);
        harness.frame();
        harness.frame();
        harness.snapshot().pixels.clone()
    };
    // Less than half a pixel apart: drawn by fractions, the characters would move unevenly.
    assert!(drawn_at(20.0) == drawn_at(20.3));
}

#[test]
fn a_composition_scrolls_and_wraps_with_the_text() {
    let mut harness = narrow();
    let metrics = |harness: &cpui_test::Harness<Narrow>, i: usize| harness.app.metrics[i].unwrap();
    let before = metrics(&harness, 0).extent;
    harness.compose("zhongwenshurufa");
    harness.frame();
    let line = metrics(&harness, 0);
    assert!(line.extent > before);
    assert_eq!(line.offset, line.extent - line.viewport, "its end shows");
    harness.compose("");
    harness.key(Key::Tab);
    let before = metrics(&harness, 1).extent;
    harness.compose("zhongwen shurufa zhongwen shurufa");
    harness.frame();
    assert!(metrics(&harness, 1).extent > before, "onto a second line");
    assert_eq!(harness.app.notes, "", "nothing is committed yet");
}

#[test]
fn a_text_inputs_scrollbar_drags_and_leaves_the_focus() {
    let code = vec!["line"; 30].join("\n");
    let end = code.len();
    let source = Source {
        code,
        ..Source::default()
    };
    let mut harness = crate::common::window(source);
    harness.key(Key::Tab);
    harness.frame();
    let at_end = harness.app.down;
    let area = harness.only(cpui::accesskit::Role::MultilineTextInput).node;
    let bounds = area.bounds().unwrap();
    // The thumb, at the bottom of the bar along the right.
    let (x, y) = (bounds.x1 as f32 - 5.0, bounds.y1 as f32 - 6.0);
    harness.move_to((x, y));
    harness.frame();
    harness.press();
    harness.move_to((x, y - 30.0));
    harness.release();
    assert!(harness.app.down < at_end, "dragged up");
    assert_eq!(
        harness.app.caret, end,
        "the press is the bar's, not the text's"
    );
    assert!(harness.frame().ime, "still focused");
}

#[test]
fn text_dropped_from_another_program_goes_in_where_it_is_dropped_as_one_undo_step() {
    let mut harness = form("ab", false);
    // Over the input, which takes the text and the focus.
    let r = harness.app.input;
    harness.move_to((r.x + 1.0, r.y + 12.0));
    harness.ctx.input.dropped_text = Some("x\ny".into());
    harness.frame();
    assert_eq!(
        harness.app.value, "x yab",
        "put at the pointer, on one line"
    );
    assert!(harness.app.changed > 0);
    assert!(harness.focused().is_some(), "the input is focused");
    harness.keys(&[Key::Undo]);
    assert_eq!(harness.app.value, "ab");

    // Away from it, nothing is taken.
    harness.move_to((r.x + 1.0, r.bottom() + 40.0));
    harness.ctx.input.dropped_text = Some("z".into());
    harness.frame();
    assert_eq!(harness.app.value, "ab");
}
