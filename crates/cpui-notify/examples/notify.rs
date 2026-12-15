//! A notification that brings the window back: send it, switch to another application, and click
//! it when it appears.
//!
//! On macOS, run it from an app bundle; the notifications guide shows how.

use std::time::{Duration, Instant};

use cpui::{App, Options, Ui};
use cpui_notify::{Notification, Notifications, Permission};

/// How long to wait before sending, to leave time to switch away.
const DELAY: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Demo {
    notifications: Option<Result<Notifications, cpui_notify::Error>>,
    /// When to send the next notification.
    due: Option<Instant>,
    sent: u32,
    status: String,
}

impl App for Demo {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let waker = ui.waker();
        let notifications = self
            .notifications
            .get_or_insert_with(|| Notifications::new("Notify example", waker));
        ui.column().w_fill().p(24).gap(14).children(|ui| {
            ui.heading("Notifications");
            let notifications = match notifications {
                Ok(notifications) => notifications,
                Err(error) => {
                    ui.text(format_args!("Unavailable: {error}")).muted();
                    return;
                }
            };
            for key in notifications.clicked() {
                ui.focus_window();
                self.status = format!("Clicked {key}");
            }
            if self.due.is_some_and(|due| Instant::now() >= due) {
                self.due = None;
                self.sent += 1;
                let notification = Notification::new("Approval needed")
                    .body(format!("Request {} is waiting for you.", self.sent));
                // One key: each request replaces the previous one.
                self.status = match notifications.send("request", notification) {
                    Ok(()) => format!("Sent request {}", self.sent),
                    Err(error) => error.to_string(),
                };
            }
            let permission = match notifications.permission() {
                Permission::Granted => "allowed",
                Permission::Denied => "turned off in the system settings",
                _ => "not asked yet",
            };
            ui.text(format_args!("Notifications are {permission}.")).muted();
            ui.row().gap(8).children(|ui| {
                let waiting = self.due.is_some();
                let label = if waiting {
                    "Switch away now…"
                } else {
                    "Notify in 5 seconds"
                };
                if ui.button(label).primary().disabled(waiting).clicked() {
                    self.due = Some(Instant::now() + DELAY);
                    let waker = ui.waker();
                    std::thread::spawn(move || {
                        std::thread::sleep(DELAY);
                        waker.wake();
                    });
                }
                if ui.button("Remove").clicked() {
                    notifications.remove("request");
                    self.status = "Removed".into();
                }
                if notifications.permission() == Permission::Undetermined
                    && ui.button("Ask for permission").clicked()
                {
                    notifications.request_permission();
                }
            });
            ui.text(&self.status);
        });
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(
        Options::new("Notify example").size(420, 220),
        Demo::default(),
    )
}
