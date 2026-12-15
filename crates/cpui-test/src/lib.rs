//! Tests for [CPUI](https://github.com/DEEIX-AI/cpui) interfaces.
//!
//! A [`Harness`] runs an app without a window. A test finds widgets as assistive technology
//! does, by role and name, acts on them as a user does, with the pointer and the keyboard, and
//! compares what was drawn with a reference image.
//!
//! ```
//! use cpui::{App, Ui};
//! use cpui_test::{Harness, Role};
//!
//! struct Counter(u32);
//!
//! impl App for Counter {
//!     fn ui(&mut self, ui: &mut Ui<'_>) {
//!         if ui.button("Add one").clicked() {
//!             self.0 += 1;
//!         }
//!         ui.text(format!("Count {}", self.0));
//!     }
//! }
//!
//! let mut harness = Harness::new(Counter(0));
//! harness.click(Role::Button, "Add one");
//! assert_eq!(harness.app.0, 1);
//! assert!(harness.find(Role::Label, "Count 1").is_some());
//! ```
//!
//! # The same on every run
//!
//! What a test would otherwise take from the machine or the moment is fixed:
//!
//! - Text is drawn with the fonts of [`fonts`], built into the test program, and without the
//!   subpixel rendering a system may be set to.
//! - Time passes only when the test says so, with [`Harness::advance`] and [`Harness::settle`].
//! - Transitions are off, so a change shows in the frame it is made, unless [`Setup::motion`]
//!   keeps them.
//! - The interface starts in English, in the light theme, with the pointer outside the window.
//!
//! # Finding widgets
//!
//! [`Harness::get`] takes a role and a name and fails when no widget or more than one is such,
//! so a test cannot act on the wrong one by chance. [`Harness::find`] returns `None` instead when
//! there is none, [`Harness::only`] takes the role alone, and [`Harness::all`] lists every widget
//! of a role. Each [`Element`] carries what the widget tells assistive technology, so finding a
//! widget also tests that it can be reached that way.
//!
//! # Reference images
//!
//! [`Harness::assert_snapshot`] compares the pixels of the last frame with a PNG file kept
//! beside the tests, one set for each system, and `CPUI_UPDATE_SNAPSHOTS=1` records them.

mod element;
mod harness;
mod snapshot;

/// Compiles the code in the README, the testing guide and the accessibility guide as doc tests.
#[cfg(doctest)]
mod guides {
    #[doc = include_str!("../README.md")]
    mod readme {}

    #[doc = include_str!("../../../docs/testing.md")]
    mod testing {}

    #[doc = include_str!("../../../docs/zh-CN/testing.md")]
    mod testing_zh {}

    #[doc = include_str!("../../../docs/accessibility.md")]
    mod accessibility {}

    #[doc = include_str!("../../../docs/zh-CN/accessibility.md")]
    mod accessibility_zh {}
}

use cpui::{FontSet, FontSpec};

pub use cpui::accesskit::Role;
pub use element::Element;
pub use harness::{Harness, Setup};

/// Returns the fonts a [`Harness`] draws with unless its [`Setup`] has others: Inter for the
/// interface and Geist Mono for monospaced text. They are part of the test program, so text
/// measures and looks the same on every machine.
///
/// They cover Latin, Greek and Cyrillic. For another script, add a font that has it.
///
/// # Examples
///
/// ```
/// use cpui_test::{Harness, Setup};
///
/// # struct Hello;
/// # impl cpui::App for Hello {
/// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
/// #         ui.text("Hello");
/// #     }
/// # }
/// let fonts = cpui_test::fonts();
/// // A font of the app's own goes after them, for the characters they lack:
/// // fonts.ui.push(FontSpec::Bytes(include_bytes!("../assets/NotoSansSC.ttf")));
/// let harness = Harness::with(Setup::new().fonts(fonts), Hello);
/// ```
#[must_use]
pub fn fonts() -> FontSet {
    let mut fonts = FontSet::default();
    fonts.ui = vec![
        FontSpec::Bytes(include_bytes!("../fonts/Inter-Regular.ttf")),
        FontSpec::Bytes(include_bytes!("../fonts/Inter-SemiBold.ttf")),
    ];
    fonts.mono = vec![FontSpec::Bytes(include_bytes!(
        "../fonts/GeistMono-Regular.ttf"
    ))];
    fonts
}
