# Accessibility

English | [简体中文](zh-CN/accessibility.md)

CPUI describes its interface to assistive technology, such as a screen reader, through
[AccessKit](https://accesskit.dev): every widget reports a role, a name and its state, and
assistive technology can click, focus and set values as a user does. Most of it needs nothing
from the app. This guide covers what the widgets do alone, and the few places where the app has to
say more.

| System | Screen readers | Turned on with |
|---|---|---|
| macOS | VoiceOver | Command + F5 |
| Windows | Narrator, NVDA | Windows + Control + Enter for Narrator |
| Linux | Orca | Super + Alt + S, or the system's accessibility setting |

The description is built only while assistive technology is on. Without it, an app pays nothing
for it. On iOS and Android, which are experimental (see the [roadmap](roadmap.md)), screen reader
support has not been tested.

## 1. What a widget does alone

A widget with text is named by it: a button, a checkbox, a switch, a radio button, a tab, a menu
item, a link. Headings and text are read as what they are. The state goes with the name: checked,
selected, expanded, disabled, read-only. A disabled widget accepts no action from assistive
technology, as it accepts no click.

| Widget | Role | Name | Assistive technology can |
|---|---|---|---|
| `button`, `link`, `checkbox`, `switch`, `radio` | The same | Its text | Click, focus |
| `text_input` | Text input | The label of its `field`, or its `aria_label` | Focus, set the text |
| `slider` | Slider | Its `aria_label` | Focus, step up and down |
| `number` | Spin button | The label of its `field`, or its `aria_label` | Focus, set the value, step up and down |
| `image` | Image | Its `alt` | |
| A dialog, a sheet | Dialog | Its title | |
| A toast | Status | Its title | Is announced when it appears |

A toast is announced politely, and one with the danger tone assertively, interrupting what is
being read. What lies behind an open dialog is not shown to assistive technology.

Everything a pointer reaches is reached from the keyboard. Tab and Shift + Tab move between
widgets, and Enter or Space activates the one that has the focus. Radio buttons and toggle groups
are a single Tab stop and move with the arrow keys. Escape closes a popup, and focus returns to
what opened a dialog or a sheet when it closes. The focus ring shows only while the keyboard is
in use.

## 2. Naming what has no text

A widget with no text of its own needs a name, which only the app knows. These are the places:

```rust
use cpui::{IconName, Ui};

fn toolbar(ui: &mut Ui<'_>, volume: &mut f32, name: &mut String, name_taken: bool) {
    ui.row().gap(8).children(|ui| {
        // Only the icon shows; the text is still the name.
        ui.button("Refresh").icon(IconName::Refresh).ghost().icon_only().tooltip("Refresh");
        // The label is a separate text, so the slider is told its name.
        ui.text("Volume");
        ui.slider(volume, 0.0..=100.0).aria_label("Volume");
    });
    // A field names its control, and its help and error go with it.
    ui.field("Name").description("Shown to the others").when(name_taken, |field| {
        field.error("Already taken")
    }).children(|ui| {
        ui.text_input(name);
    });
}
```

- `aria_label(text)` names any widget without drawing anything. A control inside a `ui.field` is
  already named by it; one beside a separate text is not.
- `alt(text)` describes an image. An image that only decorates takes none.
- `aria_description(text)` adds what the name does not say, such as what a setting changes. It
  takes the place of the tooltip for assistive technology, and the error of a field takes its
  place.
- An icon-only button keeps its text as the name; give it a tooltip as well, for those who see
  only the icon. Debug builds check for it.

Names are text the user hears, so translate them with the rest of the interface; see
[Internationalization](i18n.md).

## 3. Custom widgets

A widget drawn on a canvas is, to assistive technology, nothing until it is described. Give it a
role, a name and a value:

```rust
use cpui::Ui;
use cpui::accesskit::Role;

fn disk(ui: &mut Ui<'_>, used: f64) {
    ui.canvas(120, 12)
        .aria_role(Role::Meter)
        .aria_label("Disk")
        .aria_range(used, 0.0, 1.0)
        .paint(|_| {});
}
```

- `aria_role(role)` says what it is, with a role of `cpui::accesskit::Role`. A canvas given a
  name or a value but no role is described as an image.
- `aria_value(text)` is the value as it is read: "3 of 5 stars", "Monday 4 March".
- `aria_range(value, min, max)` is a number between two limits, for sliders, meters and progress.
- The same settings are on any widget made of others, with `ui.add(widget).aria_role(…)`.

A canvas does not take the keyboard unless it says so. A widget that can be operated needs
`focusable()`, to be reached with Tab, and `keys(&[…])` for the keys it handles. Assistive
technology steps a slider by sending the Up and Down keys to it, so a custom slider handles
those while it has the focus. The [custom widgets](widgets.md) guide has a complete example.

## 4. The keyboard

- `ui.focus(&response)` moves the keyboard to a widget, as an app does to the first field of a
  form or to the field with an error; `autofocus` does it for an input when it first appears.
- `tab_stop(false)` leaves a widget out of the Tab order while a press or `ui.focus` still
  reaches it. Use it sparingly: what Tab skips must be reachable another way, such as a shortcut.
- A shortcut that needs no focus belongs in the app's key bindings; see the
  [guide](guide.md#actions-and-key-bindings).

## 5. Testing it

A test with `cpui-test` finds a widget by its role and name, which are what a screen reader
announces. A widget that cannot be found there has no name, or the wrong one, and a user of
assistive technology cannot find it either:

```rust,test_harness
use cpui::{App, IconName, Ui};
use cpui_test::{Harness, Role};

struct Toolbar {
    refreshed: bool,
}

impl App for Toolbar {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let refresh = ui.button("Refresh").icon(IconName::Refresh).icon_only().tooltip("Refresh");
        self.refreshed |= refresh.clicked();
    }
}

#[test]
fn the_icon_button_is_named() {
    let mut harness = Harness::new(Toolbar { refreshed: false });
    harness.click(Role::Button, "Refresh");
    assert!(harness.app.refreshed);
}
```

The queries are strict, so a test also shows a name that two widgets share. See
[Testing](testing.md) for the rest. Then try the app with the screen reader of the system once:
the order widgets are read in is the order they are declared in, and a test cannot say whether
it makes sense.
