//! An icon in the menu bar or notification area, with a menu: click it, or pick an item, and the
//! window lists what happened. Closing the window leaves the icon, and Quit ends the program.
//! A program with no window to start with calls `cpui::run_in_background` instead of `cpui::run`.
//!
//! `cargo run -p cpui-desktop --example tray`

use cpui::{App, AppControl, Bitmap, Options, Ui, Window};
use cpui_desktop::{Tray, TrayEvent, TrayItem, TrayMenu};

const APP_ID: &str = "io.cpui.Tray";

#[derive(Default)]
struct Notes {
    tray: Option<Tray>,
    tried: bool,
    muted: bool,
    log: Vec<String>,
}

impl Notes {
    fn menu(&self) -> TrayMenu {
        TrayMenu::new()
            .item(TrayItem::new("open", "Open window"))
            .item(TrayItem::new("mute", "Mute").checked(self.muted))
            .item(TrayItem::new("sync", "Sync now").disabled(true))
            .separator()
            .submenu(
                "Recent",
                TrayMenu::new().item(TrayItem::new("a", "a_b.txt")),
            )
            .item(TrayItem::new("quit", "Quit"))
    }
}

impl App for Notes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().w_fill().p(24).gap(10).children(|ui| {
            ui.heading("Tray icon");
            if self.tray.is_none() {
                ui.text("There is no place for an icon here.").muted();
            }
            for line in &self.log {
                ui.text(line);
            }
        });
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        if !self.tried {
            self.tried = true;
            match Tray::new(APP_ID, &icon()) {
                Ok(tray) => {
                    tray.wake_with(app.waker());
                    tray.set_tooltip("CPUI tray icon");
                    tray.set_menu(&self.menu());
                    self.tray = Some(tray);
                }
                Err(error) => {
                    self.log.push(format!("no tray icon: {error}"));
                    app.open_window(Window::MAIN, Options::new("Tray icon"));
                }
            }
        }
        // Without a tray, closing the window ends the program, as it does by default.
        let Some(tray) = &self.tray else {
            if app.windows().is_empty() {
                app.quit();
            }
            return;
        };
        let events: Vec<_> = tray.events().collect();
        for event in events {
            match &event {
                TrayEvent::Menu(id) if id == "quit" => {
                    app.quit();
                    return;
                }
                TrayEvent::Menu(id) if id == "mute" => {
                    self.muted = !self.muted;
                    tray.set_menu(&self.menu());
                }
                _ => {}
            }
            self.log.push(format!("{event:?}"));
            app.open_window(Window::MAIN, Options::new("Tray icon").size(360, 320));
        }
    }
}

/// A blue disc with a white dot, drawn at 64 × 64 pixels.
fn icon() -> Bitmap {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64 {
        for x in 0..64 {
            let distance = ((f64::from(x) - 31.5).powi(2) + (f64::from(y) - 31.5).powi(2)).sqrt();
            let alpha = (30.5 - distance).clamp(0.0, 1.0);
            let dot = (10.5 - distance).clamp(0.0, 1.0);
            let blend = |blue: f64| (blue + (255.0 - blue) * dot) as u8;
            rgba.extend([
                blend(37.0),
                blend(99.0),
                blend(235.0),
                (alpha * 255.0) as u8,
            ]);
        }
    }
    Bitmap::from_rgba(64, 64, rgba).expect("64 × 64 pixels")
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("Tray icon").size(360, 320), Notes::default())
}
