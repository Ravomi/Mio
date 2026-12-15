# Testing

English | [简体中文](zh-CN/testing.md)

The optional `cpui-test` crate tests an interface without opening a window. A test runs the app
in a harness, finds widgets by role and name, as assistive technology does, acts on them with the
pointer and the keyboard, as a user does, and compares what was drawn with a reference image. It
needs no display, so the same tests run on a developer's machine and in CI.

| Part | What it does |
|---|---|
| Finding widgets | `get` fails unless exactly one widget has the role and name; `find`, `only` and `all` cover the other cases |
| Pointer | `click`, `double_click`, `secondary_click` and `hover` by name; presses, drags and scrolls by point |
| Keyboard | `key`, `shortcut`, `type_text` and `compose`, delivered as a window delivers them |
| Time | A clock of the harness's own: `advance` lets time pass, `settle` runs what moves to its end |
| Reference images | `assert_snapshot` compares every pixel with a PNG file kept beside the tests |

## 1. Setup

```toml
[dev-dependencies]
cpui-test = "0.3.0"
```

Tests go where Rust tests go, in the files of `tests/` or in a `#[cfg(test)]` module:

```rust,test_harness
use cpui::{App, Ui};
use cpui_test::{Harness, Role};

struct Counter(u32);

impl App for Counter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("Add one").clicked() {
            self.0 += 1;
        }
        ui.text(format!("Count {}", self.0));
    }
}

#[test]
fn the_button_counts() {
    let mut harness = Harness::new(Counter(0));
    harness.click(Role::Button, "Add one");
    assert_eq!(harness.app.0, 1);
    assert!(harness.find(Role::Label, "Count 1").is_some());
}
```

`Harness::new` runs the app in a window of 800 × 600 logical pixels at scale 1, in the light
theme, with the first frame drawn. `Harness::with` takes a `Setup` for another size, scale, theme
or fonts, as in `Harness::with(Setup::new().size(360, 640).scale(2.0), app)`, and
`harness.resize` changes the size later, as a user dragging the window's edge does.

`harness.app` is the app, to read what the interface did to it. `harness.ctx` is the interface's
`Context`, for what the harness has no method for.

A test runs the same on every machine, on every run. Text is drawn with fonts built into the test
program, without the subpixel rendering a system may be set to; time passes only when the test
says so; transitions are off, so a change shows in the frame it is made.

## 2. Finding widgets

A widget is found by its role and its name, which is what a screen reader announces: a test that
finds a widget also shows that assistive technology can reach it.

| Widget | Role | Name |
|---|---|---|
| `ui.button` | `Button` | Its text |
| `ui.checkbox`, `ui.switch` | `CheckBox`, `Switch` | Its text |
| `ui.text_input` | `TextInput` | The label of its `ui.field`, or its `aria_label` |
| `ui.slider` | `Slider` | Its `aria_label` |
| `ui.text` | `Label` | Its words |
| `ui.heading` | `Heading` | Its words |

| Query | Returns |
|---|---|
| `get(role, name)` | The widget; fails when there is none, or more than one |
| `find(role, name)` | `None` when there is none; fails when there is more than one |
| `only(role)` | The one widget of the role, whatever its name |
| `all(role)` | Every widget of the role, in the order they are declared |
| `focused()` | The widget that has the keyboard |

The queries are strict on purpose. A test that acts on the first of several buttons by chance
keeps passing after the interface changes under it, so `get` fails instead and names the widgets
of that role that are there. Tell several apart with `all`. A name has to match in full.

What assistive technology is not shown is not found either: what lies behind an open dialog, for
one.

Each query returns an `Element`: `name()`, `rect()` and `center()` in logical pixels, and in
`node` everything else the widget reports, such as `value()`, `toggled()`, `is_disabled()`,
`is_expanded()` and `numeric_value()`. It is a copy taken when it was found, so find the widget
again after acting on it:

```rust,test_harness
use cpui::accesskit::Toggled;
use cpui::{App, Ui};
use cpui_test::{Harness, Role};

struct Settings {
    wifi: bool,
    name: String,
}

impl App for Settings {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.switch(&mut self.wifi, "Wi-Fi");
        ui.field("Name").children(|ui| {
            ui.text_input(&mut self.name);
        });
    }
}

#[test]
fn settings_tell_their_state() {
    let app = Settings { wifi: false, name: "Ada".into() };
    let mut harness = Harness::new(app);
    harness.click(Role::Switch, "Wi-Fi");

    let wifi = harness.get(Role::Switch, "Wi-Fi");
    assert_eq!(wifi.node.toggled(), Some(Toggled::True));
    assert_eq!(harness.get(Role::TextInput, "Name").node.value(), Some("Ada"));
    assert!(harness.find(Role::Dialog, "Sign in").is_none());
}
```

## 3. The pointer and the keyboard

`click(role, name)` finds the widget as `get` does, moves the pointer to its middle, presses in one
frame and lets go in the next. The click goes through the interface as a user's does: what
covers the middle of the widget takes it, and a disabled widget does nothing with it. A widget
whose middle is outside the window cannot be clicked: scroll it into view first.

`double_click`, `secondary_click` and `hover` find the widget the same way. For anything else
there are points in logical pixels, which an element's `center()` and `rect()` give:

| Method | What the pointer does |
|---|---|
| `click_at`, `secondary_click_at`, `middle_click_at` | Clicks with that button |
| `drag_at(from, to)` | Presses, moves and lets go |
| `press_at`, `move_to`, `release_at` | The steps of a drag, to look at the interface between them |
| `press`, `release` | The same where the pointer is |
| `scroll_at(at, dx, dy)` | Turns the wheel over a point |
| `leave` | Leaves the window |

`key` presses a key, `shortcut` a key with modifier keys held, and `type_text` enters text into
the widget that has the keyboard. `Shortcut::command` is Command on macOS and Control elsewhere,
so one test serves every system. `hold_shift` and `hold_command` hold a modifier key down through
the clicks and keys that follow, until they let it go:

```rust,test_harness
use std::collections::BTreeSet;

use cpui::{App, TableColumn, Ui};
use cpui_test::{Harness, Role};

struct Files(BTreeSet<usize>);

impl App for Files {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [TableColumn::new("Name")];
        ui.table(&columns, 4).selection(&mut self.0).show(|row, i| {
            row.text(format!("File {i}"));
        });
    }
}

#[test]
fn shift_selects_the_rows_between() {
    let mut harness = Harness::new(Files(BTreeSet::new()));
    let rows = harness.all(Role::Row);
    harness.click_at(rows[0].center());
    harness.hold_shift(true);
    harness.click_at(rows[2].center());
    harness.hold_shift(false);
    assert_eq!(harness.app.0, BTreeSet::from([0, 1, 2]));
}
```

`compose` shows the text an input method is composing, before a candidate is chosen, and
`type_text` commits it.

Each of these is one thing a user does, in a frame of its own. What a window reports that has no
method is set in `harness.ctx.input`, followed by `harness.frame()`: a finger on a touch screen,
files dropped on the window, or several keys that arrive in one frame.

Every action returns the `FrameOutput` of its last frame: what the interface asked of the
window, such as the pointer shape, a new title, or text for the clipboard. There is no clipboard
in a test. What a copy takes is in the output, and what a paste brings is put in
`harness.ctx.input.text` before its shortcut:

```rust,test_harness
use cpui::{App, Key, Shortcut, Ui};
use cpui_test::{Harness, Role};

struct Form(String);

impl App for Form {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.field("Name").children(|ui| {
            ui.text_input(&mut self.0);
        });
    }
}

#[test]
fn the_name_is_typed_and_cut() {
    let mut harness = Harness::new(Form(String::new()));
    harness.click(Role::TextInput, "Name");
    harness.type_text("Adaa");
    harness.key(Key::Backspace);
    assert_eq!(harness.app.0, "Ada");

    harness.shortcut(Shortcut::command('a'));
    let output = harness.shortcut(Shortcut::command('x'));
    assert_eq!(output.clipboard.as_deref(), Some("Ada"));
    assert_eq!(harness.app.0, "");
}
```

## 4. Frames and time

An action draws the frames its input takes, one for a key and two for a click. A frame rebuilds
the interface until it is stable, so what an action leads to is there when it returns. After
changing `harness.app` from the test, draw one with `harness.frame()`. `harness.output()` is what
the last frame asked of the window, the first one included, which is drawn when the harness is
created.

Time belongs to the harness. Its clock starts when the harness is created and stands still until
the test moves it:

| Method | What passes |
|---|---|
| `advance(time)` | That much time, with the frames a window would draw in it: one each refresh while something moves, one whenever a time the interface waits for comes |
| `settle()` | As long as the interface asks for the next frame: until a transition has run or a scroll has come to rest |

So a tooltip shows once the pointer has rested for its delay, and a toast leaves when its time is
up, however fast the machine is. Two clicks in one place with no time between them are a double
click, as they are from a user: let time pass between them for two single clicks.

Transitions are off unless `Setup::new().motion(true)` keeps them, to test how something moves.
With them on, what an action starts is not there when it returns, since no time has passed: a
popover that fades in shows once `advance` or `settle` has run. `settle` fails when the interface
still asks for frames after 10 seconds, as it does with a spinner on screen, which moves without
end. Use `advance` there.

```rust,test_harness
use std::time::Duration;

use cpui::{App, Ui};
use cpui_test::{Harness, Role};

struct Toolbar;

impl App for Toolbar {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.button("Save").tooltip("Writes the file");
    }
}

#[test]
fn the_tooltip_shows_after_a_moment() {
    let mut harness = Harness::new(Toolbar);
    harness.hover(Role::Button, "Save");
    assert!(harness.find(Role::Label, "Writes the file").is_none());

    harness.advance(Duration::from_secs(1));
    assert!(harness.find(Role::Label, "Writes the file").is_some());
}
```

## 5. Reference images

`harness.assert_snapshot("settings")` compares what the last frame drew with a PNG file in the
package under test:

```text
tests/snapshots/macos/settings.png
tests/snapshots/windows/settings.png
tests/snapshots/linux/settings.png
```

Every pixel has to be the same. Each system has its own images, as CPUI draws text the way each
system does, in size and in how glyphs are fitted to pixels. On one system the images are the
same on every machine and every processor, so those recorded on a developer's machine hold in
CI: the fonts come with the harness, its clock is its own, and drawing gives the same pixels
whatever the processor.

```rust,no_run
use cpui::{App, Ui};
use cpui_test::{Harness, Role, Setup};

struct Settings(bool);

impl App for Settings {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.switch(&mut self.0, "Wi-Fi");
    }
}

let mut harness = Harness::with(Setup::new().size(240, 80), Settings(false));
harness.assert_snapshot("settings");
harness.click(Role::Switch, "Wi-Fi");
harness.assert_snapshot("settings-wifi-on");
```

To record what is drawn as the reference, for a new test or a change that is meant, run the
tests with `CPUI_UPDATE_SNAPSHOTS=1`:

```bash
CPUI_UPDATE_SNAPSHOTS=1 cargo test
```

Look at the images before committing them with the tests: a recorded image is what the test
holds the interface to from then on.

A comparison that fails, or finds no reference, leaves two files beside the reference:
`settings.new.png`, what was drawn, and `settings.diff.png`, which marks the pixels that differ
in red. They are removed when the test passes again. Keep them out of version control:

```text
*.new.png
*.diff.png
```

The fonts of the harness, Inter and Geist Mono, cover Latin, Greek and Cyrillic. Characters they
lack are drawn with a font of the machine and then differ from one machine to another: for
another script, give the harness the app's own font with `Setup::fonts`, starting from
`cpui_test::fonts()`.

## 6. Without the harness

The harness is made of two types of `cpui` that are public themselves: `Context`, the state of
the interface, and `Offscreen`, the target it draws into. A test that needs what the harness does
not offer, such as a transparent target, drives them directly, as the
[guide](guide.md#11-testing) shows.

What an interface asks of its window is returned and not carried out. A file dialog is answered
by putting the chosen paths in `harness.ctx.input.file_dialog`, and a window the app opens is not
run: to test what it shows, tell the interface that it is that window with
`harness.ctx.set_windows(window, &[Window::MAIN, window])` and draw a frame. Only the interface's
time is the harness's: an app that reads the system's clock gets the system's time.
