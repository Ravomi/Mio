//! A shortcut that works in any application: press Ctrl+Shift+Space (Command+Shift+Space on a
//! Mac) while another application has the keyboard, and the window lists the press.
//!
//! `cargo run -p cpui-desktop --example global_shortcuts`

use cpui::{App, AppControl, Options, Shortcut, Ui};
use cpui_desktop::{Event, GlobalShortcuts};

const APP_ID: &str = "io.cpui.GlobalShortcuts";

struct Presses {
    shortcuts: GlobalShortcuts,
    shortcut: Shortcut,
    count: usize,
    rejected: bool,
}

impl App for Presses {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w_fill().p(24).gap(10).children(|ui| {
            ui.heading("Global shortcut");
            ui.text(format!("Press {} in any application.", self.shortcut)).muted();
            ui.text(format!("Pressed {} times", self.count));
            if self.rejected {
                ui.text("The desktop turned the shortcut down.").muted();
            }
        });
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.shortcuts.wake_with(app.waker());
        for event in self.shortcuts.events() {
            match event {
                Event::Pressed(_) => self.count += 1,
                Event::Rejected(_) => self.rejected = true,
                _ => {}
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shortcuts = GlobalShortcuts::new(APP_ID)?;
    let shortcut = Shortcut::parse("mod-shift-space").expect("a valid shortcut");
    shortcuts.register(shortcut, "Count a press")?;
    let app = Presses {
        shortcuts,
        shortcut,
        count: 0,
        rejected: false,
    };
    cpui::run(Options::new("Global shortcut").app_id(APP_ID), app)?;
    Ok(())
}
