//! Shared setup for the integration tests, which drive apps with `cpui-test`.

use cpui::{App, Rect};
use cpui_test::{Harness, Setup};

/// Runs `app` in a 400 × 300 window, the size most of these tests are written for.
pub fn window<A: App>(app: A) -> Harness<A> {
    sized(app, 400.0, 300.0)
}

/// Runs `app` in a window of `width` × `height` logical pixels.
pub fn sized<A: App>(app: A, width: f32, height: f32) -> Harness<A> {
    Harness::with(Setup::new().size(width, height), app)
}

/// The middle of `r`.
pub fn rect_center(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}
