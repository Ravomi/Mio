//! Guards the Visual Designer (`examples/designer.rs`) code generator: the checked-in fixture is a
//! verbatim `[导出源码]` export of the 284x240 ST7789 preset. It must keep compiling warning-free
//! against the current public API and render a non-empty, interactive UI.
//!
//! Refresh the fixture after changing the generator:
//!   cargo run --release -p cpui-embedded --features os --example designer -- \
//!     --verify-designer /tmp/dv && cp /tmp/dv/generated_ui.rs tests/fixtures/designer_generated_ui.rs

#[deny(warnings)]
mod generated {
    include!("fixtures/designer_generated_ui.rs");
}

use cpui_embedded::{Canvas, IRect, Input, Pixel, Rgb565, StripBuffer, Theme};
use generated::{DesignedState, render_designed_ui};

fn render(state: &mut DesignedState, input: Input, focus: usize) -> (usize, Vec<Rgb565>) {
    let screen = IRect::new(0, 0, 284, 240);
    let mut px = vec![Rgb565::BLACK; 284 * 240];
    let mut strip = StripBuffer::new(screen, &mut px).unwrap();
    strip.clear(Theme::DARK.bg);
    let n = render_designed_ui(&mut strip, screen, state, None, input, focus, 0);
    (n, px)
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
