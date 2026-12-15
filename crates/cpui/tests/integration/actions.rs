//! Actions and keymaps: triggering, what blocks keys, and reading and writing key text.

use crate::common::sized;
use cpui::{Action, App, Key, KeyCode, Keymap, KeymapProblem, Mods, Shortcut, Ui};
use cpui_test::{Harness, Role};

cpui::actions! {
    enum Command {
        Save = "save",
        Rescan = "rescan",
        SelectAll = "select-all",
        Next = "next",
    }
}

#[derive(Default)]
struct Editor {
    text: String,
    busy: bool,
    dialog: bool,
    /// Query the action after declaring the button.
    query_after: bool,
    /// Triggered by `Ui::trigger` next frame.
    palette: Option<Command>,
    counts: [u32; 4],
    in_dialog: u32,
    save_key: Option<Shortcut>,
    passes: u32,
}

impl Editor {
    fn handle(&mut self, ui: &Ui<'_>) {
        for &command in Command::all() {
            if ui.action(command) {
                self.counts[command as usize] += 1;
            }
        }
    }

    fn count(&self, command: Command) -> u32 {
        self.counts[command as usize]
    }
}

impl App for Editor {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.passes += 1;
        ui.set_action_enabled(Command::Rescan, !self.busy);
        if let Some(command) = self.palette.take() {
            ui.trigger(command);
        }
        if !self.query_after {
            self.handle(ui);
        }
        self.save_key = ui.key_for(Command::Save);
        ui.button("保存").action(Command::Save);
        ui.button("重新扫描").action(Command::Rescan);
        ui.text_input(&mut self.text);
        if self.dialog {
            ui.open_dialog("dialog");
        }
        let mut in_dialog = 0;
        ui.dialog("dialog").title("对话框").children(|ui| {
            in_dialog += u32::from(ui.action(Command::Next));
        });
        self.in_dialog += in_dialog;
        self.dialog = ui.is_dialog_open("dialog");
        if self.query_after {
            self.handle(ui);
        }
    }
}

/// The editor with the keys bound and its second frame built.
fn editor(app: Editor) -> Harness<Editor> {
    let mut harness = sized(app, 400.0, 400.0);
    harness.ctx.set_keymap(
        Keymap::new()
            .bind("mod-s", Command::Save)
            .bind("f5", Command::Rescan)
            .bind("mod-r", Command::Rescan)
            .bind("mod-a", Command::SelectAll)
            .bind("j", Command::Next),
    );
    harness.frame();
    harness
}

/// Presses `shortcut`, then draws an idle frame.
fn press(harness: &mut Harness<Editor>, shortcut: Shortcut) {
    harness.ctx.input.shortcuts.push(shortcut);
    if let Some(key) = editing_key(shortcut) {
        harness.ctx.input.keys.push(key);
    }
    harness.frame();
    harness.frame();
}

fn click(harness: &mut Harness<Editor>, at: (f32, f32)) {
    harness.move_to(at);
    harness.click_at(at);
    harness.frame();
}

/// The editing key a host sends with a shortcut; only select all is needed.
fn editing_key(shortcut: Shortcut) -> Option<Key> {
    (shortcut == Shortcut::command('a')).then_some(Key::SelectAll)
}

#[test]
fn a_key_triggers_its_action_once() {
    for query_after in [false, true] {
        let mut harness = editor(Editor {
            query_after,
            ..Editor::default()
        });
        press(&mut harness, Shortcut::command('s'));
        assert_eq!(
            harness.app.count(Command::Save),
            1,
            "query after the button: {query_after}"
        );
        press(&mut harness, Shortcut::new(Key::F5));
        press(&mut harness, Shortcut::command('r'));
        assert_eq!(harness.app.count(Command::Rescan), 2);
        press(&mut harness, Shortcut::command('s').shift());
        assert_eq!(
            harness.app.count(Command::Save),
            1,
            "with Shift held it is a different key"
        );
    }
}

#[test]
fn a_bound_button_triggers_its_action_once() {
    for query_after in [false, true] {
        let mut harness = editor(Editor {
            query_after,
            ..Editor::default()
        });
        let at = harness.get(Role::Button, "保存").center();
        click(&mut harness, at);
        assert_eq!(
            harness.app.count(Command::Save),
            1,
            "query after the button: {query_after}"
        );
        assert_eq!(harness.app.count(Command::Rescan), 0);
    }
}

#[test]
fn a_disabled_action_ignores_keys_and_disables_its_buttons() {
    let mut harness = editor(Editor {
        busy: true,
        ..Editor::default()
    });
    press(&mut harness, Shortcut::new(Key::F5));
    let at = harness.get(Role::Button, "重新扫描").center();
    click(&mut harness, at);
    assert_eq!(harness.app.count(Command::Rescan), 0);
    harness.app.busy = false;
    harness.frame();
    press(&mut harness, Shortcut::new(Key::F5));
    let at = harness.get(Role::Button, "重新扫描").center();
    click(&mut harness, at);
    assert_eq!(harness.app.count(Command::Rescan), 2);
}

#[test]
fn a_focused_text_input_keeps_its_keys() {
    let mut harness = editor(Editor::default());
    press(&mut harness, Shortcut::new('j'));
    press(&mut harness, Shortcut::command('a'));
    assert_eq!(
        (
            harness.app.count(Command::Next),
            harness.app.count(Command::SelectAll)
        ),
        (1, 1)
    );
    let at = harness.only(Role::TextInput).center();
    click(&mut harness, at);
    press(&mut harness, Shortcut::new('j'));
    press(&mut harness, Shortcut::command('a'));
    press(&mut harness, Shortcut::command('s'));
    assert_eq!(
        (
            harness.app.count(Command::Next),
            harness.app.count(Command::SelectAll)
        ),
        (1, 1),
        "characters and select-all go to the input"
    );
    assert_eq!(
        harness.app.count(Command::Save),
        1,
        "the input does not handle ⌘S"
    );
}

#[test]
fn ui_shortcut_skips_keys_the_focused_widget_handles() {
    struct Probe {
        text: String,
        seen: u32,
    }
    impl App for Probe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            self.seen += u32::from(ui.shortcut_pressed(Shortcut::command('a')));
            ui.text_input(&mut self.text);
        }
    }
    let probe = Probe {
        text: String::new(),
        seen: 0,
    };
    let mut harness = sized(probe, 300.0, 100.0);
    harness.shortcut(Shortcut::command('a'));
    assert_eq!(harness.app.seen, 1);
    let r = harness.only(Role::TextInput).rect();
    harness.click_at((r.x + 4.0, r.y + r.h / 2.0));
    harness.shortcut(Shortcut::command('a'));
    assert_eq!(
        harness.app.seen, 1,
        "select-all goes to the input while it has focus"
    );
}

#[test]
fn a_modal_dialog_keeps_keys_from_actions_outside_it() {
    let mut harness = editor(Editor {
        dialog: true,
        ..Editor::default()
    });
    harness.frame();
    press(&mut harness, Shortcut::new('j'));
    press(&mut harness, Shortcut::command('s'));
    assert_eq!(
        (harness.app.in_dialog, harness.app.count(Command::Next)),
        (1, 0)
    );
    assert_eq!(harness.app.count(Command::Save), 0);
}

#[test]
fn trigger_reports_the_action_within_the_same_frame() {
    let mut harness = editor(Editor::default());
    let passes = harness.app.passes;
    harness.app.palette = Some(Command::Save);
    harness.frame();
    assert_eq!(harness.app.count(Command::Save), 1);
    // The passes trigger, deliver to the app, and show its change.
    assert_eq!(harness.app.passes, passes + 3);
    harness.frame();
    assert_eq!(harness.app.count(Command::Save), 1);
}

#[test]
fn key_for_gives_the_first_key_of_this_platform() {
    let harness = editor(Editor::default());
    assert_eq!(harness.app.save_key, Some(Shortcut::command('s')));
    let keymap = Keymap::new().bind("cmd-,", Command::Save).bind("ctrl-alt-s", Command::Save);
    let first = keymap.keys(Command::Save).next();
    if cfg!(target_vendor = "apple") {
        assert_eq!(first, Shortcut::parse("cmd-,"));
    } else {
        assert_eq!(
            first,
            Shortcut::parse("ctrl-alt-s"),
            "other platforms have no Command"
        );
    }
}

#[test]
fn shortcuts_parse_and_show() {
    let minus = Shortcut::parse("mod--").unwrap();
    assert_eq!(minus, Shortcut::command('-'));
    let up = Shortcut::parse("Alt-Up").unwrap();
    assert_eq!(up.key, KeyCode::Named(Key::Up));
    assert_eq!(
        up.mods,
        Mods {
            alt: true,
            ..Mods::default()
        }
    );
    assert_eq!(Shortcut::parse("esc"), Shortcut::parse("escape"));
    for bad in ["", "mod-", "f13", "super-s", "mod-shift-enterr", " "] {
        assert_eq!(Shortcut::parse(bad), None, "{bad:?}");
    }
    // Written as they are parsed, for libraries that register shortcuts with the system.
    for text in [
        "mod-shift-s",
        "mod--",
        "ctrl-alt-f2",
        "cmd-pagedown",
        "shift-escape",
        "é",
    ] {
        let shortcut = Shortcut::parse(text).unwrap();
        let written = shortcut.to_text().unwrap();
        assert_eq!(
            Shortcut::parse(&written),
            Some(shortcut),
            "{text} as {written}"
        );
    }
    assert_eq!(
        Shortcut::parse("Alt-Up").unwrap().to_text().as_deref(),
        Some("alt-up")
    );
    let upper = Shortcut {
        key: KeyCode::Char('S'),
        ..Shortcut::command('s')
    };
    assert_eq!(upper.to_text().as_deref(), Some("mod-s"));
    assert_eq!(Shortcut::new(Key::SelectAll).to_text(), None);
    assert_eq!(Shortcut::new(' ').to_text(), None);
    let shown = Shortcut::parse("mod-shift-pageup").unwrap().to_string();
    if cfg!(target_vendor = "apple") {
        assert_eq!(shown, "⇧⌘⇞");
        assert_eq!(Shortcut::parse("ctrl-alt-f2").unwrap().to_string(), "⌃⌥F2");
    } else {
        assert_eq!(shown, "Ctrl+Shift+PageUp");
        assert_eq!(
            Shortcut::parse("ctrl-alt-f2").unwrap().to_string(),
            "Ctrl+Alt+F2"
        );
    }
}

#[test]
fn keymap_text_round_trips_and_reports_problems() {
    let defaults = Keymap::new()
        .bind("mod-s", Command::Save)
        .bind("f5", Command::Rescan)
        .bind("mod-r", Command::Rescan)
        .bind("mod-,", Command::Next);
    let text = defaults.to_text::<Command>();
    assert_eq!(
        text,
        "save = mod-s\nrescan = f5, mod-r\nselect-all =\nnext = mod-,\n"
    );
    let (same, problems) = Keymap::new().with_overrides::<Command>(&text);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(same, defaults);

    let custom = "\
# 我的键位
save = mod-k
rescan =
next = mod-,, f6
select-all = mod-k
oops
open = mod-o
save = mod-s, mod-q, hyper-x
";
    let (keymap, problems) = defaults.with_overrides::<Command>(custom);
    let keys = |command| keymap.keys(command).collect::<Vec<_>>();
    assert_eq!(keys(Command::Rescan), []);
    assert_eq!(
        keys(Command::Next),
        [Shortcut::command(','), Shortcut::new(Key::F6)]
    );
    assert_eq!(keys(Command::SelectAll), [Shortcut::command('k')]);
    assert_eq!(
        keys(Command::Save),
        [Shortcut::command('s'), Shortcut::command('q')]
    );
    assert_eq!(
        problems,
        [
            KeymapProblem::Taken {
                line: 5,
                key: "mod-k".into(),
                other: "save"
            },
            KeymapProblem::Syntax { line: 6 },
            KeymapProblem::UnknownAction {
                line: 7,
                name: "open".into()
            },
            KeymapProblem::UnknownKey {
                line: 8,
                key: "hyper-x".into()
            },
        ]
    );
}

#[test]
fn a_later_binding_takes_the_key() {
    let keymap = Keymap::new().with_overrides::<Command>("save = f2\nnext = f2").0;
    assert_eq!(keymap.keys(Command::Save).count(), 0);
    assert_eq!(keymap.keys(Command::Next).count(), 1);
}

/// The change shows in the same frame as the click.
#[test]
fn state_changed_by_a_clicked_action_shows_in_the_same_frame() {
    struct Counter {
        saves: u32,
        shown: Vec<u32>,
    }
    impl App for Counter {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            // Declared before the action is handled, so another pass is needed.
            ui.text(self.saves);
            self.shown.push(self.saves);
            if ui.action(Command::Save) {
                self.saves += 1;
            }
            ui.button("Save").action(Command::Save);
        }
    }
    let counter = Counter {
        saves: 0,
        shown: Vec::new(),
    };
    let mut harness = sized(counter, 300.0, 100.0);
    let at = harness.get(Role::Button, "Save").center();
    harness.press_at(at);
    harness.app.shown.clear();
    let output = harness.release_at(at);
    assert_eq!(harness.app.saves, 1);
    assert_eq!(
        harness.app.shown.last(),
        Some(&1),
        "the last build pass shows the new value"
    );
    assert!(
        !output.repaint,
        "this frame is settled and needs no repaint"
    );
}

/// The comma separates, so the text reads back unchanged.
#[test]
fn a_minus_key_followed_by_more_keys_round_trips() {
    let defaults = Keymap::new()
        .bind("mod--", Command::Save)
        .bind("f3", Command::Save)
        .bind("-", Command::Next)
        .bind("f4", Command::Next);
    let text = defaults.to_text::<Command>();
    let (same, problems) = Keymap::new().with_overrides::<Command>(&text);
    assert!(problems.is_empty(), "{text}: {problems:?}");
    assert_eq!(same, defaults);
}

/// Reports the problem and keeps the old keys.
#[test]
fn a_line_of_unknown_keys_keeps_the_old_keys() {
    let defaults = Keymap::new().bind("mod-s", Command::Save);
    let (keymap, problems) = defaults.with_overrides::<Command>("save = hyper-x");
    assert_eq!(
        keymap.keys(Command::Save).collect::<Vec<_>>(),
        [Shortcut::command('s')]
    );
    assert!(matches!(
        problems[..],
        [KeymapProblem::UnknownKey { line: 1, .. }]
    ));
}

#[test]
fn a_byte_order_mark_is_ignored() {
    let (keymap, problems) = Keymap::new().with_overrides::<Command>("\u{feff}save = mod-k\n");
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        keymap.keys(Command::Save).collect::<Vec<_>>(),
        [Shortcut::command('k')]
    );
}
