//! Themes: choice by appearance, changes during a build, interaction in custom widgets and
//! transitions with their own motion.

use std::time::Duration;

use cpui::{App, Appearance, Color, Context, Motion, Rect, TextScale, Theme, Ui};
use cpui_test::{Harness, Setup};

/// Runs `app` in a 300 × 200 window with the light theme.
fn light<A: App>(app: A) -> Harness<A> {
    themed(Theme::light(), app)
}

/// Runs `app` in a 300 × 200 window with `theme` as it is, its transitions kept.
fn themed<A: App>(theme: Theme, app: A) -> Harness<A> {
    Harness::with(Setup::new().size(300, 200).theme(theme).motion(true), app)
}

/// The two themes without motion: a change shows at once.
fn still() -> (Theme, Theme) {
    let still = |theme: Theme| Theme {
        motion: 0.0,
        ..theme
    };
    (still(Theme::light()), still(Theme::dark()))
}

/// The pixel at `(x, y)`.
fn pixel<A: App>(harness: &Harness<A>, x: f32, y: f32) -> Color {
    let image = harness.snapshot();
    Color::hex(image.pixels[(y as u32 * image.width + x as u32) as usize] & 0x00ff_ffff)
}

/// The bottom left pixel.
fn corner<A: App>(harness: &Harness<A>) -> Color {
    pixel(harness, 0.0, harness.snapshot().height as f32 - 1.0)
}

#[test]
fn appearance_selects_between_the_two_themes() {
    let mut ctx = Context::new(Theme::light());
    ctx.set_themes(Theme::light(), Theme::dark());
    assert!(!ctx.theme().is_dark());

    ctx.set_system_dark(true);
    assert!(ctx.theme().is_dark());
    ctx.set_appearance(Appearance::Light);
    assert!(!ctx.theme().is_dark());
    ctx.set_appearance(Appearance::Dark);
    ctx.set_system_dark(false);
    assert!(ctx.theme().is_dark());

    // A single theme ignores the appearance.
    let green = Theme::light().with_accent(Color::hex(0x16a34a));
    ctx.set_theme(green);
    assert_eq!(*ctx.theme(), green);
    ctx.set_appearance(Appearance::Light);
    assert_eq!(*ctx.theme(), green);
}

#[derive(Default)]
struct Toggle {
    /// Switches to dark on the next build, without input.
    switch: bool,
    dark_at_top: bool,
    button: Rect,
}

impl App for Toggle {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.dark_at_top = ui.theme().is_dark();
        let button = ui.button("深色").response();
        self.button = button.rect();
        if button.clicked() || self.switch {
            ui.set_appearance(Appearance::Dark);
        }
    }
}

#[test]
fn appearance_set_by_a_click_applies_to_the_same_frame() {
    let mut harness = light(Toggle::default());
    let (light, dark) = still();
    harness.ctx.set_themes(light, dark);
    harness.frame();
    assert_eq!(corner(&harness), light.background);

    let at = (harness.app.button.x + 4.0, harness.app.button.y + 4.0);
    harness.click_at(at);
    assert!(
        harness.app.dark_at_top,
        "content before the button is still built with the old theme"
    );
    assert_eq!(corner(&harness), dark.background);
}

#[test]
fn theme_set_without_input_rebuilds_within_the_frame() {
    let mut harness = light(Toggle::default());
    let (light, dark) = still();
    harness.ctx.set_themes(light, dark);
    harness.frame();
    harness.app.switch = true;
    harness.frame();
    assert!(harness.app.dark_at_top);
    assert_eq!(corner(&harness), dark.background);
}

#[derive(Default)]
struct Text {
    button: Rect,
}

impl App for Text {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("文字");
        self.button = ui.button("确定").primary().response().rect();
    }
}

#[test]
fn font_size_changes_the_layout() {
    let mut harness = light(Text::default());
    harness.frame();
    let before = harness.app.button.y;
    harness.ctx.set_theme(Theme::light().with_font_size(28.0));
    harness.frame();
    harness.frame();
    assert!(
        harness.app.button.y > before,
        "{} → {}",
        before,
        harness.app.button.y
    );
}

#[test]
fn accent_reaches_the_painted_button() {
    let harness = themed(
        Theme::light().with_accent(Color::hex(0x16a34a)),
        Text::default(),
    );
    let (x, y) = (
        harness.app.button.x + 4.0,
        harness.app.button.y + harness.app.button.h / 2.0,
    );
    assert_eq!(pixel(&harness, x, y), Color::hex(0x16a34a));
}

#[test]
fn derived_tokens_follow_the_accent() {
    let yellow = Theme::light().with_accent(Color::hex(0xfacc15));
    assert_eq!(yellow.accent_foreground, Color::hex(0x000000));
    assert_eq!(
        yellow.ring,
        Color::hex(0xfacc15).alpha(Theme::light().ring.a)
    );
    assert_ne!(yellow.accent_hover, yellow.accent);
    let blue = Theme::dark().with_accent(Color::hex(0x2563eb));
    assert_eq!(blue.accent_foreground, Color::hex(0xffffff));

    let large = Theme::light().with_font_size(21.0);
    assert_eq!(
        (
            large.font_size_sm,
            large.font_size_heading,
            large.font_size_title
        ),
        (18.0, 27.0, 36.0)
    );
    // Integers are accepted.
    assert_eq!(Theme::light().with_font_size(21), large);
    assert_eq!(Theme::light().with_radius(12).radius, 12.0);
}

#[derive(Default)]
struct Drawn {
    hovered: bool,
}

impl App for Drawn {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.canvas(100, 40).paint(|p| self.hovered = p.response().hovered());
    }
}

#[test]
fn painter_reports_the_interaction_state() {
    let mut harness = light(Drawn::default());
    harness.frame();
    assert!(!harness.app.hovered);
    harness.move_to((10.0, 10.0));
    assert!(harness.app.hovered);
}

#[derive(Default)]
struct Sizes {
    text: String,
    number: f64,
    choice: usize,
    heights: Vec<f32>,
}

impl App for Sizes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let mut heights = Vec::new();
        ui.column().w(400).gap(4).children(|ui| {
            heights.push(ui.button("小").small().response().rect().h);
            heights.push(ui.button("中").response().rect().h);
            heights.push(ui.button("大").large().response().rect().h);
            heights.push(ui.text_input(&mut self.text).response().rect().h);
            heights.push(ui.text_input(&mut self.text).small().response().rect().h);
            let options = [(0, "甲"), (1, "乙")];
            heights.push(ui.select(&mut self.choice, &options).response().rect().h);
            heights.push(ui.number_input(&mut self.number, 0.0..=9.0).response().rect().h);
            heights.push(ui.tabs(&mut self.choice, &options).response().rect().h);
        });
        self.heights = heights;
    }
}

fn heights(theme: Theme) -> Vec<f32> {
    themed(theme, Sizes::default()).app.heights
}

#[test]
fn controls_take_their_height_from_the_theme() {
    let t = Theme::light();
    let (sm, md, lg) = (t.control_height_sm, t.control_height, t.control_height_lg);
    assert_eq!(heights(t), [sm, md, lg, md, sm, md, md, md]);

    let dense = Theme::light().compact();
    assert!(dense.control_height < md);
    let (sm, md, lg) = (
        dense.control_height_sm,
        dense.control_height,
        dense.control_height_lg,
    );
    assert_eq!(heights(dense), [sm, md, lg, md, sm, md, md, md]);
    // Rows shrink with the controls.
    assert_eq!(dense.row_height, 24.0);
    assert!(dense.row_height < t.row_height && dense.row_height <= dense.control_height);
}

#[test]
fn pressed_danger_differs_from_hovered_as_accent_does() {
    let sum = |c: Color| c.r + c.g + c.b;
    for t in [Theme::light(), Theme::dark()] {
        assert_ne!(t.danger_active, t.danger_hover);
        assert_ne!(t.danger_active, t.danger);
        // Pressed sits on the same side of the base color as the accent's.
        let accent = sum(t.accent_active) < sum(t.accent);
        assert_eq!(sum(t.danger_active) < sum(t.danger), accent);
    }
    let light = Theme::light();
    assert!(sum(light.danger_active) < sum(light.danger_hover));
}

#[test]
fn a_new_theme_fades_in_once_something_is_shown() {
    let mut harness = light(Toggle::default());
    harness.ctx.set_themes(Theme::light(), Theme::dark());
    harness.frame();
    harness.app.switch = true;
    let frame = Duration::from_millis(16);
    assert!(
        harness.advance(frame).repaint,
        "asks for the next frames of the fade"
    );
    let mut seen = Vec::new();
    while harness.advance(frame).repaint {
        seen.push(corner(&harness));
        assert!(seen.len() < 60, "the fade ends");
    }
    let (light, dark) = (Theme::light().background, Theme::dark().background);
    assert!(
        seen.iter().any(|&c| c != light && c != dark),
        "in between on the way: {seen:?}"
    );
    assert_eq!(corner(&harness), dark);
    assert_eq!(*harness.ctx.theme(), Theme::dark());
}

#[test]
fn a_theme_set_every_frame_still_arrives() {
    // Setting the same theme again must not start its fade over.
    struct Every(bool);
    impl App for Every {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            if self.0 {
                ui.set_theme(Theme::dark());
            }
            ui.text("x");
        }
    }
    let mut harness = light(Every(false));
    harness.app.0 = true;
    harness.frame();
    harness.advance(Duration::from_secs(1));
    assert_eq!(*harness.ctx.theme(), Theme::dark());
}

#[test]
fn a_set_font_size_is_the_same_on_every_platform() {
    let sizes = |t: Theme| {
        let fonts = (
            t.font_size,
            t.font_size_sm,
            t.font_size_heading,
            t.font_size_title,
        );
        let heights = (
            t.control_height_sm,
            t.control_height,
            t.control_height_lg,
            t.row_height,
        );
        (fonts, heights)
    };
    let heights = (24.0, 32.0, 40.0, 28.0);
    let standard = sizes(Theme::light().with_font_size(14));
    assert_eq!(standard, ((14.0, 12.0, 18.0, 24.0), heights));
    let mac = sizes(Theme::dark().with_font_size(13));
    assert_eq!(
        mac,
        ((13.0, 11.0, 17.0, 22.0), heights),
        "smaller text keeps the controls"
    );
    let default = sizes(Theme::light());
    assert!(default == standard || default == mac, "{default:?}");
}

/// Records each frame's value of a transition to `target`.
struct Eased {
    motion: Motion,
    target: f32,
    shown: Vec<f32>,
}

impl App for Eased {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let t = ui.animate_with("value", self.target, self.motion);
        self.shown.push(t);
    }
}

/// The values shown from 0 toward 1 in frames 20 ms apart, with `theme`.
fn eased(theme: Theme, motion: Motion, frames: u64) -> (Vec<f32>, bool) {
    let mut harness = themed(
        theme,
        Eased {
            motion,
            target: 0.0,
            shown: Vec::new(),
        },
    );
    harness.app.target = 1.0;
    let mut repaint = false;
    for _ in 0..frames {
        harness.app.shown.clear();
        repaint = harness.advance(Duration::from_millis(20)).repaint;
    }
    (harness.app.shown, repaint)
}

#[test]
fn a_transition_takes_its_own_duration() {
    // The first frame after a still one advances by a 60 Hz frame, the rest by 20 ms each.
    let motion = Motion::new(0.2).linear();
    let (before_end, repaint) = eased(Theme::light(), motion, 10);
    assert!(before_end[0] < 1.0 && repaint, "{before_end:?}");
    let (at_end, repaint) = eased(Theme::light(), motion, 11);
    assert_eq!(at_end, [1.0]);
    assert!(!repaint, "no redraws once it arrives");
}

#[test]
fn a_transition_follows_its_curve() {
    let first = |motion| eased(Theme::light(), motion, 1).0[0];
    let linear = first(Motion::new(0.2).linear());
    assert!(first(Motion::new(0.2).ease_in()) < linear);
    assert!(first(Motion::new(0.2).ease_out()) > linear);
    assert!(first(Motion::new(0.2).cubic_bezier(0.9, 0.0, 1.0, 0.1)) < linear);
}

#[test]
fn a_theme_without_motion_turns_transitions_off() {
    let (shown, repaint) = eased(still().0, Motion::new(0.5).ease_in_out(), 1);
    assert_eq!(shown, [1.0]);
    assert!(!repaint);
}

/// A checked box under the app's theme and one under a scoped accent, which also sets the app's
/// theme when `dark` and panics when `panics`.
struct Scoped {
    accent: Color,
    dark: bool,
    panics: bool,
    builds: u32,
    boxes: [Rect; 2],
}

impl App for Scoped {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.builds += 1;
        let mut on = true;
        self.boxes[0] = ui.checkbox(&mut on, "应用").response().rect();
        let scoped = ui.theme().with_accent(self.accent);
        ui.with_theme(scoped, |ui| {
            self.boxes[1] = ui.checkbox(&mut on, "局部").response().rect();
            if self.dark {
                ui.set_theme(still().1);
            }
            assert!(!self.panics, "the app panics within the scope");
        });
    }
}

#[test]
fn a_scoped_theme_paints_its_part_without_another_pass() {
    let (light, dark) = still();
    let mut harness = themed(
        light,
        Scoped {
            accent: Color::hex(0x16a34a),
            dark: false,
            panics: false,
            builds: 0,
            boxes: [Rect::new(0.0, 0.0, 0.0, 0.0); 2],
        },
    );
    // Above the check mark.
    let fill = |harness: &Harness<Scoped>, b: Rect| pixel(harness, b.x + 8.0, b.y + 2.0);
    assert_eq!(fill(&harness, harness.app.boxes[0]), light.accent);
    assert_eq!(fill(&harness, harness.app.boxes[1]), Color::hex(0x16a34a));

    // Only the scoped part changes, in a single pass.
    harness.app.accent = Color::hex(0x2563eb);
    harness.app.builds = 0;
    harness.frame();
    assert_eq!(harness.app.builds, 1);
    assert_eq!(fill(&harness, harness.app.boxes[0]), light.accent);
    assert_eq!(fill(&harness, harness.app.boxes[1]), Color::hex(0x2563eb));

    // Setting the app's theme within the scope applies to the harness.app.
    harness.app.dark = true;
    harness.frame();
    assert_eq!(corner(&harness), dark.background);
    assert_eq!(fill(&harness, harness.app.boxes[0]), dark.accent);

    // A context kept after a panic within the scope builds with the app's theme again.
    harness.app.accent = Color::hex(0xdc2626);
    harness.app.panics = true;
    let frame = std::panic::AssertUnwindSafe(|| harness.frame());
    assert!(std::panic::catch_unwind(frame).is_err());
    harness.app.panics = false;
    harness.frame();
    assert_eq!(fill(&harness, harness.app.boxes[0]), dark.accent);
}

#[test]
fn text_scales_replace_each_other_exactly() {
    let scales = [0.85, 1.0, 1.25, 1.5, 2.25];
    // Both platform sizes, and a denser theme.
    for base in [
        Theme::light().with_font_size(14),
        Theme::light().with_font_size(13),
        Theme::dark().compact(),
    ] {
        for from in scales {
            let scaled = base.with_text_scale(from);
            assert_eq!(scaled.with_text_scale(1.0), base, "{from}");
            for to in scales {
                assert_eq!(
                    scaled.with_text_scale(to),
                    base.with_text_scale(to),
                    "{from} {to}"
                );
            }
            // Sizes set on a scaled theme are at 1, and keep its scale.
            let built = (base.with_font_size(16), base.compact());
            assert_eq!(scaled.with_font_size(16), built.0.with_text_scale(from));
            assert_eq!(scaled.compact(), built.1.with_text_scale(from));
        }
    }
}

/// Records the theme a window shows, a scoped theme, and the height of text sized by the app.
#[derive(Default)]
struct Scaled {
    label: f32,
    shown: Option<Theme>,
    scoped: Option<Theme>,
    height: f32,
}

impl App for Scaled {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let shown = ui.theme();
        self.shown = Some(shown);
        let compact = Theme::light().with_font_size(14).compact();
        ui.with_theme(compact, |ui| self.scoped = Some(ui.theme()));
        let label = self.label;
        let (_, column) = ui.column().children_with_response(|ui| {
            ui.text("Label").text_size(label);
        });
        self.height = column.rect().h;
        // Passed back, the theme shown does not compound the scale.
        ui.set_theme(shown.with_accent(Color::hex(0x16a34a)));
    }
}

#[test]
fn the_text_size_scales_each_theme_once() {
    let base = Theme::light().with_font_size(14);
    let run = |scale: f32, label: f32| {
        let mut harness = themed(
            base,
            Scaled {
                label,
                ..Scaled::default()
            },
        );
        harness.ctx.set_system_text_scale(scale);
        for _ in 0..3 {
            harness.frame();
        }
        harness
    };
    let mut harness = run(1.5, 20.0);
    let shown = harness.app.shown.unwrap();
    assert_eq!((shown.font_size, shown.control_height), (21.0, 40.0));
    // A scoped theme is shown at the same scale.
    let scoped = harness.app.scoped.unwrap();
    assert_eq!((scoped.font_size, scoped.control_height), (21.0, 36.0));
    // 20 px of the app's grows as the theme's sizes do, to 27 px.
    assert_eq!(harness.app.height, run(1.0, 27.0).app.height);
    // A fixed scale of 1 ignores the system's.
    harness.ctx.set_text_scale(TextScale::Fixed(1.0));
    assert_eq!(harness.ctx.theme().font_size, 14.0);
}
