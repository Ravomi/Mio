//! Guards the Visual Designer (`examples/designer.rs`) code generator: the checked-in fixture is a
//! verbatim `[导出源码]` export of the 284x240 ST7789 preset. It must keep compiling warning-free
//! against the current public API and render a non-empty, interactive UI.
//!
//! Refresh the fixture after changing the generator:
//!   cargo run --release -p mio-embedded --features os --example designer -- \
//!     --verify-designer /tmp/dv && cp /tmp/dv/generated_ui.rs tests/fixtures/designer_generated_ui.rs

#[deny(warnings)]
mod generated {
    include!("fixtures/designer_generated_ui.rs");
}

use mio_embedded::{AnimContext, Animator, Canvas, IRect, Input, Pixel, Rgb565, StripBuffer, Theme};
use generated::{DesignedState, render_designed_ui};

fn render_with_anim(
    state: &mut DesignedState,
    anim: Option<&mut (dyn AnimContext + 'static)>,
    input: Input,
    focus: usize,
) -> (usize, Vec<Rgb565>) {
    let screen = IRect::new(0, 0, 284, 240);
    let mut px = vec![Rgb565::BLACK; 284 * 240];
    let mut strip = StripBuffer::new(screen, &mut px).unwrap();
    strip.clear(Theme::DARK.bg);
    let n = render_designed_ui(&mut strip, screen, state, anim, input, focus, 0);
    (n, px)
}

fn render(state: &mut DesignedState, input: Input, focus: usize) -> (usize, Vec<Rgb565>) {
    render_with_anim(state, None, input, focus)
}

#[test]
fn designer_exported_rust_ui_compiles_and_renders() {
    let mut state = DesignedState::default();
    let (focusable, px) = render(&mut state, Input::default(), usize::MAX);
    assert!(focusable >= 5, "segmented/switch/button/slider/checkbox should be focusable, got {focusable}");

    let bg = Rgb565::from_color(Theme::DARK.bg);
    let drawn = px.iter().filter(|&&p| p != bg).count();
    assert!(drawn > 2_000, "exported UI drew only {drawn} pixels");
    // Gauge fills the right side (x=198..274, y=72..148); its arc must be visible.
    let gauge_px = (72..148)
        .flat_map(|y| (198..274).map(move |x| (x, y)))
        .filter(|&(x, y)| px[y * 284 + x] != bg)
        .count();
    assert!(gauge_px > 50, "gauge arc missing ({gauge_px} px)");
}

#[test]
fn designer_exported_button_is_interactive() {
    let mut state = DesignedState::default();
    assert_eq!(state.w5_clicks, 0);
    // Button `启动运行` lives at IRect::new(126, 70, 68, 24).
    let click = Input {
        pointer: Some((160, 82)),
        pointer_down: false,
        pointer_clicked: true,
        confirm: false,
    };
    let _ = render(&mut state, click, usize::MAX);
    assert_eq!(state.w5_clicks, 1, "clicking the exported button must update DesignedState");
}

#[test]
fn designer_exported_nested_containers_cjk_and_animations() {
    let mut state = DesignedState::default();
    let bg = Rgb565::from_color(Theme::DARK.bg);

    // 1. Nested card (`IRect::new(10, 180, 264, 52)`) contains `row` -> `col` (12px CJK label +
    //    animated progress) and 15px CJK badge.
    let (_, px_static) = render(&mut state, Input::default(), usize::MAX);
    let card_px = (180..232)
        .flat_map(|y| (10..274).map(move |x| (x, y)))
        .filter(|&(x, y)| px_static[y * 284 + x] != bg)
        .count();
    assert!(
        card_px > 500,
        "nested card/row/col container must render visible pixels ({card_px} px)"
    );

    // 2. Animation property export (`ui.animate_with` + `Motion`): mount at initial values,
    //    then change `w6_val`, `w8_val`, and `w11_val` and verify `Animator` steps & settles.
    let mut anim = Animator::<48, 16>::new();
    anim.begin_frame(0);
    let _ = render_with_anim(&mut state, Some(&mut anim), Input::default(), usize::MAX);
    assert!(!anim.is_animating(), "initial mount should start settled");

    state.w6_val = 10;
    state.w8_val = 15;
    state.w11_val = 10;

    anim.begin_frame(60);
    let (_, px_mid) = render_with_anim(&mut state, Some(&mut anim), Input::default(), usize::MAX);
    assert!(
        anim.is_animating(),
        "changing animated progress/gauge values must trigger active Animator transitions"
    );

    // Advance well past 220ms so all transitions settle.
    for t in [120, 180, 240, 320, 420] {
        anim.begin_frame(t);
        let _ = render_with_anim(&mut state, Some(&mut anim), Input::default(), usize::MAX);
    }
    assert!(!anim.is_animating(), "transitions should settle after duration");

    let (_, px_end) = render_with_anim(&mut state, Some(&mut anim), Input::default(), usize::MAX);
    assert_ne!(px_mid, px_end, "mid-animation frame must differ from settled frame");
}
