# cpui-test

Tests for [CPUI](https://github.com/DEEIX-AI/cpui) interfaces. A harness runs an app without a
window: a test finds widgets by role and name, as assistive technology does, acts on them with the
pointer and the keyboard, as a user does, and compares what was drawn with a reference image.

```toml
[dev-dependencies]
cpui-test = "0.3.0"
```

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

| | |
|---|---|
| Finding widgets | `get` fails unless exactly one widget has the role and name; `find`, `only` and `all` for the other cases |
| Pointer | `click`, `double_click`, `secondary_click` and `hover` by name; presses, drags and scrolls by point |
| Keyboard | `key`, `shortcut`, `type_text` and `compose`, delivered as a window delivers them |
| Time | A clock of the harness's own: `advance` lets time pass, `settle` runs what moves to its end |
| Reference images | `assert_snapshot` compares every pixel with a PNG kept beside the tests; `CPUI_UPDATE_SNAPSHOTS=1` records it |

A test runs the same on every machine: text is drawn with fonts built into the test program,
transitions are off unless asked for, and time passes only when the test says so. The
[testing guide](https://github.com/DEEIX-AI/cpui/blob/main/docs/testing.md) covers each part.

Licensed under Apache-2.0. The fonts tests draw with, Inter and Geist Mono, are under the SIL Open
Font License 1.1; their license texts are in `fonts/`. The license does not cover the CPUI name or
logo; see [TRADEMARKS.md](https://github.com/DEEIX-AI/cpui/blob/main/TRADEMARKS.md).
