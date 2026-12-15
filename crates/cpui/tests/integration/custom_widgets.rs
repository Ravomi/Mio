//! What a widget made outside CPUI can do through the public API: take focus and keys, describe
//! itself to assistive technology, chain its own settings, show a tooltip that follows the
//! pointer, and measure text during layout as it is drawn. Areas drawn in `App::paint` take focus
//! and keys too.

use std::ops::Range;
use std::time::Duration;

use crate::common::window;
use cpui::accesskit::Role;
use cpui::{
    App, Element, Font, Frame, Key, Rect, Response, Sizing, Style, TextCluster, TextDirection, Ui,
    Widget,
};
use cpui_test::{Harness, Setup};

/// Stars from 0 to `max`, set with the arrow keys.
struct Stars<'v> {
    value: &'v mut u32,
    max: u32,
}

trait StarsExt {
    fn max(self, max: u32) -> Self;
}

impl StarsExt for Element<'_, '_, Stars<'_>> {
    fn max(self, max: u32) -> Self {
        self.with(|stars| stars.max = max)
    }
}

impl Widget for Stars<'_> {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        let value = *self.value;
        let mut response = ui
            .canvas(20.0 * self.max as f32, 20)
            .keys(&[Key::Left, Key::Right])
            .rounded(4)
            .aria_role(Role::Slider)
            .aria_range(f64::from(value), 0.0, f64::from(self.max))
            .aria_value(format_args!("{value} of {} stars", self.max))
            .paint(|p| {
                let color = p.theme().accent;
                p.rect(Rect::new(0.0, 0.0, 20.0 * value as f32, 20.0), color);
            });
        if ui.key_pressed_on(&response, Key::Right) {
            *self.value = (value + 1).min(self.max);
        }
        if ui.key_pressed_on(&response, Key::Left) {
            *self.value = value.saturating_sub(1);
        }
        if *self.value != value {
            response.mark_changed();
        }
        response
    }
}

#[derive(Default)]
struct Page {
    quality: u32,
    price: u32,
    /// Seen by the rest of the window through `key_pressed`.
    window_right: bool,
    chart: Rect,
    /// Seen by the area drawn in `App::paint`.
    map_right: bool,
    map_off: bool,
}

impl App for Page {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.container(Style::column().p(20).gap(12)).children(|ui| {
            let quality = Stars {
                value: &mut self.quality,
                max: 5,
            };
            ui.add(quality).aria_label("Quality");
            let price = Stars {
                value: &mut self.price,
                max: 5,
            };
            ui.add(price).max(3).aria_label("Price");
            let chart = ui.canvas(200, 40).aria_label("Chart").paint(|_| {});
            self.chart = chart.rect();
            if let Some((x, _)) = ui.pointer().filter(|_| chart.hovered()) {
                let at = ((x - chart.rect().x) / 20.0).floor();
                ui.tooltip(&chart, format_args!("Point {at}"));
            }
            let map = ui.custom_area(0, 200, 40).keys(&[Key::Right]).aria_label("Map");
            let map = map.disabled(self.map_off).response();
            self.map_right |= ui.key_pressed_on(&map, Key::Right);
            // Any pass of the frame: keys are read in its first.
            self.window_right |= ui.key_pressed(Key::Right);
        });
    }
}

#[test]
fn a_canvas_is_a_tab_stop_and_takes_its_keys() {
    let mut harness = window(Page::default());
    harness.key(Key::Tab);
    assert_eq!(harness.focused().unwrap().name(), Some("Quality"));
    harness.app.window_right = false;
    harness.key(Key::Right);
    harness.key(Key::Right);
    assert_eq!(
        (harness.app.quality, harness.app.price),
        (2, 0),
        "only the focused one"
    );
    assert!(
        !harness.app.window_right,
        "the window does not see a key the canvas takes"
    );
    harness.key(Key::Tab);
    for _ in 0..5 {
        harness.key(Key::Right);
    }
    assert_eq!(harness.app.price, 3, "the setting chained on the element");
    // Without focus there, the window has the key.
    harness.click_at((390.0, 290.0));
    assert!(harness.focused().is_none_or(|focused| focused.name() != Some("Price")));
    harness.app.window_right = false;
    harness.key(Key::Right);
    assert!(harness.app.window_right);
}

#[test]
fn a_canvas_describes_itself() {
    let harness = window(Page::default());
    let quality = harness.get(Role::Slider, "Quality").node;
    assert_eq!(
        (quality.numeric_value(), quality.max_numeric_value()),
        (Some(0.0), Some(5.0))
    );
    assert_eq!(quality.value(), Some("0 of 5 stars"));
    assert_eq!(
        harness.get(Role::Slider, "Price").node.max_numeric_value(),
        Some(3.0)
    );
    // A name alone makes it an image.
    harness.get(Role::Image, "Chart");
}

#[test]
fn a_custom_area_takes_focus_and_keys_unless_disabled() {
    let mut harness = window(Page::default());
    let map = harness.get(Role::Image, "Map").id;
    for _ in 0..3 {
        harness.key(Key::Tab);
    }
    assert_eq!(harness.focused().map(|focused| focused.id), Some(map));
    harness.app.window_right = false;
    harness.key(Key::Right);
    assert!(harness.app.map_right && !harness.app.window_right);

    let mut harness = window(Page {
        map_off: true,
        ..Page::default()
    });
    assert!(harness.get(Role::Image, "Map").node.is_disabled());
    for _ in 0..3 {
        harness.key(Key::Tab);
    }
    assert_ne!(
        harness.focused().map(|focused| focused.id),
        Some(map),
        "not a Tab stop"
    );
}

#[test]
fn a_tooltip_can_follow_the_pointer() {
    let mut harness = window(Page::default());
    let tip = |harness: &Harness<Page>| {
        let tip = harness.all(Role::Tooltip).pop()?;
        let mut texts = harness.all(Role::Label).into_iter();
        let text = texts.find(|text| tip.node.children().contains(&text.id))?;
        text.name().map(str::to_owned)
    };
    let chart = harness.app.chart;
    harness.move_to((chart.x + 45.0, chart.y + 10.0));
    assert_eq!(tip(&harness), None, "not before the delay");
    harness.advance(Duration::from_millis(300));
    assert_eq!(tip(&harness).as_deref(), Some("Point 2"));
    harness.move_to((chart.x + 125.0, chart.y + 10.0));
    assert_eq!(tip(&harness).as_deref(), Some("Point 6"));
}

const FONT: Font = Font::ui(14.0);
const TEXT: &str = "中文——text";

/// The part after "中文", whose punctuation is measured in context.
fn part() -> Range<usize> {
    "中文".len()..TEXT.len()
}

/// What an editor measures of its text.
#[derive(Debug, Default, PartialEq)]
struct Measures {
    scale: f32,
    width: f32,
    part: f32,
    caret: f32,
    index: usize,
    ascent: f32,
    spans: Vec<(f32, f32)>,
    clusters: Vec<TextCluster>,
}

/// Measures its text while laying out, and again in the frame that draws it.
#[derive(Default)]
struct Editor {
    layout: Measures,
    drawn: Measures,
}

impl App for Editor {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let fonts = ui.font_system();
        let caret = fonts.caret_x(FONT, TEXT, TextDirection::Ltr, part().start);
        let mut spans = Vec::new();
        fonts.selection_spans(FONT, TEXT, TextDirection::Ltr, part(), |a, b| {
            spans.push((a, b))
        });
        let mut clusters = Vec::new();
        fonts.clusters(FONT, TEXT, TextDirection::Ltr, |c| clusters.push(c));
        self.layout = Measures {
            scale: ui.scale_factor(),
            width: fonts.measure(FONT, TEXT),
            part: fonts.measure_in(FONT, TEXT, part()),
            caret,
            index: fonts.index_at(FONT, TEXT, TextDirection::Ltr, caret),
            ascent: fonts.metrics(FONT).ascent,
            spans,
            clusters,
        };
        ui.custom_area(0, Sizing::FILL, 40);
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, _rect: Rect) {
        let caret = frame.caret_x(FONT, TEXT, TextDirection::Ltr, part().start);
        let mut spans = Vec::new();
        frame.selection_spans(FONT, TEXT, TextDirection::Ltr, part(), |a, b| {
            spans.push((a, b))
        });
        let mut clusters = Vec::new();
        frame.clusters(FONT, TEXT, TextDirection::Ltr, |c| clusters.push(c));
        self.drawn = Measures {
            scale: frame.scale(),
            width: frame.measure(FONT, TEXT),
            part: frame.measure_in(FONT, TEXT, part()),
            caret,
            index: frame.index_at(FONT, TEXT, TextDirection::Ltr, caret),
            ascent: frame.metrics(FONT).ascent,
            spans,
            clusters,
        };
    }
}

#[test]
fn layout_measures_text_as_the_frame_draws_it_at_any_scale() {
    for scale in [1.0, 2.0] {
        let setup = Setup::new().size(300, 120).scale(scale);
        let editor = Harness::with(setup, Editor::default()).app;
        let layout = &editor.layout;
        assert_eq!(layout.scale, scale);
        assert_eq!(layout.index, part().start);
        assert!(0.0 < layout.part && layout.part < layout.width);
        assert_eq!(
            layout.clusters.last().map(|c| c.range.end),
            Some(TEXT.len())
        );
        assert_eq!(editor.layout, editor.drawn, "at scale {scale}");
    }
}
