//! Interface zoom: the layout, the pointer and assistive technology follow it.

use crate::common::sized;
use cpui::accesskit::Role;
use cpui::{App, Ui};

#[derive(Default)]
struct Zoomed {
    zoom: Option<f32>,
    size: (f32, f32),
    clicks: u32,
}

impl App for Zoomed {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(zoom) = self.zoom.take() {
            ui.set_zoom(zoom);
        }
        self.size = ui.window_size();
        ui.column().p(10).children(|ui| {
            self.clicks += u32::from(ui.button("Click").clicked());
        });
    }
}

#[test]
fn zoom_scales_the_layout_the_pointer_and_assistive_technology() {
    let mut harness = sized(Zoomed::default(), 400.0, 300.0);
    harness.app.zoom = Some(2.0);
    harness.frame();
    // The window keeps its size, so the interface has half the room.
    assert_eq!(harness.app.size, (200.0, 150.0));
    let tree = harness.ctx.accessibility();
    let root = tree.nodes.iter().find(|(id, _)| *id == tree.tree.as_ref().unwrap().root);
    let scale = root.unwrap().1.transform().unwrap().as_coeffs();
    assert_eq!(scale, [2.0, 0.0, 0.0, 2.0, 0.0, 0.0]);
    harness.click(Role::Button, "Click");
    assert_eq!(harness.app.clicks, 1);
    // Zoom stays within the range the text size has.
    for (asked, zoom) in [(10.0, 3.0), (0.1, 0.5), (f32::NAN, 1.0)] {
        harness.app.zoom = Some(asked);
        harness.frame();
        assert_eq!(harness.ctx.zoom(), zoom, "{asked}");
    }
}
