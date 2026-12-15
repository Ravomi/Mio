//! Containers give the text inside their weight, slant and family, which the text sets over.

use crate::common::sized;
use cpui::{App, Place, Ui};

struct Draw<F>(F);

impl<F: FnMut(&mut Ui<'_>) + 'static> App for Draw<F> {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        (self.0)(ui);
    }
}

/// The pixels `build` draws. Compared with `assert!`, which does not print them.
fn drawn(build: impl FnMut(&mut Ui<'_>) + 'static) -> Vec<u32> {
    sized(Draw(build), 240.0, 80.0).snapshot().pixels.clone()
}

#[test]
fn text_takes_the_font_of_its_container() {
    let plain = drawn(|ui| {
        ui.text("Total");
    });
    let weight = drawn(|ui| {
        ui.column().font_semibold().children(|ui| {
            ui.text("Total");
        });
    });
    let own_weight = drawn(|ui| {
        ui.column().font_semibold().children(|ui| {
            ui.text("Total").font_normal();
        });
    });
    let italic = drawn(|ui| {
        ui.column().italic().children(|ui| {
            ui.text("Total");
        });
    });
    let upright_text = drawn(|ui| {
        ui.column().italic().children(|ui| {
            ui.text("Total").not_italic();
        });
    });
    let upright_container = drawn(|ui| {
        ui.column().italic().children(|ui| {
            ui.row().not_italic().children(|ui| {
                ui.text("Total");
            });
        });
    });
    let mono = drawn(|ui| {
        ui.column().mono().children(|ui| {
            ui.text("Total");
        });
    });
    assert!(weight != plain, "the weight reaches the text");
    assert!(own_weight == plain, "the text's own weight wins");
    assert!(italic != plain, "the slant reaches the text");
    assert!(upright_text == plain, "a text can take the slant off");
    assert!(
        upright_container == plain,
        "a container can take the slant off"
    );
    assert!(mono != plain, "the family reaches the text");

    // Paragraphs of runs follow the container, and a run can take the slant off.
    fn paragraph(ui: &mut Ui<'_>) {
        ui.rich_text::<()>(|t| {
            t.text("Total");
        });
    }
    let rich = drawn(paragraph);
    let rich_weight = drawn(|ui| {
        ui.column().font_semibold().children(paragraph);
    });
    let rich_upright = drawn(|ui| {
        ui.column().italic().children(|ui| {
            ui.rich_text::<()>(|t| {
                t.text("Total").not_italic();
            });
        });
    });
    assert!(rich_weight != rich, "the container's font reaches the runs");
    assert!(rich_upright == rich, "a run can take the slant off");

    // Headings, titles and buttons are set in their own font.
    fn own(ui: &mut Ui<'_>) {
        ui.heading("Account");
        ui.title("Settings");
        ui.button("Save");
    }
    let outside = drawn(own);
    let inside = drawn(|ui| {
        ui.column().font_black().italic().mono().children(own);
    });
    assert!(inside == outside, "they keep their own font");

    // What floats over the window is not in its containers.
    fn floating(ui: &mut Ui<'_>) {
        ui.overlay(Place::At(10.0, 40.0)).children(|ui| {
            ui.text("Total");
        });
    }
    let apart = drawn(|ui| {
        ui.column().font_black().children(floating);
    });
    assert!(apart == drawn(floating), "a floating layer starts over");
}
