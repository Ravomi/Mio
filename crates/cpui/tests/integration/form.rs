//! Form fields and required marks.

use cpui::accesskit::Role;
use cpui::{App, Color, Ui};

use crate::common::sized;

#[derive(Default)]
struct Signup {
    name: String,
    note: String,
}

impl App for Signup {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.form().children(|ui| {
            ui.field("名字").required().children(|ui| {
                ui.text_input(&mut self.name);
            });
            ui.field("备注").children(|ui| {
                ui.text_input(&mut self.note);
            });
        });
    }
}

#[test]
fn required_fields_mark_their_control() {
    let mut harness = sized(Signup::default(), 400.0, 200.0);
    harness.frame();
    let inputs: Vec<_> = (harness.all(Role::TextInput).iter())
        .map(|input| {
            (
                input.name().unwrap_or_default().to_owned(),
                input.node.is_required(),
            )
        })
        .collect();
    assert_eq!(inputs, [("名字".into(), true), ("备注".into(), false)]);
    let star = harness.find(Role::Label, "*").is_some();
    assert!(!star, "the asterisk is not read out on its own");
}

#[derive(Default)]
struct Checked {
    email: String,
    name: String,
    code: String,
}

impl App for Checked {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.field("Email").error("Enter an email address.").children(|ui| {
            ui.text_input(&mut self.email);
        });
        ui.field("Name").children(|ui| {
            ui.text_input(&mut self.name);
        });
        let field = ui.field("Code").error("Enter six digits.").error_frame(false);
        field.children(|ui| {
            ui.text_input(&mut self.code);
        });
    }
}

#[test]
fn an_error_shows_on_its_control_only() {
    let harness = sized(Checked::default(), 400.0, 300.0);
    let image = harness.snapshot();
    let borders: Vec<_> = (harness.all(Role::TextInput).iter())
        .map(|input| {
            let (x, y) = (input.rect().x.round() as u32, input.center().1 as u32);
            Color::hex(image.pixels[(y * image.width + x) as usize] & 0x00ff_ffff)
        })
        .collect();
    let danger = harness.ctx.theme().danger;
    assert_eq!(borders.len(), 3);
    assert_eq!(
        borders[0], danger,
        "the field with an error frames its control in red"
    );
    assert_ne!(borders[1], danger, "the next field is not affected");
    assert_ne!(borders[2], danger, "the frame can be turned off");
}

#[test]
fn a_field_names_a_disabled_control_and_a_group_as_a_whole() {
    struct Locked;
    impl App for Locked {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let (mut name, mut zoom) = (String::new(), 100);
            ui.field("Name").children(|ui| {
                ui.text_input(&mut name).disabled(true);
                ui.button("Browse");
            });
            ui.field("Zoom").children(|ui| {
                ui.segmented(&mut zoom).children(|group| {
                    group.item(100, "100%");
                });
            });
        }
    }
    let harness = crate::common::window(Locked);
    harness.get(Role::TextInput, "Name");
    harness.get(Role::RadioGroup, "Zoom");
}
