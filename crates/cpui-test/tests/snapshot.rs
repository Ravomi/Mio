//! What the harness draws is the same on every machine of a system: the reference images here
//! are recorded on one and compared on the others.

use cpui::{App, Ui};
use cpui_test::{Harness, Role, Setup};

/// Text in both fonts, shapes with round corners, an icon and a curve.
struct Settings {
    name: String,
    wifi: bool,
    volume: f32,
}

impl App for Settings {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().p(16).gap(10).children(|ui| {
            ui.heading("Settings");
            ui.field("Name").children(|ui| {
                ui.text_input(&mut self.name);
            });
            ui.switch(&mut self.wifi, "Wi-Fi");
            ui.slider(&mut self.volume, 0.0..=1.0).aria_label("Volume");
            ui.row().gap(8).children(|ui| {
                ui.button("Save").primary();
                ui.spinner();
                ui.rich_text::<()>(|text| {
                    text.code("0x1F");
                });
            });
        });
    }
}

#[test]
fn an_interface_is_drawn_the_same_on_every_machine_of_a_system() {
    let app = Settings {
        name: "Ada Lovelace".into(),
        wifi: false,
        volume: 0.3,
    };
    // At one and a half times the scale edges fall between pixels, where rounding would show.
    let mut harness = Harness::with(Setup::new().size(280, 220).scale(1.5), app);
    harness.assert_snapshot("settings");
    harness.click(Role::Switch, "Wi-Fi");
    harness.click(Role::TextInput, "Name");
    harness.assert_snapshot("settings-changed");
}
