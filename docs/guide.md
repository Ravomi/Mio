# Getting started with CPUI

English | [简体中文](zh-CN/guide.md)

This guide covers building a CPUI app from an empty project and the rules that govern how an
interface is written. The API documentation (`cargo doc -p cpui --open`) describes every widget
with an example. Layout is covered in [`layout.md`](layout.md), theming in
[`theming.md`](theming.md) and custom widgets in [`widgets.md`](widgets.md).

## 1. Setup

CPUI requires Rust 1.89 or later. Add it to your project's dependencies:

```toml
[dependencies]
cpui = "0.3.0"
```

Optional features add capabilities that not every application needs:

| Feature | Adds | Size |
|---|---|---|
| `jpeg` | `Bitmap::from_jpeg` for JPEG images | small |
| `webp` | `Bitmap::from_webp` for WebP images | small |
| `i18n` | Fluent translations with `t!`; see [Internationalization](i18n.md) | about 0.1 MB |
| `word-break` | Line breaking between words in Thai, Lao, Khmer and Myanmar | about 1.1 MB |

```toml
[dependencies]
cpui = { version = "0.3.0", features = ["jpeg", "i18n"] }
```

## 2. A first window

An app is a type that implements `App`. Its fields hold the app's data, and its `ui` method
describes the interface.

```rust,no_run
use cpui::{App, Options, Ui};

#[derive(Default)]
struct Counter {
    count: u32,
}

impl App for Counter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().p(24).gap(12).children(|ui| {
            ui.heading(format_args!("Clicked {} times", self.count));
            if ui.button("Add one").primary().clicked() {
                self.count += 1;
            }
        });
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("Counter").size(360, 200), Counter::default())
}
```

`cpui::run` opens the window and runs until it closes. `Options` sets the window's title,
size, minimum size, icon, appearance and fonts.

## 3. How the interface updates

CPUI has no widget objects to create, store and destroy. Each call to `ui` describes the entire
interface. The framework lays it out and redraws only the parts that differ from the previous
frame. This model is called immediate mode.

The following three rules apply:

1. **The app owns the state.** The text of an input and the state of a switch are fields of your
   struct, passed to widgets as `&mut`. A changed field appears in the next frame.
2. **Frames are drawn only when needed.** `ui` runs on input, on window resize, while a
   transition is running, and when a delayed tooltip is due. An idle app draws nothing. To request
   a frame from a background thread, use a `Waker` (section 8). For continuous animation, call
   `ui.request_repaint()`; to draw again once a delay has passed, as a clock does,
   `ui.request_repaint_after(delay)`.
3. **`ui` may run twice per frame.** If a frame handles input or its layout changes, the
   framework runs `ui` again before presenting the frame, so the frame reflects the latest state.
   Interaction results are reported only on the first run, so the code in
   `if ui.button(…).clicked() { … }` runs once. Other code in `ui` may run twice, so do not count
   or accumulate anything there that is unrelated to interaction.

## 4. Declaring widgets

Each widget is created by a method on `ui`, followed by chained settings. The widget is placed in
the interface when a result is read from it or when the statement ends:

```rust
use cpui::{IconName, Ui};

fn toolbar(ui: &mut Ui<'_>, name: &mut String, saved: &mut bool) {
    ui.text("Name").muted();
    ui.text_input(name).placeholder("Untitled");
    let save = ui.button("Save").icon(IconName::Check).primary();
    if save.disabled(name.is_empty()).clicked() {
        *saved = true;
    }
    ui.button("Help").ghost().tooltip("Opens the manual");
}
```

The following results are available on the widget and on its `Response`:

| Method | Meaning |
|---|---|
| `clicked()` | A click completed this frame, or Space or Enter activated the focused widget |
| `double_clicked()` | The click that completed this frame is a double click |
| `clicks()` | How many clicks in a row the click that completed this frame makes, such as 3 for a triple click; 0 without a click |
| `secondary_clicked()` | The secondary (right) button was pressed this frame; on touch screens, a long press |
| `middle_clicked()` | A middle-button click completed this frame: pressed and released on the widget |
| `hovered()`, `pressed()` | The mouse pointer is over the widget, which a touch never makes true; the primary button is held on it, or a finger rests on it (`pressed` only on `Response`) |
| `changed()` | The widget's value changed this frame (inputs, checkboxes, sliders and so on) |
| `submitted()` | Enter was pressed in a single-line text input |
| `lost_focus()` | The keyboard left the widget this frame: the moment to check or keep what was typed |
| `released()` | A press on the widget ended this frame, wherever the pointer was, as at the end of dragging a slider |
| `response()` | Places the widget and returns its `Response`, for reading several results or `rect()`, the widget's position after the previous frame's layout |

This placement model has three consequences:

- A widget borrows `ui` until it is placed, so declare it in a single statement. To use it
  afterwards, store `.response()` in a variable.
- A closure that only declares widgets must have a block body: `|ui| { ui.text("…"); }`. A closure
  cannot return a widget that borrows its own parameter. The same applies to `match` arms that
  declare widgets of different types.
- `format_args!` is accepted wherever text is expected. The text is copied when the widget is
  created.

### Text in several styles

`ui.rich_text` lays out one paragraph made of runs, each with its own style: `text`, `bold`,
`italic`, `code`, a `link` or a `tag`, whose settings combine, as in `t.bold("now").italic()`.
The runs wrap together as plain text does, and `selectable()` selects and copies them as plain
text. Your application turns its own markup, such as Markdown, into runs.

Links and tags take a key of your choice. They are reached with Tab and activated with Enter or
Space, and screen readers list them as links. `clicked_key()` returns the key of the one clicked:

```rust
use cpui::Ui;

#[derive(Clone, Copy)]
enum Target {
    User(u32),
    Plan,
}

fn message(ui: &mut Ui<'_>) -> Option<Target> {
    ui.rich_text(|t| {
        t.text("Assigned to ");
        t.tag("@alice", Target::User(7));
        t.text(". See ");
        t.link("the plan", Target::Plan);
        t.text(" and run ");
        t.code("cargo test");
        t.text(".");
    })
    .selectable()
    .clicked_key()
}
```

`middle_clicked_key()` returns the key of the one clicked with the middle button, such as to open
it in a new tab. `key_with_response()` returns the key of either with the paragraph's `Response`,
whose `clicked()` tells a click from a middle click. A trackpad has no middle button, so also open
in a new tab on a click while `ui.input().command` is held (⌘ on macOS, Ctrl elsewhere), as
browsers do.

A paragraph without links or tags names any key type, such as `ui.rich_text::<()>(…)`. All runs
of a paragraph share its size, set with `text_size` or `text_sm`.

## 5. Values and widgets

Form widgets take the value they edit as `&mut`. When the user changes it, the widget writes the
new value before returning. Use `changed()` to react to the change:

```rust
use cpui::{Appearance, Ui};

fn settings(ui: &mut Ui<'_>, volume: &mut f32, muted: &mut bool, look: &mut Appearance) {
    ui.checkbox(muted, "Mute");
    if ui.slider(volume, 0.0..=1.0).disabled(*muted).changed() {
        // Hand the new volume to the player.
    }
    let looks = [
        (Appearance::System, "System"),
        (Appearance::Light, "Light"),
        (Appearance::Dark, "Dark"),
    ];
    if ui.select(look, &looks).changed() {
        ui.set_appearance(*look);
    }
}
```

| Widget | Method |
|---|---|
| Text | `text`, `heading`, `title`; `rich_text` for several styles, links and tags in one paragraph |
| Button | `button`, with `primary`, `outline`, `ghost`, `danger`, `link`, `small`, `large`, `icon`, `loading` |
| Checkbox, radio button, switch, toggle | `checkbox(&mut bool, …)`, `radio(&mut V, value, …)`, `radio_group(&mut V)` for a named set of them, `switch(&mut bool, …)`, `toggle(&mut bool, …)`, `toggle_group(&mut Option<V>)`, `segmented(&mut V)` for exactly one of a few |
| Text input | `text_input(&mut String)`, with `placeholder`, `multiline`, `autofocus`; `max_rows` lets a multiline one grow with its text, `h_fill` makes it take the remaining height, as in an editor, `no_wrap` keeps its lines whole and `mono` sets the monospace font, for code and logs |
| Number input, slider | `number_input(&mut N, range)`, `slider(&mut N, range)`, `range_slider(&mut N, &mut N, range)`, where `N` is any integer type, `f32` or `f64` |
| Select, tabs | `select(&mut V, &[(value, text)])`, `combobox(&mut V, &[(value, text)])` that filters as you type, `multi_combobox(&mut Vec<V>, &[(value, text)])` for multiple selection, `creatable(&mut Option<String>)` on both for options the user types, `tabs(&mut V, &[(value, text)])`, `closable` for open files, scrolling across where they do not fit |
| Dates and times | `calendar(&mut Option<Date>)`, `date_picker(&mut Option<Date>)`; for a range of days, `calendar_range(&mut Option<(Date, Date)>)`, `date_range_picker(&mut Option<(Date, Date)>)`; `time_input(&mut Option<Time>)`, with `min`, `max` and `step` in minutes, on the 12-hour clock where the locale uses it |
| Navigation | `sidebar_item(&mut V, value, …)`, `sidebar_label` |
| Table | `table(&columns, rows)`, with each row declared in `show` |
| Pagination | `pagination(&mut page, pages)`, with `siblings(n)` for the pages either side and `simple()` for just the page and count |
| Steps | `steps(current).children(…)` declares each `item("Account")`, with `description`, `icon` and `failed`; those before `current` show a check mark, and `vertical()` stacks them |
| Breadcrumb | `breadcrumb().children(…)` declares `item("Home")`, a link back up the path whose `.clicked()` is reported, and `current("Inbox")`, the page itself, last |
| Reorderable list | `reorderable(&mut [T], key)`, with `row`, `gap` and `w_fill`: items move by a drag, or by Alt with an arrow key |
| Status | `progress`, with `None` while the length of the work is unknown, `badge` and `alert` (`closable` adds a close button to either, and `closed` tells when it is pressed), `spinner`, `kbd`, `empty`, `toast` |
| Form | `field` with `description`, `error` and `required`; `form` |
| Popups | `popover`, `hover_card`, `dropdown_menu`, `context_menu`, `menu_item`, `submenu`, `dialog`, `drawer`, `alert_dialog` |
| Floating panel | `floating_panel(&mut (x, y))`, a panel the user moves by its title bar; `resizable` adds resizing by its edges, `closable` a close button |
| Menu bar | `menu_bar`, `menu`, with `menu_item`, `submenu`, `menu_separator`, `menu_label` |
| Groups | `card`, `collapsible`, `accordion`, `separator`, `vertical_separator` |
| Image, icon | `image`, `icon`; the `icon` of a button, menu item or other widget takes an `IconName` or a `&Bitmap` |
| Custom drawing | `canvas`, `custom_area` |
| Containers | `row`, `column`, `flow`, `grid`, `scroll`, `container`, `overlay`, `list` |

`disabled(true)` disables a widget. On a container, it disables all of its contents. Single
choices are disabled with `disabled_options` on selects and comboboxes, `disabled_tabs` on tabs,
and `disabled_dates` and `disabled_weekdays` on calendars and date pickers.

If the bound value is borrowed elsewhere at the same time, bind a local copy and write it back
afterwards:

```rust
use cpui::{TableColumn, Ui};

struct Folder {
    names: Vec<String>,
    selected: Option<usize>,
}

impl Folder {
    fn first(&self) -> Option<&String> {
        self.names.first()
    }

    fn listing(&mut self, ui: &mut Ui<'_>) {
        let mut selected = self.selected;
        let first = self.first();
        ui.text(format_args!("First: {}", first.map_or("none", String::as_str)));
        let columns = [TableColumn::new("Name")];
        ui.table(&columns, self.names.len()).selected(&mut selected).show(|row, i| {
            row.text(&self.names[i]);
        });
        self.selected = selected;
    }
}
```

To write a custom widget, implement `Widget` and place it with `ui.add`. Like built-in widgets,
it supports tooltips and the disabled state and provides the same results. See
[`widgets.md`](widgets.md):

```rust
use cpui::{Response, Ui, Widget};

struct Tag(&'static str);

impl Widget for Tag {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        ui.button(self.0).outline().small().response()
    }
}

fn tags(ui: &mut Ui<'_>) {
    ui.flow().gap(8).children(|ui| {
        ui.add(Tag("Draft")).tooltip("Not published yet");
        ui.add(Tag("Archived"));
    });
}
```

### Checking a form

The value is the app's own, and so is the check: compute a field's problem from it every frame and
hand it to `Field::error`. Show the problem only once the user has tried to submit. A message that
appears when the user leaves a field moves what is below it, which can take the submit button from
under the pointer and lose the click. `Ui::focus` sends the keyboard to the field with the problem.

```rust
use cpui::Ui;

fn rename(ui: &mut Ui<'_>, name: &mut String, tried: &mut bool) {
    let problem = name.trim().is_empty().then_some("Enter a name.");
    let field = ui
        .field("Name")
        .required()
        .when_some(problem.filter(|_| *tried), |f, p| f.error(p))
        .children(|ui| ui.text_input(name).response());
    if ui.button("Save").primary().clicked() {
        *tried = true;
        if problem.is_some() {
            ui.focus(&field);
        } else {
            // Save the name.
        }
    }
}
```

## 6. Lists and ids

Every widget has an id. The framework uses it to match a widget with the same widget in the
previous frame, and stores focus, caret and scroll positions by id. An id is derived from the
widget's kind and its position among siblings of the same kind, so conditionally showing a text
does not affect the input that follows it.

If list items can be added, removed or reordered, give each item a stable key with `ui.key`.
Without keys, deleting an item moves the focus and caret of the following items onto their
neighbors:

```rust
use cpui::Ui;

struct Todo {
    id: u64,
    text: String,
}

fn todos(ui: &mut Ui<'_>, todos: &mut Vec<Todo>) {
    let mut removed = None;
    for todo in todos.iter_mut() {
        ui.key(todo.id, |ui| {
            ui.row().gap(8).children(|ui| {
                ui.text_input(&mut todo.text).placeholder("To do");
                if ui.button("Delete").clicked() {
                    removed = Some(todo.id);
                }
            });
        });
    }
    if let Some(id) = removed {
        todos.retain(|todo| todo.id != id);
    }
}
```

For many rows, use `ui.list`. It builds, lays out and draws only the visible rows, so 100,000
rows cost the same as 100. Rows have one height unless `estimated_row_height` lets each take its
own.

```rust
use cpui::Ui;

fn log(ui: &mut Ui<'_>, lines: &[String]) {
    ui.list(lines.len()).row_height(24).fill().show(|ui, row| {
        ui.text(&lines[row]).mono();
    });
}
```

A list or a table shows the rows it is given, so filtering them is the app's: keep the rows that
match, and declare those. Work them out again when the query or the rows change, and once to
begin with.

```rust
use cpui::{TableColumn, Ui};

struct Files {
    names: Vec<String>,
    query: String,
    /// The rows that match the query.
    shown: Vec<usize>,
}

impl Files {
    /// Call when the query or the names change, and once to begin with.
    fn filter(&mut self) {
        let matches = |row: &usize| self.names[*row].contains(&self.query);
        self.shown.clear();
        self.shown.extend((0..self.names.len()).filter(matches));
    }

    fn listing(&mut self, ui: &mut Ui<'_>) {
        if ui.text_input(&mut self.query).placeholder("Filter").changed() {
            self.filter();
        }
        if self.shown.is_empty() {
            ui.empty("No matching files");
            return;
        }
        let columns = [TableColumn::new("Name")];
        ui.table(&columns, self.shown.len()).show(|row, i| {
            row.text(&self.names[self.shown[i]]);
        });
    }
}
```

To let the user reorder items, make each one a drag source and a drop target. A drag starts when
the mouse moves a few pixels with its button held, or from a long press on a touch screen. Escape
cancels it, `ui.drag_preview` shows content beside the pointer, and a drag near the edge of a
scroll area scrolls it. Drops reach targets in the window the drag started in; one outside the
window is taken with `ui.take_dropped_outside`, for opening a dragged tab in a window of its own.

```rust
use cpui::Ui;

fn tabs(ui: &mut Ui<'_>, tabs: &mut Vec<String>) {
    let mut moved = None;
    ui.row().gap(4).children(|ui| {
        for (i, title) in tabs.iter().enumerate() {
            let tab = ui.key(title, |ui| ui.button(title).ghost().response());
            ui.drag_source(&tab, || i);
            if let Some(from) = ui.drop_target::<usize>(&tab).drop() {
                moved = Some((from, i));
            }
        }
    });
    if let Some((from, to)) = moved {
        let tab = tabs.remove(from);
        tabs.insert(to, tab);
    }
}
```

## 7. Popups

The framework, not the app, tracks whether a popup is open, so the closure that declares a
popup's content can use `self` freely. Popovers and context menus open from the widget they
belong to. Dialogs are opened by a key that the app chooses:

```rust
use cpui::Ui;

fn clear(ui: &mut Ui<'_>, items: &mut Vec<String>) {
    if ui.button("Clear").danger().clicked() {
        ui.open_dialog("clear");
    }
    let confirmed = ui
        .alert_dialog("clear", "Clear the list?")
        .description("This cannot be undone.")
        .confirm("Clear")
        .danger()
        .confirmed();
    if confirmed {
        items.clear();
    }
}
```

| Popup | Opens | Closes |
|---|---|---|
| `popover(&trigger)`, placed with `.side(Side::Top)` and `.align(Align::Center)` | A click on the trigger | A press outside, Escape, a chosen menu item, `close_popover()` |
| `hover_card(&trigger)`, placed as a popover is | The pointer resting on the trigger, or keyboard focus on it | The pointer leaving the trigger and the card, Escape, a press outside |
| `dropdown_menu(&trigger)` | A press on the trigger; letting go on an item chooses it | A chosen item, a press on the trigger, a press outside, Escape |
| `context_menu(&target)` | A secondary click on the target | A chosen item, a press outside, Escape |
| `dialog(key)` | `open_dialog(key)` | `close_dialog(key)`, Escape, a click on the scrim |
| `alert_dialog(key, title)` | `open_dialog(key)` | Either button, Escape |

In a menu or a popover, `ui.submenu("Export").children(|ui| …)` declares a row that opens a menu
beside it: on hover, on a click, or with Right, Enter or Space. Left or Escape closes it, and
choosing an item closes every menu it is in. Crossing other rows on the way to an open submenu
keeps it open; resting on one for a moment gives way to that row.

Popups are drawn in overlays above the rest of the interface, so their containers do not clip
them. `ui.is_dialog_open(key)` reports whether a dialog is open, and `ui.dialog_dismissed(key)`
whether the user closed it this frame, with Escape, a click on the scrim or a cancel, as opposed to
the app's own `close_dialog`. A tooltip is a setting available
on every widget: `.tooltip("…")`. It shows while the pointer rests on the widget or the keyboard
focus is on it, and Escape closes it. By default it appears below the widget once the pointer has
rested on it for a tenth of a second;
`ui.tooltip_with(&response, "…").side(Side::Top).align(Align::Center).delay(Duration::from_millis(600))`
places it elsewhere and has it wait longer. Ending that with `.children(|ui| …)` shows content of
its own in place of the text, such as a title over a line that explains it; the text is still
what assistive technology reads.

A toast is a message shown at an edge of the window. Call `ui.toast` once when an event occurs;
the framework keeps the message visible for a few seconds. A toast can carry a button that
triggers an action (see section 10):

```rust
use cpui::Ui;

cpui::actions! {
    enum Command {
        Undo = "undo",
    }
}

fn delete(ui: &mut Ui<'_>, items: &mut Vec<String>, trash: &mut Vec<String>) {
    if ui.button("Delete").danger().clicked() {
        trash.extend(items.drain(..));
        ui.toast("Deleted").action("Undo", Command::Undo);
    }
    if ui.action(Command::Undo) {
        items.extend(trash.drain(..));
    }
}
```

To keep a toast visible until some work finishes, add `.persistent()`, give it a `.key(…)`, and
close it with `ui.close_toast(key)` when the work is done.

Toasts appear at the bottom right, the newest in front, with the two previous toasts visible
behind it. When the pointer is over the stack, the stack expands to show each toast in full.
`ui.set_toast_position(ToastPosition::TopCenter)` moves toasts to another of the six positions.
Toasts keep clear of the safe area and of an integrated title bar. For a bar the app draws itself,
such as a title bar in a window without decorations, `ui.set_toast_insets(edges)` keeps them clear
of it too, `edges` saying how far it reaches in from its edge.

## 8. Background work

Run slow work on another thread and send the result back through a channel. When the work
finishes, call `Waker::wake`; the framework then runs `ui` for a new frame.

```rust
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use cpui::{App, Ui};

#[derive(Default)]
struct Loader {
    pending: Option<Receiver<String>>,
    text: Option<String>,
}

impl App for Loader {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(text) = self.pending.as_ref().and_then(|r| r.try_recv().ok()) {
            self.text = Some(text);
            self.pending = None;
        }
        let loading = self.pending.is_some();
        if ui.button("Load").loading(loading).clicked() {
            let (sender, receiver) = channel();
            let waker = ui.waker();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                let _ = sender.send(String::from("Loaded"));
                waker.wake();
            });
            self.pending = Some(receiver);
        }
        match &self.text {
            Some(text) => ui.text(text),
            None => ui.text(if loading { "Loading…" } else { "Not loaded" }),
        };
    }
}
```

## 9. Custom drawing

`ui.canvas` provides a `Painter` for drawing rectangles, lines, circles, icons, text and paths
(`Path`, filled or stroked). Rectangles take one radius or one per corner, and rectangles and paths
fill with gradients of any number of `ColorStop`s. The closure runs immediately and records the drawing commands. If they match the previous frame's
commands, the canvas is not redrawn.

```rust
use cpui::{Sizing, Ui};

fn sparkline(ui: &mut Ui<'_>, values: &[f32]) {
    ui.canvas(Sizing::FILL, 48).paint(|p| {
        let (w, h) = p.size();
        let accent = p.theme().accent;
        let step = w / (values.len().max(2) - 1) as f32;
        for (i, pair) in values.windows(2).enumerate() {
            let from = (i as f32 * step, h * (1.0 - pair[0]));
            let to = ((i + 1) as f32 * step, h * (1.0 - pair[1]));
            p.line(from, to, 2.0, accent);
        }
    });
}
```

Use `ui.custom_area` for the full drawing API (bitmaps, polygons, clipping) or for large content.
Its content is drawn directly by `App::paint` through a `Frame`. See `Ui::custom_area` for an
example.
It is called only while some of the area is redrawn, possibly more than once in a frame, so keep
it to drawing.

Text that you lay out yourself, as in an editor, is measured during `ui` with `ui.font_system()`.
Its widths, caret positions and metrics equal those of the `Frame` that draws the text.
`ui.scale_factor()` gives the physical pixels per logical pixel, to prepare images at the size they
are drawn.

## 10. Windows

- `ui.set_title(…)` sets the title, `ui.set_fullscreen(true)` enters full screen, and
  `ui.quit()` closes all windows and quits.
- `Options::min_size` and `Options::max_size` limit how far the user can resize the window.
  `Options::always_on_top(true)` keeps it above other windows, and `ui.set_always_on_top(…)`
  changes that later, for example from a pin button. Wayland, the web and mobile ignore it.
- `ui.focus_window()` brings the window to the front, for example when the user picks a
  notification about it. `ui.request_attention(Attention::Critical)` asks for the user's
  attention without taking focus: the Dock icon bounces on macOS and the taskbar button flashes
  on Windows, until the window is focused or `ui.cancel_attention()`. `ui.set_badge(3)` shows a
  count on the application's icon in the Dock (macOS) or on the taskbar button (Windows), and
  `ui.clear_badge()` removes it. Both can be called every frame, as with `if waiting { … }`: an
  unchanged badge or request costs nothing. The web and mobile ignore all three, and Linux the
  badge.
- System notifications come from the optional `cpui-notify` crate; see
  [Notifications](notifications.md). Keeping an application to one running instance,
  shortcuts that work in any application, and a tray icon come from the optional `cpui-desktop`
  crate; see [Desktop integration](desktop.md).
- `Options::integrated_title_bar(true)` extends the content into the title bar on macOS, which
  then shows only the window buttons. Keep a bar of your own clear of them with
  `ui.title_bar_insets()`, and give it `.drag_window()`: dragging its empty space moves the
  window, and a double click there does what it does on the title bar. Other platforms keep the
  system title bar.
- `Options::decorations(false)` opens a window without the system's title bar and border, for
  a bar of your own or an overlay. Give a part of the interface `.drag_window()` to move the
  window; a resizable one is still resized by its edges, except where a widget in that part is,
  so that its close button is pressed even in its corner. On Windows, unless transparent, it is
  resized from just outside its sides and bottom, so that a scrollbar there takes presses, and
  it has the system's shadow and, on Windows 11, rounded corners. The bar's buttons call
  `ui.minimize_window()`, `ui.set_window_maximized(…)` and `ui.request_close()`, which asks
  `App::close_requested` as the system's close button does; `ui.window_maximized()` tells the
  maximize button to show itself as restore, and `ui.window_focused()` whether the window is
  active, for a bar that dims as the system's does. On Windows, a right click on the bar's empty
  space and Alt + Space show the window menu, and `ui.show_window_menu(x, y)` shows it from an
  app icon in the bar. Mark the maximize button with `.maximize_button()`, and Windows 11 shows
  Snap Layouts while the pointer rests on it. A part that only moves the window and handles
  its own clicks, such as the body of a small floating window, calls `ui.drag_window()` while
  it is pressed: the window moves once the pointer has gone further than a click moves, a press
  let go before that is still a click, and a right click shows no window menu.
- `Options::transparent(true)` makes the window show what is behind it wherever the interface
  draws nothing, as around a rounded overlay. The window has no background of its own, so give
  the parts that need one a background, such as `.bg_surface()`. Like an opaque one, it redraws
  only what changes, at about the same cost. On Windows such a window has no decorations. X11
  needs a compositing manager; without one, the window stays opaque.
- `Options::click_through(true)` lets the pointer through the window to what is behind it, and
  `ui.set_click_through(…)` changes that later. Such a window gets no clicks, so turn it off
  from another window, through the state the windows share. `Options::focused(false)` opens a
  window without giving it the keyboard (Windows, macOS), and `Options::skip_taskbar(true)`
  leaves it out of the taskbar (Windows). The `overlay` example combines these.
- `ui.window_size()` returns the size of the content area, which can be used to switch layouts
  in a narrow window. `ui.window_position()` returns where the window is on the screen, and
  `ui.set_window_position(x, y)` and `ui.set_window_size(width, height)` move and resize it, for
  example to open a window where it was last. Asked for in the first frame, the window opens
  there. `Options::centered()` opens it in the middle of the main screen's work area, or of its
  parent. `Options::maximized(true)` opens it maximized, with the size and position as the place
  it returns to: keep `ui.window_maximized()` with them to open it as it was left. Wayland tells
  no position and lets no window place itself.
- `ui.monitors()` lists the screens and `ui.window_monitor()` returns the one the window is on,
  each with its bounds, its work area without the menu bar, Dock or taskbar, and its scale, in
  the same logical pixels as the window position: keep a restored window on a connected screen,
  or place a panel at a screen's edge. On Wayland the work area is the whole screen.
- `Ui` gives the native window and display handles of the `raw-window-handle` crate, re-exported
  as `cpui::raw_window_handle`, for platform APIs and libraries that take a window: to parent a
  system dialog, for example.
- `ui.dropped_files()` returns the files dropped onto the window this frame, and `ui.files_hovering()` tells whether files are being dragged over it, for a drop hint. On Windows and macOS, text and links dragged in from other programs arrive in `ui.dropped_text()`, with `ui.text_hovering()` for the hint; the pointer is where they are, so `response.hovered()` of a widget tells which one they were dropped on, and a `text_input` takes the text at that place. Linux reports files only. A program running as administrator on Windows takes no drops from programs that do not, which is how Windows keeps them apart.
  `ui.files_hovering()` reports whether files are being dragged over the window, for showing a
  drop hint.
- `ui.drag_out(&response, || DragOut::text(..))` makes a widget a source of text or files for other programs, on Windows and macOS. It starts as `drag_source` does, the system carries the drag with a small picture of its label, and the call returns `DragEnd::Dropped` or `DragEnd::Cancelled` on the frame after. Programs get a copy, and the drag can be dropped on this window too. `DragOut::files` drags files by their paths.
- File dialogs do not block the interface. `ui.show_file_dialog(key, dialog)` opens a dialog after
  this frame. After the user chooses, `ui.file_dialog_result(key)` returns the paths in a later
  frame. A cancelled dialog produces no result; `ui.file_dialog_outcome(key)` also tells a cancel
  from a dialog the system could not show.

```rust
use std::path::PathBuf;

use cpui::{FileDialog, Ui};

fn open_button(ui: &mut Ui<'_>, files: &mut Vec<PathBuf>) {
    if ui.button("Open…").clicked() {
        let dialog = FileDialog::open_files().filter("Images", &["png", "jpg"]);
        ui.show_file_dialog("open", dialog);
    }
    if let Some(paths) = ui.file_dialog_result("open") {
        files.extend_from_slice(paths);
    }
}
```

- `ui.key_pressed(Key::Escape)` and `ui.shortcut_pressed(Shortcut::command('s'))` detect keys.
  Keys handled by the focused widget or by an open popup are not reported. For example,
  Backspace in a text input deletes a character and does not also trigger the app's own
  Backspace handling. For commands, prefer actions (below). `ui.take_key(Key::Enter)` takes a key
  before the widgets declared after it, the focused one among them: a menu of completions keeps
  Enter and the arrows while the text input under it keeps typing.
- `ui.text_selection(&input)` reads a text input's caret, selection and the caret's place on the
  screen. `ui.replace_text(&input, range, text)` and `ui.select_text(&input, range)` edit it from
  the app, for a toolbar, a completion or an upload, each replacement an undo step of its own.
- `ui.back_pressed()` and `ui.forward_pressed()` report the Back and Forward buttons of a mouse or
  a keyboard, for moving through a history.
- `ui.focus(&response)` moves keyboard focus to a widget, such as a search box on Command + F.
  `.tab_stop(false)` leaves a widget out of the Tab order, such as a window button of a title bar
  of the app's own: a press or `ui.focus` still focuses it, and Tab goes on from it.
  `ui.clear_focus()` takes the keyboard from the focused widget, for an app that reads it itself
  with `ui.input()`; a press, Tab or a closing dialog focuses a widget again, so call it every
  frame while the app has the keyboard. No input method composes then.
  `ui.copy_text(text)` writes text to the system clipboard, and `ui.clipboard_text()` reads it.
  Read it when the user asks, such as from a Paste button, not every frame. `ui.clipboard_image()`
  reads an image, such as a screenshot, as PNG with its size, and `ui.copy_image(image)` writes
  one, made with `ClipboardImage::from_png` or `ClipboardImage::from_bitmap`;
  `response.pasted()` tells when the user pastes into a text input, even when the clipboard holds
  an image and no text.
- To keep a window open when the user closes it, for example to offer saving first, return false
  from `App::close_requested(window)`. See `App` for an example. On macOS, quitting with the Quit
  menu item, Command + Q or the Dock asks each window the same way, and the application quits only
  if all agree.

### Actions and key bindings

A command that has a key, a button and a menu item is declared once, as an action. A keymap
binds keys to actions. A button or menu item bound with `.action(…)` triggers the action, shows
its key, and is disabled when the action is disabled. `ui.action(…)` returns true once per
trigger, so the command is handled in one place.

```rust,no_run
use cpui::{App, Keymap, Options, Ui};

cpui::actions! {
    /// The editor's commands; the names are used in keymap text.
    enum Command {
        Save = "save",
        Rescan = "rescan",
    }
}

struct Editor {
    busy: bool,
}

impl App for Editor {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.set_action_enabled(Command::Rescan, !self.busy);
        if ui.action(Command::Save) {
            // Save.
        }
        if ui.action(Command::Rescan) {
            self.busy = true;
        }
        ui.row().gap(8).children(|ui| {
            ui.button("Save").primary().action(Command::Save);
            ui.button("Rescan").outline().action(Command::Rescan);
        });
    }
}

fn main() -> Result<(), cpui::Error> {
    let keymap = Keymap::new()
        .bind("mod-s", Command::Save)
        .bind("f5", Command::Rescan)
        .bind("mod-r", Command::Rescan);
    cpui::run(Options::new("Editor").keymap(keymap), Editor { busy: false })
}
```

- A key is written as modifiers and a key joined by `-`. `mod` is Command on macOS and iOS and
  Ctrl elsewhere. `cmd` exists only on Apple platforms, so one keymap can hold keys for each
  platform. `ctrl`, `alt` and `shift` have the same meaning on all platforms. See
  `Shortcut::parse` for key names. `shortcut.to_text()` writes a shortcut this way, for a library
  that registers system-wide shortcuts or menu accelerators.
- Keys handled by the focused widget do not trigger actions, such as Command + A and character
  keys in a text input, or Enter on a focused button. While a modal dialog is open, keys trigger
  only actions queried inside it.
- `ui.trigger(a)` triggers an action, for example from a command palette. `ui.key_for(a)` returns
  the action's first key, for displaying hints. `Command::all()` lists all actions.
- Users can reconfigure keys. `defaults.with_overrides::<Command>(&text)` parses text such
  as `rescan = f5, mod-r` (one action per line, `#` for comments) and reports the lines it cannot
  use. `keymap.to_text::<Command>()` writes a keymap in the same format. The app decides where the
  file is stored. `ui.set_keymap(keymap)` applies a changed keymap immediately.
- Text supplied by the framework, such as alert dialog buttons and the edit menu, comes from a
  `Locale`, set with `Options::locale` or `ui.set_locale`. [Internationalization](i18n.md)
  covers the built-in languages and how to translate an application.

A menu bar lists the same actions. Each item shows its action's key and is disabled when the
action is disabled:

```rust
use cpui::Ui;

cpui::actions! {
    enum Command {
        Save = "save",
        Quit = "quit",
    }
}

fn menus(ui: &mut Ui<'_>) {
    ui.menu_bar().children(|ui| {
        ui.menu("File").children(|ui| {
            ui.menu_label("Document");
            ui.menu_item("Save").action(Command::Save);
            ui.menu_separator();
            ui.menu_item("Quit").action(Command::Quit);
        });
    });
}
```

### Multiple windows

An app can open several windows, which share one `App`. Each window calls `ui` when it draws a
frame, and `ui.window()` identifies the window being built. Each window has its own focus, scroll
positions and transitions. After one window handles input, the others are rebuilt, so shared
state is consistent across windows. Themes and appearance apply to all windows.

```rust
use cpui::{App, Options, Ui, Window};

#[derive(Default)]
struct Viewer {
    zoom: f64,
}

impl App for Viewer {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let inspector = Window::named("inspector");
        if ui.window() == inspector {
            ui.slider(&mut self.zoom, 0.5..=4.0);
            if ui.button("Close").clicked() {
                ui.close_window();
            }
            return;
        }
        ui.text(format_args!("Zoom {:.0}%", self.zoom * 100.0));
        if !ui.is_window_open(inspector) && ui.button("Inspector…").clicked() {
            ui.open_window(inspector, Options::new("Inspector").size(280, 160));
        }
    }
}
```

- `ui.open_window(window, options)` opens a window after this frame, or brings it to the front if
  it is already open, restoring it if minimized; one opened with `Options::focused(false)` is
  restored without taking the keyboard. `Window::named(key)` identifies a window by name. For several windows of
  the same kind, use `Window::named(("document", number))`.
- `ui.close_window()` closes the window being built. The program exits when the last window
  closes, unless `App::update` keeps it running (see below). The main window may close before the
  others.
- `Options::parent(window)` opens a window that belongs to another, such as its settings or a tool
  palette: it stays above that window, minimizes and hides with it rather than on its own, and
  closes before it. When the user closes the parent, `App::close_requested` is asked for the
  windows over it first. To keep the user in one window until they answer, use a dialog in it
  instead.
- `ui.hide_window()` hides the window without closing it, as for an app in the tray: it keeps its
  state, such as scroll positions and text being edited, and draws nothing while hidden.
  `Options::visible(false)` opens a window hidden. Opening it again, `app.show_window(window)`
  and `app.focus_window(window)` show it, and `app.is_window_visible(window)` tells whether it
  shows. Wayland cannot hide a window once it has shown.
- Fonts and the glyph cache are shared by all windows, so the cost of an additional window is
  mainly its own presentation buffers.
- iOS and Android support a single window; requests to open more are ignored. The `windows`
  example shows a complete program.

### Without a window

An app in the tray or menu bar starts with `cpui::run_in_background` instead of `run`, and opens
no window. `App::update` runs when the app starts, when a `Waker` wakes it and after a window
closes, also while no window is open. There the app reads what other threads sent it, such as the
clicks on a tray icon, and opens or closes windows. The other threads only send a message and wake
the app:

```rust,no_run
use std::sync::mpsc::{Receiver, channel};

use cpui::{App, AppControl, Options, Ui, Window};

enum Message {
    ShowHistory,
    Quit,
}

#[derive(Default)]
struct Messages {
    inbox: Option<Receiver<Message>>,
}

impl App for Messages {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("Recent messages");
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let inbox = self.inbox.get_or_insert_with(|| {
            let (sender, inbox) = channel();
            let waker = app.waker();
            // Hand the sender and the waker to the tray icon's click handler, or to a thread
            // that listens on a socket.
            std::thread::spawn(move || {
                let _ = sender.send(Message::ShowHistory);
                waker.wake();
            });
            inbox
        });
        for message in inbox.try_iter() {
            match message {
                Message::ShowHistory => {
                    let options = Options::new("History").size(360, 480);
                    app.open_window(Window::named("history"), options);
                }
                Message::Quit => app.quit(),
            }
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run_in_background(Options::new("Messages"), Messages::default())
}
```

- By default, `update` quits when no window is open, which is why closing the last window ends
  an app. An app that overrides it keeps running until it calls `app.quit()` or `ui.quit()`.
- `app.open_window(window, options)` opens a window or brings it to the front, and can open
  `Window::MAIN` again. `app.close_window(window)` closes one, `app.request_close(window)` asks
  `App::close_requested` first, `app.hide_window(window)` and `app.show_window(window)` hide and
  show one, and `app.focus_window(window)` brings an open window to the front, showing it if
  hidden and restoring it if minimized.
- Closing a window frees its window, renderer and buffers, and closing the last one also frees
  the glyph cache. What the first window learned about the system's fonts stays for later
  windows.
- On macOS, `app.reopened()` is true when the user clicks the Dock icon of the running app, which
  usually opens a window if none is open. Setting `LSUIElement` in the bundle's `Info.plist`
  hides the Dock icon. `run_in_background` is not available on iOS, Android and the web.

## 11. Testing

The optional `cpui-test` crate runs an app in a harness for tests: it finds widgets by role and
name, clicks and types as a user does, keeps a clock of its own and compares what was drawn with
reference images. See [Testing](testing.md).

The harness is built on two types that are public themselves, for a test that needs more, or a
host that draws the interface into something other than a window. An interface can be driven
frame by frame without opening one: `Offscreen` is the drawing target, and `Context` holds the
interface state and receives input.

```rust
use cpui::{App, Context, Offscreen, Theme, Ui};

struct Counter(u32);

impl App for Counter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("Add one").clicked() {
            self.0 += 1;
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    let mut target = Offscreen::new(200.0, 100.0, 1.0)?;
    let mut ctx = Context::new(Theme::light());
    let mut app = Counter(0);
    ctx.frame(&mut target, &mut app);

    ctx.input.pointer = Some((10.0, 10.0));
    ctx.input.pressed = true;
    ctx.frame(&mut target, &mut app);
    ctx.input.released = true;
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.0, 1);
    Ok(())
}
```

`target.snapshot()` returns the pixels of the latest frame, for screenshot comparison.
`ctx.accessibility()` returns the accessibility tree, in which widgets can be found by role and
name.

`Offscreen::new_transparent` creates a target that draws no window background and keeps
per-pixel alpha, for a host that composites the interface itself, such as a texture over a game
scene. Its snapshot holds premultiplied pixels. A frame that paints what the last one did is not
drawn again, and its `FrameOutput::damaged` is 0: the host has nothing new to upload.

`Offscreen::new` draws with the platform's fonts. `Offscreen::with_fonts` takes others, such as
the app's own embedded in the program, the same on every machine; a browser has no fonts of its
own, so a target there is created this way, followed by `transparent(true)` to keep alpha. To
change fonts later, create a new target; the interface's state stays in the `Context`.

## 12. Next steps

- [`layout.md`](layout.md): sizing rules, alignment, wrapping, scrolling and overlays.
- [`theming.md`](theming.md): design tokens (a theme's named values), light and dark appearance,
  and custom themes.
- [`widgets.md`](widgets.md): three ways to write custom widgets.
- [`distribution.md`](distribution.md): installers, code signing and notarization.
- Examples: `cargo run --release -p cpui --example gallery` shows every widget. Other examples
  are `hello`, `list`, `canvas`, `theme` and `windows`.
- API documentation: `cargo doc -p cpui --open`. Every widget and type includes a runnable
  example.
