//! Value widgets with odd ranges and large integers, and change reporting.

use crate::common::sized;
use cpui::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
use cpui::{App, Key, Ui};
use cpui_test::Harness;

struct Numbers<N> {
    value: N,
    range: std::ops::RangeInclusive<N>,
    slider: bool,
    step: Option<N>,
    changes: u32,
}

impl<N: cpui::Num + 'static> App for Numbers<N> {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().p(10).w(300).children(|ui| {
            let changed = if self.slider {
                ui.slider(&mut self.value, self.range.clone())
                    .when_some(self.step, |slider, step| slider.step(step))
                    .changed()
            } else {
                ui.number_input(&mut self.value, self.range.clone())
                    .aria_label("Value")
                    .changed()
            };
            self.changes += u32::from(changed);
        });
    }
}

fn numbers<N: cpui::Num + 'static>(
    value: N,
    range: std::ops::RangeInclusive<N>,
    slider: bool,
) -> Harness<Numbers<N>> {
    let app = Numbers {
        value,
        range,
        slider,
        step: None,
        changes: 0,
    };
    sized(app, 320.0, 100.0)
}

#[test]
fn assistive_numeric_values_update_number_inputs() {
    fn set<N: cpui::Num + 'static>(harness: &mut Harness<Numbers<N>>, value: f64) -> bool {
        let accepted = harness.ctx.accessibility_action(ActionRequest {
            action: Action::SetValue,
            target_tree: TreeId::ROOT,
            target_node: harness.get(Role::SpinButton, "Value").id,
            data: Some(ActionData::NumericValue(value)),
        });
        harness.frame();
        accepted
    }

    let mut harness = numbers(3_i32, 0..=10, false);
    assert!(set(&mut harness, 7.0));
    assert_eq!((harness.app.value, harness.app.changes), (7, 1));
    assert!(set(&mut harness, 12.0));
    assert_eq!(harness.app.value, 10);
    assert!(!set(&mut harness, f64::NAN));
    assert_eq!(harness.app.changes, 2);

    let mut harness = numbers(0.0_f64, 0.0..=10.0, false);
    assert!(set(&mut harness, 2.75));
    assert_eq!(harness.app.value, 2.75);

    let mut harness = numbers(0_u64, 0..=u64::MAX, false);
    let big = 1_u64 << 60;
    assert!(set(&mut harness, big as f64));
    assert_eq!(harness.app.value, big);
}

#[test]
// The reversed range is the input under test.
#[allow(clippy::reversed_empty_ranges)]
fn a_reversed_range_is_used_in_order_instead_of_panicking() {
    let mut harness = numbers(5_i32, 10..=0, false);
    harness.click_at(harness.only(Role::SpinButton).center());
    for _ in 0..8 {
        harness.key(Key::Up);
    }
    assert_eq!(harness.app.value, 10, "stops at the top of the range");

    let mut harness = numbers(0.5_f64, 1.0..=0.0, true);
    harness.click_at(harness.only(Role::Slider).center());
    harness.key(Key::End);
    assert_eq!(harness.app.value, 1.0);
}

#[test]
fn nan_bounds_do_not_panic() {
    for (slider, role) in [(false, Role::SpinButton), (true, Role::Slider)] {
        let mut harness = numbers(0.5_f64, f64::NAN..=1.0, slider);
        harness.click_at(harness.only(role).center());
        harness.key(Key::Up);
        assert!(harness.app.value.is_finite());
    }
}

#[test]
fn large_integers_are_left_untouched_until_the_user_changes_them() {
    // 2^53 + 1 has no exact f64.
    let big = 9_007_199_254_740_993_u64;
    for slider in [false, true] {
        let mut harness = numbers(big, 0..=u64::MAX, slider);
        harness.frame();
        harness.frame();
        assert_eq!((harness.app.value, harness.app.changes), (big, 0));
    }
    // Stepping adds an integer, not a float.
    let mut harness = numbers(big, 0..=u64::MAX, false);
    harness.click_at(harness.only(Role::SpinButton).center());
    harness.key(Key::Up);
    assert_eq!(harness.app.value, big + 1);
    harness.app.value = u64::MAX;
    harness.key(Key::Up);
    assert_eq!(harness.app.value, u64::MAX);
}

#[test]
fn the_pointer_reaches_both_slider_endpoints() {
    let mut stepped = numbers(0_i32, 0..=10, true);
    stepped.app.step = Some(3);
    stepped.frame();
    let bounds = stepped.only(Role::Slider).node.bounds().unwrap();
    let y = ((bounds.y0 + bounds.y1) / 2.0) as f32;
    stepped.click_at(((bounds.x1 - 1.0) as f32, y));
    assert_eq!(stepped.app.value, 10);
    stepped.click_at(((bounds.x0 + 1.0) as f32, y));
    assert_eq!(stepped.app.value, 0);

    let lo = 1_u64 << 53;
    let mut big = numbers(lo, lo..=lo + 1, true);
    let bounds = big.only(Role::Slider).node.bounds().unwrap();
    let y = ((bounds.y0 + bounds.y1) / 2.0) as f32;
    big.click_at(((bounds.x1 - 1.0) as f32, y));
    assert_eq!(big.app.value, lo + 1);
    big.click_at(((bounds.x0 + 1.0) as f32, y));
    assert_eq!(big.app.value, lo);
}

#[test]
fn a_stepped_slider_snaps_to_the_nearer_endpoint_before_the_edge() {
    fn check<N: cpui::Num + PartialEq + std::fmt::Debug + 'static>(
        lo: N,
        hi: N,
        step: N,
        last_step: N,
    ) {
        let mut harness = numbers(lo, lo..=hi, true);
        harness.app.step = Some(step);
        harness.frame();
        let slider = harness.only(Role::Slider).node;
        let b = slider.bounds().unwrap();
        let y = harness.only(Role::Slider).center().1;
        let inside_track = |fraction: f64| (b.x0 + 8.0 + fraction * (b.width() - 16.0)) as f32;
        harness.click_at((inside_track(0.94), y));
        assert_eq!(harness.app.value, last_step);
        harness.click_at((inside_track(0.97), y));
        assert_eq!(harness.app.value, hi);
    }

    check(0, 10, 3, 9);
    check(0.0, 1.0, 0.3, 0.3 * 3.0);
}

#[test]
fn a_value_outside_the_range_is_kept_until_edited() {
    let mut harness = numbers(50_i32, 0..=10, false);
    harness.frame();
    assert_eq!((harness.app.value, harness.app.changes), (50, 0));
}

#[test]
fn holding_a_float_slider_still_reports_no_change() {
    let mut harness = numbers(0.0_f32, 0.0..=1.0, true);
    let slider = harness.only(Role::Slider).node;
    let b = slider.bounds().unwrap();
    let at = (
        (b.x0 + (b.x1 - b.x0) * 0.3) as f32,
        harness.only(Role::Slider).center().1,
    );
    harness.press_at(at);
    assert_eq!(harness.app.changes, 1);
    for _ in 0..5 {
        harness.frame();
    }
    assert_eq!(harness.app.changes, 1, "holding still is not a change");
}
