# cpui-notify

System notifications for [CPUI](https://github.com/DEEIX-AI/cpui) applications: post a
notification under a key, replace or remove it by that key, and learn which one the user clicked
so that the window can come forward.

| Platform | Service |
|---|---|
| macOS, iOS | `UNUserNotificationCenter`; macOS needs an app bundle |
| Windows | Toast notifications |
| Linux and BSD | `org.freedesktop.Notifications` on the session bus |
| Android, the web | Unsupported |

```rust,no_run
use cpui::{App, Ui};
use cpui_notify::{Notification, Notifications};

struct Console {
    notifications: Notifications,
}

impl App for Console {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("Ask for approval").clicked() {
            let notification = Notification::new("Approval needed").body("Run the migration?");
            let _ = self.notifications.send("task-42", notification);
        }
        for _key in self.notifications.clicked() {
            ui.focus_window();
        }
    }
}
```

Create the `Notifications` once, with `Notifications::new(name, ui.waker())`. The
[notifications guide](https://github.com/DEEIX-AI/cpui/blob/main/docs/notifications.md) covers
permission, the application in front, and running from an app bundle on macOS.

Licensed under Apache-2.0. The license does not cover the CPUI name or logo; see
[TRADEMARKS.md](https://github.com/DEEIX-AI/cpui/blob/main/TRADEMARKS.md).
