# Notifications

English | [简体中文](zh-CN/notifications.md)

The optional `cpui-notify` crate shows system notifications: the banners the system shows next to
all applications and keeps in its notification center. An application uses them when it is
waiting for the user while they work elsewhere, for example when an agent needs approval or a
review is requested. Clicking a notification brings the user back to the window.

| Platform | Service | Requirements |
|---|---|---|
| macOS 13 and later | `UNUserNotificationCenter` | An app bundle; the user's permission |
| iOS 16 and later | `UNUserNotificationCenter` | The user's permission |
| Windows 10 and later | Toast notifications | None; an application id is registered for the user |
| Linux and BSD | `org.freedesktop.Notifications` | A session bus and a notification server |
| Android, the web | None | `Notifications::new` returns `Error::Unsupported` |

## 1. Setup

```toml
[dependencies]
cpui = "0.3.0"
cpui-notify = "0.3.0"
```

Create one `Notifications` with the waker from `ui.waker()` and keep it in the application. The
waker requests a frame when a notification is clicked. Creating it can fail, for example on Linux
without a notification server, so keep the error to explain why notifications are missing:

```rust,no_run
use cpui::{App, Options, Ui};
use cpui_notify::{Error, Notification, Notifications};

#[derive(Default)]
struct Console {
    notifications: Option<Result<Notifications, Error>>,
}

impl App for Console {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let waker = ui.waker();
        let notifications =
            self.notifications.get_or_insert_with(|| Notifications::new("Console", waker));
        let Ok(notifications) = notifications else {
            return;
        };
        if ui.button("Ask for approval").clicked() {
            let notification = Notification::new("Approval needed").body("Run the migration?");
            let _ = notifications.send("task-42", notification);
        }
        for _key in notifications.clicked() {
            ui.focus_window();
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("Console"), Console::default())
}
```

The first argument of `Notifications::new` is the application's name, which Windows and Linux
show on each notification. macOS and iOS show the bundle's name instead.

`Notifications` can be shared between threads with `Arc`, so a background task can send its own
notification when it starts waiting.

## 2. Sending, replacing and removing

A notification has a title and an optional body, and is sent under a key chosen by the
application, such as the id of the task that waits:

```rust,no_run
# use cpui_notify::{Notification, Notifications};
# let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
let notification = Notification::new("Review requested").body("src/main.rs, 12 lines");
notifications.send("review-7", notification)?;

// Sending under the same key replaces the notification shown.
let notification = Notification::new("Review requested").body("src/main.rs, 30 lines");
notifications.send("review-7", notification)?;

// Answered in the window: the notification is no longer needed.
notifications.remove("review-7");
# Ok::<(), cpui_notify::Error>(())
```

- Keys are strings so that they can pass through the system, which stores them with the
  notification, and `clicked()` returns them exactly as sent. Keep them short: Windows replaces
  keys over 64 characters by a hash.
- `notifications.clear()` removes all notifications of the application. On Linux, only those
  sent through this `Notifications` are known.
- Notifications stay after the application quits, until the user or the system removes them.
  Call `clear()` before quitting to take them back.
- `Notification::silent(true)` shows a notification without the system's sound.

## 3. Clicks

`notifications.clicked()` returns the keys of the notifications clicked since the last call. Call
it every frame and bring the window forward with `ui.focus_window()`:

```rust,no_run
# use cpui_notify::Notifications;
# let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
# let mut open_task: Option<String> = None;
# cpui::doctest::show(move |ui| {
for key in notifications.clicked() {
    ui.focus_window();
    open_task = Some(key);
}
# });
```

Clicks reach the application while it runs. After it quits:

- On macOS and iOS, clicking a notification starts the application, but the click is not
  reliably reported.
- On Windows, clicking does nothing: an application without a COM activator cannot be started
  by a notification.
- On Linux, clicking does nothing.

## 4. Permission

`notifications.permission()` returns `Permission::Granted`, `Permission::Denied` or
`Permission::Undetermined`:

- macOS and iOS ask the user once. `notifications.request_permission()` asks; the answer arrives
  later, when the waker requests a frame and `permission()` returns it. Without it, the first
  `send` asks and shows the notification once allowed. On macOS, the state reads as denied as
  soon as the question is shown, until the user allows notifications in the question or in
  System Settings.
- On Windows the user can turn the application's notifications off in Settings, which reads as
  denied. Windows does not ask.
- Linux has no permission; the state is always granted.

While notifications are denied, `send` returns `Error::Denied`, which the application can show
with a hint to the system settings. Nothing panics.

```rust,no_run
# use cpui_notify::{Notifications, Permission};
# let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
# cpui::doctest::show(move |ui| {
match notifications.permission() {
    Permission::Undetermined => {
        if ui.button("Notify me when approval is needed").clicked() {
            notifications.request_permission();
        }
    }
    Permission::Denied => {
        ui.text("Notifications are off. Turn them on in the system settings.").muted();
    }
    _ => {}
}
# });
```

## 5. While the application is in front

By default, a notification is not shown while the application is in front: the window already
shows what the notification would say, and a banner would interrupt the user to repeat it.
`Notification::show_in_front(true)` shows it anyway, for news the window does not show.

- macOS and iOS ask the application each time; without `show_in_front` the notification is
  neither shown nor kept in the notification center.
- On Windows, the notification is not sent while a window of the process is in the foreground.
- Linux notification servers decide for themselves whether to show it.

## 6. Platforms

### macOS

Notifications need an app bundle with a bundle identifier: macOS identifies the application by
it and stores its permission under it. A program started from `cargo run` has none, so
`Notifications::new` returns `Error::NotBundled`. A packaged application has one; see
[Distribution](distribution.md#3-macos), where `identifier` in the cargo-packager configuration
becomes the bundle identifier.

During development, a minimal bundle is enough. This runs the crate's example:

```sh
cargo build -p cpui-notify --example notify
mkdir -p target/Notify.app/Contents/MacOS
cp target/debug/examples/notify target/Notify.app/Contents/MacOS/
cat > target/Notify.app/Contents/Info.plist <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>dev.example.notify</string>
    <key>CFBundleName</key>
    <string>Notify</string>
    <key>CFBundleExecutable</key>
    <string>notify</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
</dict>
</plist>
EOF
codesign --force --sign - target/Notify.app
open target/Notify.app
```

`codesign --sign -` signs the bundle without a certificate, which is enough on the machine that
built it. Keep the bundle out of temporary directories such as `/tmp`: the system refuses
notifications from a bundle that Launch Services does not know, and `send` then returns
`Error::System` with its message.

### iOS

An iOS app always runs from a bundle, so only the permission applies. Notifications work as on
macOS.

### Windows

Toasts need an AppUserModelID, the id by which Windows groups an application's windows and
notifications. If the application set one for its process in `main`, before `cpui::run`,
notifications use it; otherwise the id is made from the executable's name.
`Notifications::new` registers the id for the current user under
`HKCU\Software\Classes\AppUserModelId\<id>`, with the name passed to it as the display name, so
no Start menu shortcut is needed. The entry stays after the application is uninstalled; an
installer can remove it.

### Linux

Notifications are sent to the notification server on the session bus. Desktop environments
provide one; with a bare window manager, install a standalone notification server. Without a
session bus or a server, `Notifications::new` returns `Error::Unavailable`. Servers differ in how
long they show a notification and whether they keep it afterwards.

The session bus is reached through `zbus`, which every CPUI program on Linux already includes
for accessibility. Sending does not wait for the bus: a background thread makes the calls in
order. Text loses any NUL characters, which the bus does not carry, and is cut after 64 KiB.
Clicks count only when they come from the server that owns the notification service. Once the
connection to the bus is lost, `send` returns `Error::Unavailable`.

### Android and the web

`Notifications::new` returns `Error::Unsupported`. Apps for these platforms can leave the
feature out.

## 7. The example

The crate's example sends a notification five seconds after a click, leaving time to switch to
another application, and brings its window forward when the notification is clicked:

```sh
cargo run -p cpui-notify --example notify
```

On macOS, run it from a bundle as shown above.
