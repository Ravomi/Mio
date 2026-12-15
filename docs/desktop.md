# Desktop integration

English | [简体中文](zh-CN/desktop.md)

The optional `cpui-desktop` crate gives a desktop program what the system offers beyond a window.
It is for applications that keep one window for any number of launches: an editor that opens a
second file in the window already there, or a tool that comes forward when started again, or one
that waits in the tray for a key or a click.

| Feature | What it does |
|---|---|
| `SingleInstance` | Keeps an application to one running process, and hands the arguments of a later launch to it |
| `GlobalShortcuts` | Registers keys that work whichever application has the keyboard |
| `Tray` | An icon in the menu bar or notification area, with a tooltip and a menu |

| Platform | How the running instance is found | Requirements |
|---|---|---|
| macOS, Linux and BSD | A lock on a file and a Unix socket, in the user's own directory | None |
| Windows | A named pipe that other users cannot write to | None |
| Android, iOS, the web | Not needed: the system runs one instance, and `acquire` always holds it | None |

| Platform | How a shortcut is registered | Requirements |
|---|---|---|
| macOS | Carbon hot keys | None; made on the main thread |
| Windows | `RegisterHotKey` | An interactive desktop session |
| Linux and BSD, X11 | A grab of the key on the X server | None |
| Linux and BSD, Wayland | The desktop portal's global shortcuts | A desktop whose portal has them |
| Android, iOS, the web | Not available: `GlobalShortcuts::new` gives `Error::Unavailable` | |

| Platform | Where the icon is | Requirements |
|---|---|---|
| macOS | An `NSStatusItem` in the menu bar, with an `NSMenu` | None; made on the main thread |
| Windows | The notification area | An interactive desktop session |
| Linux and BSD | A `StatusNotifierItem` and a `dbusmenu` on the session bus | A panel that hosts status icons; GNOME needs an extension |
| Android, iOS, the web | Not available: `Tray::new` gives `Error::Unavailable` | |

## 1. Setup

```toml
[dependencies]
cpui = "0.3.0"
cpui-desktop = "0.3.0"
```

## 2. One instance

Call `SingleInstance::acquire` first in `main`, with a name for the application. It either makes
this process the instance, or hands this launch's arguments to the instance that is, and tells
which:

```rust,no_run
use cpui::{App, AppControl, Options, Ui, Window};
use cpui_desktop::{Acquired, SingleInstance};

struct Notes {
    instance: SingleInstance,
    opened: Vec<String>,
}

impl App for Notes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        for path in &self.opened {
            ui.text(path);
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.instance.wake_with(app.waker());
        for activation in self.instance.activations() {
            let paths = activation.args().iter().map(|arg| arg.to_string_lossy());
            self.opened.extend(paths.map(String::from));
            app.focus_window(Window::MAIN);
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    let instance = match SingleInstance::acquire("com.example.notes") {
        Ok(Acquired::Held(instance)) => instance,
        // Another instance runs and has the arguments: nothing left to do here.
        Ok(Acquired::Forwarded) => return Ok(()),
        Err(error) => panic!("cannot tell whether another instance runs: {error}"),
    };
    cpui::run(Options::new("Notes"), Notes { instance, opened: Vec::new() })
}
```

- The name identifies the application, so every launch of it must use the same one, and no other
  application may. Reverse a domain you own, as in `com.example.notes`. The name is the user's:
  another user running the application is another instance.
- Call `acquire` before anything opens a window, so that a launch that is turned away leaves no
  trace. Keep the `SingleInstance` for as long as the program runs: dropping it lets the next
  launch take its place.
- To restart the application, drop the `SingleInstance` before starting the new process, as
  below. Started sooner, the new process finds the old one still holding the name, hands its
  arguments over to it and exits, and the application is gone once the old one quits.
- The system takes the claim back when the process ends, however it ends. A crash leaves nothing
  that stops the next launch.

A restart:

```rust,no_run
use cpui::AppControl;
use cpui_desktop::SingleInstance;

fn restart(app: &mut AppControl<'_>, instance: &mut Option<SingleInstance>) -> std::io::Result<()> {
    // Let go of the name first: the new process would hand its arguments to this one and exit.
    drop(instance.take());
    let program = std::env::current_exe()?;
    std::process::Command::new(program).args(std::env::args_os().skip(1)).spawn()?;
    app.quit();
    Ok(())
}
```

## 3. What a later launch hands over

A launch that finds an instance running sends it the arguments it was started with, without the
program's own name, and the directory it was started in. The instance reads them in
`App::update`, which runs when `wake_with`'s waker is woken:

- `instance.wake_with(app.waker())` may be called on every run of `update`: the first waker is
  kept. Without it, nothing wakes `update` when a launch arrives, and it is read only when
  something else runs it.
- `instance.activations()` returns the launches since the last call, oldest first, each as an
  `Activation` with `args()` and `cwd()`. Those that arrived before the first `wake_with` are
  returned too.
- A path among the arguments is relative to `cwd()`: join them before opening, as
  `activation.cwd().join(arg)`, which leaves an absolute path as it is.
- Arguments are kept as the system holds them, so a file name that is not UTF-8 arrives intact.

An application that takes options as well as files can hand over only the files, with
`SingleInstance::acquire_with(name, files)` in place of `acquire(name)`.

Bringing the window forward is the application's: call `app.focus_window(Window::MAIN)` as above,
which also shows a window the application hid, as one in the tray. On Windows, the launch lets
the instance come to the front, which the system otherwise refuses to a process that has not had
the user's last input.

## 4. When the instance cannot be told

`acquire` returns an error in two cases, and the application decides whether to run anyway:

- `Error::Unavailable` when the system gives no place to keep the claim: no directory the user
  can write to, or a pipe the system refuses.
- `Error::Unreachable` when an instance holds the name but did not take the arguments: it did
  not answer within a few seconds, as one that hangs, or it runs elevated on Windows and this
  launch does not.

Running on loses the guarantee of one instance, which is better for most applications than not
starting. Show the error in the window, or in the log.

## 5. Global shortcuts

`GlobalShortcuts` registers keys that work whichever application has the keyboard, such as one
that brings a window forward from the tray. Make it once, keep it for as long as the program
runs, and read what it reports in `App::update`, as for a single instance:

```rust,no_run
use cpui::{App, AppControl, Options, Shortcut, Ui, Window};
use cpui_desktop::{Event, GlobalShortcuts};

struct Launcher(GlobalShortcuts);

impl App for Launcher {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("Press Ctrl+Shift+Space in any application.");
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.0.wake_with(app.waker());
        for event in self.0.events() {
            if let Event::Pressed(_) = event {
                app.focus_window(Window::MAIN);
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shortcuts = GlobalShortcuts::new("com.example.Launcher")?;
    let summon = Shortcut::parse("mod-shift-space").unwrap();
    shortcuts.register(summon, "Bring the launcher forward")?;
    cpui::run(Options::new("Launcher").app_id("com.example.Launcher"), Launcher(shortcuts))?;
    Ok(())
}
```

- A shortcut is the `Shortcut` that `cpui` uses for menus, as in `Shortcut::parse("mod-shift-space")`.
  `mod` is Command on macOS and Control elsewhere; `cmd` is for macOS only.
- The key is a letter, a digit, one of `` `-=[]\;',./ ``, or Backspace, Delete, Insert, an arrow,
  Home, End, Enter, Tab, Space, Escape, PageUp, PageDown or F1 to F12. A letter or digit is the one
  the keyboard layout in use types without a modifier. Any other key gives `Error::Unsupported`.
- `register(shortcut, description)` gives `Error::Taken` when another application, or this one,
  holds the shortcut. `description` says what it does, and only Wayland shows it to the user.
- `events()` gives an `Event::Pressed(shortcut)` for each press, whichever application had the
  keyboard. Holding the keys does not repeat it, and there is no event for the release, since
  Windows has none.
- `unregister(shortcut)` frees one shortcut, and dropping the `GlobalShortcuts` frees all.
- The system handles some shortcuts before any application sees them, and `register` may accept
  those without them ever arriving, such as Ctrl+Alt+F1 to F12 on Linux, which switch to a console.

`GlobalShortcuts::new` gives `Error::Unavailable` with the reason where the system has no way to
register a shortcut: a Wayland desktop whose portal has no global shortcuts, no display server,
a thread that is not the main one on macOS, and Android, iOS and the web.

### On Wayland

The desktop owns the keys there. It binds the shortcuts through the portal, may ask the user, who
can choose another key or none, and does not say so before `register` returns. A shortcut it turns
down comes as `Event::Rejected(shortcut)`, and is free to register again. The key the user chose
may not be the one the application asked for, so an application that shows its shortcut should
send the user to the desktop's settings to see it.

The portal knows an application by its id, which is the `app_id` given to `GlobalShortcuts::new`
and to `Options::app_id`, and which must be the name of the application's desktop file without
`.desktop`, such as `com.example.Launcher.desktop`. The file has to be installed where the desktop
finds it, in `~/.local/share/applications` or `/usr/share/applications` for a program that is not
in a sandbox. Without it, newer portals refuse the application, and each shortcut comes as
`Event::Rejected`.

## 6. Tray icon

A `Tray` is an icon in the menu bar or the notification area, for a program that keeps running
without its window, or hides it. Make it in `App::update`, where the event loop runs, keep it for
as long as the icon should stay, and read what the user does with it there. A program with no
window to start with begins with `cpui::run_in_background`, and opens its windows from the icon:

```rust,no_run
use cpui::{App, AppControl, Bitmap, Options, Ui, Window};
use cpui_desktop::{Tray, TrayEvent, TrayItem, TrayMenu};

fn icon() -> Bitmap {
    // A blue square: an application loads its own icon, with `Bitmap::from_png`.
    Bitmap::from_rgba(32, 32, [37, 99, 235, 255].repeat(32 * 32)).expect("32 × 32 pixels")
}

#[derive(Default)]
struct Notes {
    tray: Option<Tray>,
    tried: bool,
}

impl App for Notes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("Notes");
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        if !self.tried {
            self.tried = true;
            match Tray::new("com.example.Notes", &icon()) {
                Ok(tray) => {
                    tray.wake_with(app.waker());
                    tray.set_tooltip("Notes");
                    tray.set_menu(
                        &TrayMenu::new()
                            .item(TrayItem::new("open", "Open Notes"))
                            .separator()
                            .item(TrayItem::new("quit", "Quit")),
                    );
                    self.tray = Some(tray);
                }
                // No place for an icon: show the window instead.
                Err(_) => app.open_window(Window::MAIN, Options::new("Notes")),
            }
        }
        let events: Vec<_> = self.tray.iter().flat_map(Tray::events).collect();
        for event in events {
            match event {
                TrayEvent::Clicked => app.open_window(Window::MAIN, Options::new("Notes")),
                TrayEvent::Menu(id) if id == "open" => {
                    app.open_window(Window::MAIN, Options::new("Notes"));
                }
                TrayEvent::Menu(id) if id == "quit" => app.quit(),
                _ => {}
            }
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run_in_background(Options::new("Notes"), Notes::default())
}
```

- The icon is a `Bitmap`, as for `Options::icon`. It is drawn as large as the system asks for, 16
  to 32 pixels, so give it at least 32 × 32. `tray.set_icon(&bitmap)` changes it.
- On macOS an icon of black and transparent pixels alone is a template image, which the menu bar
  draws in the color it needs: white on a dark bar. Any other icon is drawn as it is.
- `set_tooltip(text)` sets the text that shows when the pointer rests on the icon.
- `set_menu(&menu)` sets the menu, which the system draws. A `TrayMenu` holds items, separators
  and submenus, and an item is made with an id, which comes back in `TrayEvent::Menu(id)` when the
  user picks it. An item can have a check mark with `.checked(bool)`, and be grayed out with
  `.disabled(true)`. Nothing is toggled by a pick: to change what an item shows, set a new menu.
- `events()` gives each `TrayEvent::Clicked` and `TrayEvent::Menu(id)`, and `wake_with` has
  `App::update` run when one comes, as for the other features.
- Dropping the `Tray` takes the icon away.

`Tray::new` gives `Error::Unavailable` with the reason where there is no place for the icon: a
process with no interactive desktop on Windows, a Linux desktop with no panel that hosts status
icons, a thread that is not the main one on macOS, and Android, iOS and the web. A program that
is nothing without its icon, as one with no window, should show a window or say so then.

### What a click does

Each system has its own idea of what a click on the icon is for, and `Tray` follows it:

| Platform | A click | A right click |
|---|---|---|
| macOS | Opens the menu, and is no `Clicked`; with no menu, it is `Clicked` | Opens the menu |
| Windows | `Clicked`, also when the icon is chosen with the keyboard | Opens the menu |
| Linux, Plasma and other panels | `Clicked` | Opens the menu |
| Linux, GNOME | Opens the menu; a double click is `Clicked` | Opens the menu |

So a program that opens its window on `Clicked` also has an item for it in the menu, which is
the only way in on macOS and GNOME, and does not leave the user with no way in where a click does
something else.

## 7. Platforms

### macOS

Opening an application again from Finder or the Dock brings the running one forward without
starting a second process, so `SingleInstance` matters for programs started from a terminal, a
script or a file manager that runs the executable. Files opened with "Open With" or dropped on
the Dock icon reach the application as system events, not as arguments, and are not reported
here.

Shortcuts are the system's hot keys, which need no permission from the user. A shortcut belongs
to the layout in use: the letter a key types changes with the layout, and the key is looked up
again for each `register`. `GlobalShortcuts::new` must be called from the main thread, as
`cpui::run` must.

The icon is an `NSStatusItem`, which `Tray::new` makes on the main thread once the event loop
runs, so in `App::update`. The menu bar may hide it when it has no room, as under the notch, or
when the user turns it off in System Settings, and there is no way to ask whether it shows. An
application that has no other way in should keep one that is easy to reach, such as an item in
its Dock menu.

### Windows

The pipe's name includes the user's name, and the pipe refuses other machines. It has the
system's default access, which lets other users read it but not write to it; administrators and
the system itself can write to it.

An elevated instance does not take a launch that is not elevated, even from the same user: that
launch gets `Error::Unreachable`, and a person must close one of the two. The other way round
works, an elevated launch hands over to a normal instance. Letting a normal process send
arguments to an elevated one would cross the boundary the elevation is for.

Pipe names are shared by every user of the machine. On a machine several people use at once,
another user can open the pipe, which holds up a launch for a few seconds, or make a pipe of the
same name before the application starts, which a launch then hands its arguments to. The
single instance guards against starting twice, not against another user of the same machine.

Shortcuts are hot keys, which the system keeps for the user's desktop. `GlobalShortcuts::new`
gives `Error::Unavailable` in a process that has none, such as a service, which has no
interactive window station.

The icon is in the notification area, where Windows may put a new icon in the overflow at first
and leaves it to the user to move it into view. An application can neither do that nor tell
whether it has been done, so it should not rely on the icon being seen. The icon is added again
when Explorer restarts. The menu is the system's own, in the colors the system gives a menu.

### Linux and BSD

The files are in `$XDG_RUNTIME_DIR`, which the system makes for each user, or else in a
directory `cpui-<user id>` in the temporary directory, which is made readable by the user alone.
Either is refused if it is not the user's, or if others can enter it. A lock file stays in it
after the process ends; it is empty, and the next launch uses it again.

On Wayland a window takes focus only from the user's own action, so `app.focus_window` there asks
for attention, as a flash in the task bar, and does not bring the window forward.

Shortcuts are grabbed from the X server on X11, so they work on a desktop that runs it, and
through the portal on Wayland, as above, where they work only if the desktop's portal has global
shortcuts, which the wlroots portal does not. A grab ignores
Caps Lock, Num Lock and Scroll Lock, so the shortcut works with them on.

The icon is a `StatusNotifierItem` with a `dbusmenu`, which the desktop's panel draws, on Wayland
and X11 alike. The panels that host status icons show it, such as those of KDE Plasma, Cinnamon,
XFCE and Waybar. GNOME has none without its AppIndicator extension, and `Tray::new` then gives
`Error::Unavailable`. A panel that restarts, as the
shell does, is told of the icon again. The panel draws the menu, so its look and its keys are
the desktop's. The tooltip is the panel's too, and not every panel shows one.
