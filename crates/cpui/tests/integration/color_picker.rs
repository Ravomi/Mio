//! Color pickers: the panel under the button, and choosing by pointer, hex code and preset.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Color, Key, Style, Ui};
use cpui_test::Harness;

struct Page {
    color: Color,
    changes: u32,
}

const PRESETS: [Color; 2] = [Color::hex(0xdc2626), Color::hex(0x16a34a)];

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            if ui.color_picker(&mut self.color).presets(&PRESETS).changed() {
                self.changes += 1;
            }
        });
    }
}

fn open() -> Harness<Page> {
    let color = Color::hex(0x2563eb);
    let mut harness = sized(Page { color, changes: 0 }, 400.0, 400.0);
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("#2563EB"));
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.frame();
    harness
}

fn rgb(color: Color) -> u32 {
    let byte = |c: f32| (c * 255.0).round() as u32;
    byte(color.r) << 16 | byte(color.g) << 8 | byte(color.b)
}

#[test]
fn opening_changes_nothing() {
    let mut harness = open();
    harness.frame();
    assert_eq!(
        harness.app.color,
        Color::hex(0x2563eb),
        "exactly the color it was given"
    );
    assert_eq!(harness.app.changes, 0);
}

#[test]
fn a_hex_code_typed_into_the_field_sets_the_color() {
    let mut harness = open();
    harness.click_at(harness.only(Role::TextInput).center());
    harness.key(Key::SelectAll);
    harness.type_text("#ff8800");
    harness.frame();
    assert_eq!(rgb(harness.app.color), 0xff8800);
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("#FF8800"));
    assert!(harness.app.changes > 0);
}

#[test]
fn a_press_in_the_area_sets_saturation_and_brightness() {
    let mut harness = open();
    let button = harness.only(Role::ComboBox).node.bounds().unwrap();
    // The panel is 4 under the button; its border and padding are 13. The area's top left
    // corner is white, but for the knob there.
    let corner = (
        button.x0 as f32 + 13.0 + 2.0,
        button.y1 as f32 + 4.0 + 13.0 + 2.0,
    );
    harness.click_at(corner);
    harness.frame();
    let c = harness.app.color;
    assert!(c.r > 0.95 && c.g > 0.95 && c.b > 0.95, "{c:?}");
}

#[test]
fn escape_closes_the_panel() {
    let mut harness = open();
    assert!(!harness.all(Role::TextInput).is_empty());
    harness.key(Key::Escape);
    harness.frame();
    assert!(harness.all(Role::TextInput).is_empty());
    assert_eq!(harness.app.changes, 0);
}

#[test]
fn the_area_and_the_hue_bar_are_sliders_moved_by_arrows() {
    let mut harness = open();
    harness.key(Key::Tab);
    let area = "Saturation and brightness";
    assert_eq!(harness.focused(), Some(harness.get(Role::Slider, area)));
    // #2563EB: saturation 84%, brightness 92%.
    assert_eq!(
        harness.get(Role::Slider, area).node.value(),
        Some("84%, 92%")
    );
    harness.key(Key::Right);
    harness.key(Key::Up);
    assert_eq!(
        harness.get(Role::Slider, area).node.value(),
        Some("85%, 93%")
    );
    assert!(harness.app.changes > 0);
    harness.hold_shift(true);
    harness.key(Key::Left);
    harness.hold_shift(false);
    assert_eq!(
        harness.get(Role::Slider, area).node.value(),
        Some("75%, 93%"),
        "Shift steps by ten"
    );

    harness.key(Key::Tab);
    assert_eq!(harness.focused(), Some(harness.get(Role::Slider, "Hue")));
    let hue =
        |harness: &Harness<Page>| harness.get(Role::Slider, "Hue").node.numeric_value().unwrap();
    let start = hue(&harness);
    harness.key(Key::Right);
    assert!((hue(&harness) - start - 1.0).abs() < 0.01, "one degree");
    harness.key(Key::Home);
    assert_eq!(hue(&harness), 0.0);
    // Hue 0 is red.
    let c = harness.app.color;
    assert!(c.r > c.g && c.g == c.b, "{c:?}");
    harness.key(Key::End);
    assert_eq!(hue(&harness), 360.0);
    assert_eq!(
        harness.get(Role::Slider, "Hue").node.max_numeric_value(),
        Some(360.0)
    );
}

#[test]
fn a_preset_is_a_button_chosen_with_the_keyboard() {
    let mut harness = open();
    // The area, the hue bar, the hex field, then the presets.
    for _ in 0..4 {
        harness.key(Key::Tab);
    }
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "#DC2626"))
    );
    harness.key(Key::Tab);
    assert_eq!(
        harness.focused(),
        Some(harness.get(Role::Button, "#16A34A"))
    );
    harness.key(Key::Space);
    harness.frame();
    assert_eq!(rgb(harness.app.color), 0x16a34a);
    assert_eq!(harness.only(Role::ComboBox).node.value(), Some("#16A34A"));
}

struct Translucent(Color);

impl App for Translucent {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20)).children(|ui| {
            ui.color_picker(&mut self.0).alpha();
        });
    }
}

#[test]
fn the_opacity_bar_steps_by_a_percent() {
    let color = Color::hex(0x2563eb).alpha(0.5);
    let mut harness = sized(Translucent(color), 400.0, 400.0);
    harness.click_at(harness.only(Role::ComboBox).center());
    harness.frame();
    for _ in 0..3 {
        harness.key(Key::Tab);
    }
    let opacity =
        |harness: &Harness<Translucent>| harness.get(Role::Slider, "Opacity").node.numeric_value();
    assert_eq!(opacity(&harness), Some(50.0));
    harness.key(Key::Left);
    assert!((harness.app.0.a - 0.49).abs() < 1e-4, "{}", harness.app.0.a);
    harness.key(Key::Home);
    assert_eq!(harness.app.0.a, 0.0);
    assert_eq!(opacity(&harness), Some(0.0));
}
