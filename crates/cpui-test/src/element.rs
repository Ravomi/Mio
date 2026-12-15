//! A widget found in the accessibility tree.

use cpui::Rect;
use cpui::accesskit::{Node, NodeId, Role};

/// A widget as assistive technology sees it, found with [`Harness::get`](crate::Harness::get)
/// and the queries beside it.
///
/// It is a copy taken when it was found: find it again to see what a later frame made of it.
///
/// # Examples
///
/// ```
/// use cpui::accesskit::Toggled;
/// use cpui_test::{Harness, Role};
///
/// # struct Settings(bool);
/// # impl cpui::App for Settings {
/// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
/// #         ui.checkbox(&mut self.0, "Wrap lines");
/// #     }
/// # }
/// let mut harness = Harness::new(Settings(false));
/// harness.click(Role::CheckBox, "Wrap lines");
///
/// let checkbox = harness.get(Role::CheckBox, "Wrap lines");
/// assert_eq!(checkbox.node.toggled(), Some(Toggled::True));
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Element {
    /// Its id in the tree, the same from frame to frame.
    pub id: NodeId,
    /// What it tells assistive technology: its role, value, state and more.
    pub node: Node,
}

impl Element {
    /// The name it is found by: its label, or for text its words.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.button("Save");
    /// #     }
    /// # }
    /// let harness = Harness::new(Hello);
    /// assert_eq!(harness.only(Role::Button).name(), Some("Save"));
    /// ```
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        let words = (self.node.role() == Role::Label).then(|| self.node.value());
        self.node.label().or(words.flatten())
    }

    /// Where it is in the window, in logical pixels.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.button("Save");
    /// #     }
    /// # }
    /// let harness = Harness::new(Hello);
    /// let rect = harness.get(Role::Button, "Save").rect();
    /// assert!(rect.w > 0.0 && rect.h > 0.0);
    /// ```
    #[must_use]
    pub fn rect(&self) -> Rect {
        let b = self.node.bounds().unwrap_or_default();
        Rect::new(
            b.x0 as f32,
            b.y0 as f32,
            (b.x1 - b.x0) as f32,
            (b.y1 - b.y0) as f32,
        )
    }

    /// Its middle, where the pointer goes to act on it.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         for _ in 0..3 {
    /// #             if ui.button("Add one").clicked() {
    /// #                 self.0 += 1;
    /// #             }
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// // Three buttons share a name: pick one by its place among them.
    /// let last = harness.all(Role::Button)[2].center();
    /// harness.click_at(last);
    /// assert_eq!(harness.app.0, 1);
    /// ```
    #[must_use]
    pub fn center(&self) -> (f32, f32) {
        let r = self.rect();
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }
}

/// How `elements` read in a message: their names, in the order they are declared.
pub(crate) fn names(elements: &[Element]) -> String {
    let name = |e: &Element| e.name().map_or("(unnamed)".to_owned(), |n| format!("{n:?}"));
    elements.iter().map(name).collect::<Vec<_>>().join(", ")
}
