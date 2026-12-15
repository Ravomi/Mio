# Changelog

All notable changes to CPUI are recorded here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). The [versioning policy](https://cpui.io/guides/versioning/) defines breaking changes and how APIs are deprecated.

## [0.3.0] - 2026-12-12

Headless UI testing, desktop integration, drag and drop between apps, and new guidance for accessible and large interfaces.

### Added

- `Ui::steps` shows the stages of a task, such as the pages of a wizard, joined by lines across a row or, with `vertical`, down a column: steps before the current one show a check mark, a step takes a `description` and an `icon`, and `failed` marks one in the danger color. Screen readers read them as a list, with the current step and those done. (#419)
- `List::scroll_smooth` makes a list glide to the row that `Ui::scroll_to_row` or `Ui::set_top_row` scrolls it to, where it jumped, and follow the row as rows of their own heights are measured on the way, so that it ends in place; a window without motion still jumps. (#418)
- `Ui::drag_out` makes a widget a source of text or files for other programs, with a small picture of what is dragged beside the pointer, and says how the drag ended with `DragEnd`, on Windows and macOS. (#421)
- Text and links dragged in from another program arrive in `Ui::dropped_text`, with `Ui::text_hovering` for a drop hint and the pointer where they are dropped, and a `text_input` takes dropped text at that place, on Windows and macOS; dropped files now come with the pointer too. (#421)
- An accessibility guide: what widgets tell a screen reader on their own, naming widgets that have no text, describing custom widgets and the keyboard; and a section of the performance guide on writing large interfaces, with what a scroll area of many rows costs against a list. The performance guide's measurements and comparison are renewed. (#422)
- `cpui-test`, an optional crate for tests: a `Harness` runs an app without a window, finds widgets by role and name, clicks, types and presses shortcuts as a user does, lets time pass by its own clock, and compares what was drawn with reference images, the same on every machine. (#415)
- `Input::push_shortcut` adds a key pressed with modifier keys as a window delivers it, the editing key it stands for included, for a host or a test that feeds input itself. (#415)
- A container takes `font_weight`, the nine named weights from `font_thin` to `font_black`, `italic`, `not_italic`, `mono` and `font`, and gives them to the text and rich text inside, as `text_color` and `text_size` do, so that a group of text is set in one place; `not_italic` is also on text and on a run of rich text. (#416)
- `Ui::floating_panel` shows a panel over the window that the user moves by its title bar and, with `resizable`, resizes by its edges, keeping its position and size in the app's own state. (#414)
- `Options::maximized` opens a window maximized, with its size and position as where it returns to when restored, so that an application can open as it was left. (#414)
- `Tooltip::children` shows content of its own in a tooltip made with `Ui::tooltip_with`, such as a title over a line that explains it, while the text stays what assistive technology reads. (#413)
- A badge takes `closable` for a close button, as on the tags of an item or the filters of a search, and `closed` tells when it was pressed. (#390)
- `Metrics::on_pixel_grid` gives the metrics with a cell a whole number of physical pixels wide at a scale, so that `Frame::cell_char` draws every cell of a code editor or terminal alike at a fractional scale. (#398)
- `Tray` in `cpui-desktop` puts an icon with a tooltip and a menu in the menu bar of macOS, the notification area of Windows, or the panel of a Linux desktop that hosts status icons, and reports a click and each item picked, for an app that keeps running without its window. (#397)
- `Bitmap::rgba` gives the pixels of a bitmap. (#397)
- `GlobalShortcuts` in `cpui-desktop` registers shortcuts that work whichever application has the keyboard, such as one that brings a window forward, and reports each press as an event, on macOS, Windows, X11 and, through the desktop portal, Wayland. (#388)
- `cpui-desktop`, an optional crate for what the system offers a desktop program beyond a window, with `SingleInstance`: a launch that finds the application already running hands it the arguments and directory it was started with and exits, and the running one reads them to open a file or come forward, on macOS, Windows and Linux. (#387)
- `creatable` on a combobox and a multiple combobox ends the list with a row that creates an option from the typed text when no option has it, and writes the text to an `Option<String>` for the app to add and choose, as the first tag of a kind. (#386)

### Changed

- `Theme::with_accent` gives the text on the accent the color, white or black, that has the higher contrast, so that a mid-tone accent such as green or orange gets black text where it got white text at 3:1. (#416)
- A tooltip grows no wider than 320 pixels and wraps longer text, where it spread across the window. (#413)
- **Breaking:** `Ui::progress` takes `impl Into<Option<f64>>`, and with `None` shows a part of the bar moving along it, for work whose length is not known yet, such as a download before its size arrives. Calls with a fraction stay as they are; an argument typed by the parameter, as `ui.progress(value.into())`, now names its type: `ui.progress(f64::from(value))`. (#413)
- An executable is about 30 KB smaller and an icon costs less to paint: the shapes of the icons are worked out when CPUI is built, and where an icon falls on the pixel grid is remembered between frames. (#402)
- A Linux build compiles five crates fewer, those of a display backend CPUI never used. (#402)
- `Ui::drag_window` moves the window once the pointer has gone further than a click moves, so that what calls it while pressed, such as the body of a small floating window, is clicked, right-clicked and dragged each on its own, where it moved the window from the press itself, a press that slipped moved the window and a drag could end in a click. (#412)

### Fixed

- Text in the default themes reaches the 4.5:1 contrast of WCAG where it was between 3.2:1 and 4.4:1: muted text on a muted background and the text of success and warning in the light theme, and the text of primary and danger buttons in the dark theme, which is black. (#416)
- Color emoji of a font that paints with gradients, clips and layers (`COLR` version 1), such as the emoji font of Android, are drawn in color, where they were drawn as nothing. (#417)
- A spinner, a progress bar of unknown length and `Ui::elapsed` count time from the first frame, so that a test with a clock of its own draws them the same in every run. (#414)
- On Windows, a window moved to a screen of another scale goes where the system places it, takes its new size once and is drawn at it as it takes it, where it showed its old picture in a corner and nothing in the rest until the next frame, a window without decorations changed size twice, and a dragged window could be placed back on the screen it came from. (#403)
- On Android with `CpuiActivity`, the interface follows the keyboard, the system bars and the display cutout as soon as they change, without polling for them while a text input has focus. (#396)
- On Android with `CpuiActivity`, the back button or gesture closes the open dialog, menu or other popup, as Escape does, instead of leaving the app. (#395)
- On Android with `CpuiActivity`, the system bar icons follow the theme from the UI thread, as a future version of Android requires. (#394)
- A character in `Frame::cell_char` looks the same in every cell at a fractional scale, where a symbol wider than its cell, such as a dash in a code editor, was scaled to sizes a pixel apart in neighboring cells and the line wobbled up and down; box drawing and block elements as wide as their cell now meet with no seam. (#398)
- A size that is not a number, as from a division by zero in the app, counts as no size instead of hanging the layout. (#402)
- A tooltip set on plain text, an icon or another widget that only shows something appears, where it showed only on widgets that take the pointer. (#402)
- Zooming in and back out leaves the scale exactly as it was, where it could end a rounding error away. (#402)
- The hour a screen reader or other assistive technology sets in a 12-hour time input is the hour it reads, where an afternoon hour was taken for a morning one. (#402)
- On the web, copying text works on a page whose content security policy forbids code made from strings, where it raised an exception. (#402)
- A steady frame allocates nothing with a number input or a password longer than 64 characters on screen, with more than 512 lines of text, or with `Frame::cell_ligatures` asked about the same run again. (#402)
- A branch of a tree is as open as it was left when the branch around it is closed and opened again, where every branch inside came back closed unless the tree was given `expanded`. (#402)
- A scroll area that wraps its children, as `ui.scroll().flex_row().flex_wrap()`, scrolls down through its lines, where it scrolled across and the lines below its height could not be reached. (#402)
- A drawer dragged a little and let go returns over the theme's motion, and at once with motion off, where it moved faster on a display with a higher refresh rate. (#402)
- After a frame for which the system gave no buffer, the next one redraws the whole window instead of a part that could miss what the lost frame changed. (#402)
- A font cannot make an embedded color glyph larger than four times the size of its text. (#402)

## [0.2.1] - 2026-12-10

Breadcrumbs, radio groups, tooltips on any side and after any delay, text inputs that fill a window's height, line breaks in wrapping rows, dialog dismissal, icon placement on whole pixels, Wayland windows with transparency, and letters that keep their height in cells and focus rings that stay whole in scroll areas.

### Added

- On Wayland, `Options::transparent(true)` shows what is behind the window wherever the interface draws nothing, as it does on macOS, Windows and X11 with a compositing manager. (#358)
- `Ui::line_break` ends the line in a wrapping row such as `flow`, so the next child starts a new one. (#370)
- `Ui::dialog_dismissed` tells that the user closed a dialog, sheet, drawer or alert dialog this frame, with Escape, a click on the scrim, a drag or a cancel, not the app's own `close_dialog`, so that a draft can be discarded or a state reset. (#371)
- `h` and `h_fill` on a multiline text input set its height, or make it take the remaining height of its parent, as an editor does in a window. (#376)
- `Ui::radio_group` lays out radio buttons in a column, or a row with `horizontal`, and screen readers read them as one named group, as a `field` around it names it; each `item` is a `radio`, which also stands alone. (#371)
- `IconName::placement` gives where and how large to draw an icon from a whole physical pixel, so that its straight lines fall on whole pixels, as `Ui::icon` draws them, for apps that draw icons themselves. (#372)
- `Ui::breadcrumb` shows the path to the current page as links back up it, divided by chevrons, with the page itself last, which screen readers read as a navigation landmark and the current page. (#378)
- `Ui::tooltip_with` shows a tooltip whose `side` and `align` place it around the widget and whose `delay` sets how long the pointer waits, as `ui.tooltip_with(&save, "…").side(Side::Top);`. (#382)

### Changed

- A select and a dropdown menu open when the mouse button is pressed on them, so that moving to an item with the button held and letting go chooses it, and letting go away from them closes them; a click still leaves them open, and a touch and the keyboard work as before. (#366)

### Fixed

- `Frame::cell_char` narrows a letter or digit wider than its cell, as the `m` and `W` of a proportional font, by up to a third before it scales it down, so that it keeps its height. (#380)
- A focus ring that a scroll area's edge would cut, as around the rows of a sidebar or a tree that fill its width, shows inside the widget, as it does at the window's edge, instead of losing its cut sides. (#381)

## [0.2.0] - 2026-12-08

Margins and absolute position, gradients and per-corner radii, time inputs, lists with rows of any height, scrollbar modes and snapping, text editing from the app, windows that hide, minimize and open over others, closable tabs and alerts, bitmap icons, and sharper icons and lines.

### Added

- `mono` sets a text input in the monospace font, and `no_wrap` keeps the lines of a multiline one whole, scrolling across. (#354)
- `Ui::time_input` edits a `Time` in segments for the hour and the minute, typed or stepped, within `min` and `max`; `Locale::twelve_hour_clock` and its names add the morning or afternoon. (#351)
- `closable` on tabs gives each a button that asks to close it, as a middle click and Delete do, and selects the neighbor once the app has removed the selected one. (#350)
- Tabs too wide for their place scroll across instead of pushing past it, and keep the selected one in view. (#350)
- `disabled_options` on selects and comboboxes and `disabled_tabs` on tabs disable single choices, which the arrow keys then pass over. (#349)
- `disabled_dates` and `disabled_weekdays` on calendars and date pickers keep days, as holidays and weekends, from being chosen. (#349)
- `Ui::vertical_separator` draws a line down a row, between groups of buttons. (#349)
- `max_rows` on a multiline text input lets it grow with its text up to that many rows before it scrolls. (#349)
- `Response::lost_focus` and `Response::released` tell when the keyboard leaves a widget and when a press on it ends, as to keep what was typed or to apply a slider's value once. (#348)
- `Collapsible::open` and `Tree::expanded` keep what is expanded in the app's own state, so that the app can expand and collapse it. (#348)
- A table whose columns are wider than it scrolls them across, header and rows together, and a column that fills keeps at least 40 logical pixels. (#347)
- `closable` gives an alert a close button, and `closed` tells when it was pressed. (#353)
- `aria_description` tells assistive technology what a control does, and a control's tooltip does so too, unless it only repeats its name. (#345)
- Margins with `m`, `mx`, `my`, `mt`, `mr`, `mb` and `ml`, and absolute position with `absolute` and `top`, `right`, `bottom`, `left` and `inset`, on `Style`, containers and widgets, place an element apart from its neighbors or at a distance from its container's edges without taking space in it. (#253)
- `Style::bg_gradient` paints a linear or radial `Gradient` over a container's background, from one color through an optional middle one to another, without gray fringes or visible bands. (#257)
- `AppControl::is_window_minimized` and `AppControl::minimize_window` let `App::update` tell a minimized window apart and minimize one, as a global hotkey that puts the window away and back needs. (#346)
- `Painter::fill_gradient`, `Painter::fill_path_gradient`, `Frame::fill_gradient` and `Frame::fill_path_gradient` fill rounded rectangles and paths with gradients of any number of `ColorStop`s. (#257)
- `border_dashed` and `border_dotted` draw a container's border in dashes or round dots, spaced evenly around its edges and corners. (#257)
- `rounded_t`, `rounded_tl` and the methods for the other sides and corners, also with the theme's sizes as `rounded_t_md` and the like, round some corners of a container, and its background, border, shadow, focus ring and clipping follow them. (#257)
- `Painter::rounded` takes a radius per corner, `Path::rounded_rect` adds a rounded rectangle to a path, and `Frame::stroke_rounded` strokes one with dashes that run on around its corners. (#257)
- `Scrollbar` and `scrollbar` on scroll areas, lists and tables show a scrollbar while hovered, only while scrolling or at the edge, whenever the content overflows, or never. (#268)
- `scrollbar_gutter` on scroll areas, lists and tables keeps a strip for the scrollbar, so that it covers no content and showing it moves nothing. (#268)
- `snap_start`, `snap_center` and `snap_end` on scroll areas, lists and tables bring them to rest on a child or a row once the user stops scrolling, as a carousel or a paged list does. (#268)
- `Input::scroll_at` tells when a frame's first scroll arrived, so that a wheel's glide starts from it. (#268)
- `Ui::take_key` takes a key before the widgets declared after it, the focused one among them, so that a menu of completions keeps Enter and the arrows while the text input under it keeps the typing. (#269)
- `Ui::text_selection` reads a text input's caret, selection and caret rectangle, and `Ui::replace_text` and `Ui::select_text` edit it from the app, each replacement an undo step of its own. (#269)
- `Ui::scroll_metrics` and `Ui::scroll_metrics_x` read how far a scroll area, list, table or text input is scrolled, how much of its content shows and how long it is. (#269)
- `pointer_events_none` on a canvas or custom area lets presses and hover pass through to what is under it, so a status dot or art drawn in a clickable row or title bar no longer takes its clicks. (#270)
- `Ui::monitors` and `Ui::window_monitor` give the screens and the one the window is on, with their bounds, work areas and scales, in the window position's logical pixels. (#271)
- `Ui` gives the native window and display handles through `raw-window-handle`, re-exported as `cpui::raw_window_handle`, for platform APIs and libraries that take a window. (#271)
- `Options::parent` opens a window over another, such as its settings or a tool palette: it stays above that window, minimizes with it rather than on its own, and closes with it. (#273)
- `Ui::hide_window`, `AppControl::hide_window` and `AppControl::show_window` hide and show a window without closing it, keeping its state, and `Options::visible(false)` opens one hidden, as for an app in the tray; windows over it hide with it. (#303)
- `Ui::request_close` and `AppControl::request_close` close a window as the system's close button does, asking `App::close_requested` first, for the close button of a title bar of the app's own. (#303)
- `Options::centered` opens a window in the middle of the main screen's work area, or of its parent. (#303)
- On Windows, Alt + Space shows the window menu in every window, a right click on the empty space of a title bar of the app's own shows it too, and `Ui::show_window_menu` shows it from an app icon. (#310)
- `maximize_button` marks the maximize button of a title bar of the app's own, which Windows 11 then shows Snap Layouts on. (#310)
- `tab_stop(false)` leaves a widget out of the Tab order, such as a window button of a title bar of the app's own, while a press or `Ui::focus` still focuses it. (#310)
- `tabular_nums(true)` on text, rich text, their runs and containers gives digits one width, the font's tabular figures, so that numbers line up in columns and timers and counters keep still as they change; `false` keeps the font's own digits inside a container that sets it. (#311)
- `unframed` on a text input drops its frame, background and padding, for a box of the app's own that frames it along with more, as a message composer's toolbar and status line. (#311)
- A right click on a text input opens its edit menu, with cut, copy, paste and select all and their shortcuts, and on selectable text one with copy and select all; a context menu the app gives either replaces it. On Apple platforms, the click selects the word under it first, as there. (#311)
- `highlight` on a text input paints a color behind ranges of its value, as the matches of a search, across wrapped lines. (#311)
- `Offscreen::with_fonts` creates an offscreen target with fonts of its own, as a browser needs, which has none, and `Offscreen::transparent` keeps its alpha. (#314)
- `estimated_row_height` lets the rows of a list be as tall as their content, with text that wraps, as in a chat or a feed, while only the rows in view are built. (#323)
- `row_key` on a list names each row, so that the rows in view stay where they are, with their focus and state, as rows are added or removed above them. (#323)
- `Ui::top_row` and `Ui::set_top_row` read which row is at the top of a list and put a row there, to open a list where the user left off or to jump to a row. (#323)
- `Ui::clear_focus` takes the keyboard from the focused widget, for an app that reads the keys and text itself with `Ui::input`. (#325)
- `size_second` on `ui.resizable` gives the size to the second pane, as for an inspector on the right or a terminal below, and `min_rest` gives the other pane a minimum of its own, so that nested splits make editor layouts. (#339)
- `ui.pagination` chooses a page of data shown a page at a time, with previous and next buttons, the pages around the current one and an ellipsis where pages are left out, or `simple()` for just the current page and the count; the app keeps the page in its own state. (#357)

### Changed

- Numbers and punctuation such as `12:30` and `->` look the same in a line with letters as alone, without kerning or the font's contextual forms. (#355)
- Tabbing into a multiline text input keeps its caret instead of selecting all its text. (#354)
- **Breaking:** `Style::radius` is a `Corners` with a radius per corner, while `Style::rounded` and the `Frame` methods that take a radius still accept one `f32`. (#257)
- **Breaking:** `icon` and `icon_end` of buttons, toggles, segmented controls, menus, text inputs, sidebar and tree items, badges, alerts, empty states and toasts take `impl Into<IconSource>` instead of `IconName`, so that a `Bitmap` loaded while the app runs works there too, keeping its aspect ratio in the icon's square. Calls with an `IconName` stay as they are; an argument typed by the parameter, as `.icon(value.into())`, now names its type: `.icon(IconName::from(value))`. (#314)
- Scrollbars widen under the pointer, so that they are easier to grab. (#268)
- A wheel notch's glide no longer brakes the moment it starts, so frames jump less. (#268)
- Menus, popovers, hover cards, tooltips, selects and the other floating panels fade in as they open and out once closed, over the theme's `motion`, as dialogs do. (#276)
- A hover card opens after the pointer rests on its trigger for 500 ms instead of 700 ms. (#276)
- Tooltips show while their widget has the keyboard focus, not only under the pointer, and Escape closes them, before the dialog they are in. (#310)
- Holding the − or + button of a number input steps as it is pressed, then again and again until let go, as the system's steppers do; a finger still steps once, as it lifts. (#277)
- A progress bar eases to a new value, and a slider's thumb eases as the pointer comes and goes. (#277)
- A mouse wheel scrolls by lines instead of a fixed distance: on Windows as many lines, characters across, or a page, as the mouse settings say, on macOS lines as tall as its own scroll views make them, and on Linux and Android three lines of the theme's body text a notch. (#268, #272)
- On Windows, a precision touchpad scrolls with the system's own momentum and pinches smoothly, so `Ui::pinch_on` zooms continuously instead of in steps, and a pinch over something that does not zoom no longer scrolls it. (#332)
- Icons are sharper, most of all on screens at 100% scale: each is placed, within half a pixel and 2% of its size, so that more of its straight lines fall on whole pixels, its shape unchanged. (#338)
- Borders, separators, underlines and the text cursor are whole physical pixels thick, the same wherever they are, rounded down as on the web: at 150% or 175% a 1 px line is one pixel, not one or two by where it falls. (#338)

### Deprecated

- `Frame::rect_corners` is deprecated in favor of `Frame::rect_clipped`, which takes per-corner radii too. (#257)

### Removed

- **Breaking:** `Ui::custom` and `CustomOptions`, deprecated since 0.1.3, are removed: write `ui.custom(tag, w, h, CustomOptions::new().opaque().revision(v))` as `ui.custom_area(tag, w, h).opaque().revision(v)`. (#362)

### Fixed

- A tab character reaches the next tab stop, four digits apart, instead of showing narrower than a space. (#363)
- A word too long for an alert, as in a path, breaks within it instead of running past its edge. (#353)
- `App::paint` runs only for the custom areas being redrawn, not for every change elsewhere in the window. (#344)
- Han characters take the forms of the app's or the user's language on Windows, macOS, iOS and Android, so Japanese, Korean and Traditional Chinese no longer show in Simplified Chinese fonts, nor Chinese in Japanese ones on Android. (#341)
- macOS draws kana in a Japanese font instead of a Korean one when the language is neither. (#341)
- The thumbs of a range slider are named for assistive technology, as `Locale::minimum` and `Locale::maximum`, and its label names the slider as a whole. (#361)
- A field names its control for assistive technology when that is disabled too, and names a segmented control or toggle group as a whole. (#361)
- `Ui::focus` reaches a combobox, and any item of a radio group, toggle group or tree, from inside a dialog too, and scrolls it into view. (#361)
- The pointer on a part of a widget, as on a day of a calendar, hovers and right clicks the widget, so that its tooltip and context menu show. (#361)
- `Ui::key_pressed_on` is true while a part of the widget has the keyboard, as the input of a combobox. (#361)
- Escape that closes a combobox's list or another popup under a text input leaves the keyboard in the input. (#361)
- The voicing marks of decomposed Japanese kana, as in some file names, are drawn instead of dropped from text without Latin letters. (#355)
- Text no longer shifts when a letter joins its line, as Chinese did on macOS, and numbers and symbols everywhere. (#355)
- The spacing in a scrolled text input, as between Chinese and English, no longer shifts while typing. (#354)
- Pressing a scrollbar no longer takes the keyboard from the focused widget. (#354)
- An input method's composition wraps and scrolls with a text input's text instead of running out of sight, and a password shows it as dots. (#354)
- A text input scrolls to its caret on autofocus, on focus from the app and on any caret key. (#354)
- `Response::focused` is true while a part of the widget has the keyboard, as the input of a combobox, a number input's buttons or a range slider's second thumb. (#348)
- A resizable table column's header has the column's whole width, so its title is no longer cut short and lines up with the cells below. (#347)
- Pressing a resizable column's edge without dragging it no longer fixes the column's width, so a column that fills keeps filling. (#347)
- Narrowing a table column after one that fills follows the pointer, instead of shrinking on while the pointer holds still. (#347)
- `Ui::scroll_offset`, `Ui::scroll_metrics` and `Ui::set_scroll_offset` work with a table's response, as documented. (#347)
- `aria_label` and a tooltip on a combobox name and describe the combobox itself, instead of leaving it unnamed beside a stray image. (#345)
- A window moved in its first frame opens there instead of showing first where the system put it. (#303)
- A focus ring the window's edge would cut, as around a window button in its corner, shows inside the widget instead. (#310)
- In a window without decorations, buttons in a title bar of the app's own take presses on the window's edges, so that the close button is pressed in its corner instead of resizing the window; `Context::title_bar_widget_at` tells a host of its own where. (#303)
- A progress bar or a spinner in a clickable row or card no longer takes the clicks on it. (#277)
- On Windows and X11, `Ui::window_position`, `Ui::set_window_position` and `Options::position` count screens of different scales side by side, so a window goes where it was or where asked on any of them. (#271)
- Multiline text inputs scroll by wheel, touch and their scrollbar, not only to follow the caret. (#269)
- A wheel notch no longer jumps half its way in its first frame, and notches in a run glide on at an even pace, each at the speed of the glide before, even when the wheel turns slowly. (#268, #272)
- On Windows, animations and scrolling draw in step with the desktop's composition instead of a timer, so frames are no longer skipped. (#268)
- Translucent rounded borders no longer show darker dots or lighter gaps where the corners meet the sides. (#257)
- A `Context` that goes on to another offscreen target, as a host does when its surface changes size, draws the theme's background there instead of white. (#314)
- `App::update` runs again after it closes windows itself, so that closing the last one there, as a tray menu's Quit does, quits the application instead of leaving it running with no window. (#315)
- On Windows and macOS, a window whose first frame changes its size shows once drawn at that size, not with a frame laid out for the old one. (#315)
- On Windows, a resizable window without decorations is resized from just outside its sides and bottom, so that a scrollbar or button at those edges takes presses, and it has the system's shadow and, on Windows 11, rounded corners. (#329)
- On Windows and X11, a precision touchpad scrolls with the fingers instead of with the easing meant for the notches of a mouse wheel, which left the content far behind on a flick. (#330)
- Icons and outlines are sharp again at low display scales: where their strokes overlap, at joints and corners, they no longer darken into blots. (#333)
- Lines of no length and circles too small to see draw as dots again, so `Icon::More` shows at every display scale, and a stroked path of no length draws its round or square caps. (#333)

## [0.1.4] - 2026-12-06

Text shaped by the full OpenType rules, segmented controls, reorderable lists, undo in text inputs, 2D vector paths, pinch to zoom, rounded clipping, desktop portal file dialogs on Linux, system font smoothing on Windows, and frameless, transparent and background-running apps.

### Added

- `Ui::reorderable` shows a list the user reorders by dragging an item past the middle of its neighbors, which slide out of its way, or with Alt and an arrow key; Escape puts it back, the list scrolls at an edge, and each item answers as one control, so that tabs are clicked and dragged. (#250)
- `Ui::segmented` chooses exactly one of a few options side by side, with a card that slides to the chosen one; segments take icons and badges, and narrow away or widen back when hidden or shown; it comes in three sizes, equally wide with `w_fill`, and screen readers read it as a radio group. (#246)
- `ToggleGroup::aria_label` names a toggle group for screen readers, as `Segmented::aria_label` does. (#246)
- `Options::app_id` identifies the application to the desktop: the Wayland `app_id` and X11 `WM_CLASS` that match its `.desktop` file on Linux, and the `AppUserModelID` of the taskbar on Windows. Without it, Wayland now also takes the executable's name, as X11 did, so the desktop shows the application's icon and keeps it pinned. (#245)
- `Ui::file_dialog_outcome` tells how a file dialog closed: with the chosen paths, cancelled, or unavailable where the system cannot show one. (#243)
- Text inputs undo and redo with Command / Ctrl + Z and Command / Ctrl + Shift + Z, or Control + Y outside Apple platforms, which `Key::Undo` and `Key::Redo` name. (#231)
- `Ui::copy_image` writes an image to the clipboard on Windows, macOS, iOS and Linux, made with `ClipboardImage::from_png` or, with the `png` feature, `ClipboardImage::from_bitmap`. (#226)
- `Tree::selection` selects several items of a tree into a `BTreeSet`, with the clicks and keys of `Table::selection`. (#226)
- `Bitmap::from_webp`, behind the optional `webp` feature, decodes lossy, lossless and animated (first frame) WebP images to 8-bit RGBA. (#226)
- `Ui::pinch_on` gives a widget a two-finger pinch on a touch screen or a macOS or Windows trackpad, or Command (Control outside Apple platforms) with the wheel, as a factor and a center to zoom about. (#225)
- `Container::both_axes` makes a scroll area scroll down and across at once, moved diagonally by a trackpad or finger, and `Ui::scroll_offset_x` and `Ui::set_scroll_offset_x` read and set how far across. (#225)
- `Painter::fill_path` and `Painter::stroke_path`, and the same methods on `Frame`, draw a `Path` of lines, Bézier curves and arcs, filled by a `FillRule` or stroked with a `StrokeStyle` of width, caps, joins and dashes. (#146)
- `Shortcut::to_text` writes a shortcut as `Shortcut::parse` and keymaps read it, such as `mod-shift-s`, for a library that registers system-wide shortcuts or menu accelerators; a key without a name gives `None`. (#214)
- `Ui::request_repaint_after` draws a frame once a delay has passed and none before it, for a clock or a time such as "5 min ago", instead of drawing every frame. (#204)
- `Ui::hover_card` shows rich content, such as a person's details, while the pointer rests on a trigger or the keyboard focuses it, and stays open while the pointer moves into it. (#204)
- `Ui::set_toast_insets` keeps toasts clear of bars the app draws along the edges of the window, such as a title bar of its own. (#204)
- `AppControl::focus_window` brings an open window to the front from `App::update`, such as on a click on a tray icon, restoring it if minimized. Opening a window that is already open also restores it now, and on macOS brings the app forward, unless it was opened with `Options::focused(false)`, which comes back without taking the keyboard. (#193)
- `middle_clicked_key` on rich text returns the key of a link or tag clicked with the middle button, such as to open it in a new tab, without taking focus, and `key_with_response` returns the key of either click with the paragraph's `Response`, whose `clicked` tells which. (#201)
- `Ui::scroll_offset` tells how far a scroll area or list is scrolled, and `Ui::set_scroll_offset` scrolls it to a given offset in the same frame, for example to open it where the user left off. (#196)
- `Ui::minimize_window`, `Ui::set_window_maximized`, `Ui::window_maximized` and `Ui::window_focused` let a title bar of the app's own, in a window opened with `Options::decorations(false)`, minimize, maximize and restore the window and show whether it is maximized or active, as the system's does. (#157)
- `Ui::clipboard_image` reads an image on the clipboard, such as a screenshot, as PNG with its size on Windows, macOS, Linux and iOS, and `Response::pasted` and `Ime::pasted` report a paste into a text input or a canvas that takes text even when the clipboard holds no text, so a message box can take pasted images. (#156)
- `Ui::drag_source` and `Ui::drop_target` drag a value from one widget onto another in a window, such as to reorder tabs, starting from a long press on a touch screen; a drag near the edge of a scroll area scrolls it, and `Ui::take_dropped_outside` takes one dropped outside the window. (#147)
- `Ui::submenu` declares a row of a menu or popover that opens another menu beside it, on hover, a click or the arrow keys; crossing other rows on the way to it keeps it open. (#145)
- `Options::zoom` and `Ui::set_zoom` scale the whole interface in every window, from 0.5 to 3, as the zoom of an editor does. (#145)
- `CursorIcon` has the system's other pointer shapes, such as diagonal resizing, moving, a crosshair, waiting and zooming; where a system has no such shape, the arrow shows. (#145)
- `middle_clicked` on a widget and its `Response` reports a click of the middle button, such as one that closes a tab, and a list or table reports one on any of its rows. (#144)
- `Ui::back_pressed` and `Ui::forward_pressed` report the Back and Forward buttons of a mouse or a keyboard. (#144)
- `Key::Insert` is the Insert key, and outside Apple platforms Control + Insert copies, Shift + Insert pastes and Shift + Delete cuts in text. (#144)
- Text follows the system's text size on Windows, Android, iOS and GNOME under Wayland: font sizes, line heights and the heights of controls and rows grow with it, headings less than body text; `Options::text_scale` and `Ui::set_text_scale` fix it instead, and `Theme::with_text_scale` scales a theme the same way. (#134)
- `line_clamp` on text and rich text wraps them to at most a given number of lines, ending the last with an ellipsis when the text goes on, such as in a message preview. (#131)
- An app, such as one in the tray or menu bar, can start without a window with `run_in_background`, keep running after its windows close, and open them again from `App::update`, including when its Dock icon is clicked on macOS. (#130)
- `line_height` on text, rich text and containers sets the height of each line of text, so that a layout can match a given line spacing; headings and the text of built-in widgets keep their own. (#128)
- `Options::decorations(false)` opens a window without the system's title bar and border, which is still resized by its edges and moved with `Container::drag_window`. (#133)
- `Options::transparent(true)` opens a window that shows what is behind it wherever the interface draws nothing, on Windows, macOS and X11 with a compositing manager, and `Renderer::set_transparent` makes a renderer keep per-pixel alpha. (#133)
- `Options::click_through` and `Ui::set_click_through` let the pointer through a window to what is behind it, as for an overlay. (#133)
- `Ui::window_position`, `Ui::set_window_position` and `Ui::set_window_size` tell where a window is and move and resize it, for example to open it where it was last. (#133)
- `Options::focused(false)` opens a window without giving it the keyboard focus on Windows and macOS, and `Options::skip_taskbar(true)` leaves it out of the taskbar on Windows. (#133)
- `Offscreen::new_transparent` creates a target that draws no window background and keeps per-pixel alpha, for a host that composites the interface itself, such as a texture over a game scene. (#121)
- On Linux, text also follows the desktop's font settings, such as those its settings app changes, and updates as soon as they change, while fontconfig's rules for a font still take precedence. (#123)
- On Linux, text follows fontconfig's settings for each font and size, including subpixel antialiasing on LCD displays, and `Ui::set_text_antialias` chooses grayscale or subpixel text for a window. (#107)
- `Ui::with_theme` builds and paints part of the window with another theme, such as a denser toolbar, without changing the app's themes or costing another build pass. (#105)
- `Renderer::scroll_next_frame` declares that the pixels of an area move in the next frame, so that they are copied instead of drawn again, and only what comes into view is drawn. (#97)

### Changed

- On Windows, text following the system takes its font smoothing: ClearType in the chosen stripe order, standard smoothing in grayscale, or none, and follows changes at once. (#244)
- On Linux, file dialogs open through the desktop portal, which also works in Flatpak, over their window on X11 and Wayland and titled in the app's language (`Locale::open_file`, `open_folder` and `save_file`), and fall back to `zenity` or `kdialog`; their filters match extensions in any case, as elsewhere. (#243)
- Clipping containers (`overflow_hidden`, scroll areas and lists) with a corner radius now clip their children to the rounded corners, inside any border. (#238)
- Lines break where the Unicode line breaking rules allow, also after hyphens and at zero-width spaces, and never inside numbers such as `1,000.5` or at no-break spaces; Chinese and Japanese keep their strict rules for punctuation and small kana. (#230)
- Emoji follow Unicode 18: newer emoji show in color, and a skin tone joins only an emoji that takes one. (#230)
- `Bitmap::from_png` and `ClipboardImage::from_bitmap` no longer need the `png` feature, which now does nothing: PNG images are decoded and encoded without another dependency. (#230)
- Text is shaped by the full OpenType and Apple layout rules: Indic, Sinhala, Khmer, Myanmar, Thai and other scripts join and place their marks as the system does, Thai on macOS uses the system's own font, and the `hello` executable grows from 2.4 MB to 2.8 MB. (#230)
- In a scroll area or list inside another, a wheel, trackpad or touch gesture that reaches its edge stops there, and the next one moves the area around it; scrolling inside a popup or dialog still never moves the page under it. (#225)
- Blending a capture, as a dialog does while it fades and zooms, no longer allocates each frame. (#212)
- Wrapped labels keep their measured widths and lines from one frame to the next until their text, font or width changes, so a frame of 2,000 unchanged ones takes 0.4 ms instead of 6.4, and scrolling a feed of cards takes a third of the time. (#210)
- Soft shadows blend the part of each row at full strength in one go, and on x86-64 the rest with AVX2 where the processor has it: at 2×, a shadow the size of the window draws in about 1.1 ms instead of 3 on Apple silicon and 11 on x86-64, where a frame of 800 small cards with shadows also takes 31 ms instead of 66. (#210)
- Scrolling content covered largely by shadows copies the pixels already drawn at any display scale, such as 1.25×, 1.5× and 3×, not only at 1×, 2× and 4×: on a 3.25× phone screen, a frame of a scrolling feed of cards takes about 0.9 ms instead of 2.1. (#190)
- A transparent window or offscreen target redraws only what changed, and draws it once instead of twice, so it costs about as much as an opaque one: at 1920 × 1080 and 2×, changing one label takes 0.2 ms instead of 31 ms. (#175)
- A mouse wheel scrolls smoothly: each notch eases over 125 ms instead of jumping, notches in a row add up, and a press stops the scrolling where it is. Trackpads scroll as before, and with the theme's `motion` at 0 a notch jumps. (#200)
- On Android, a frame paints and copies into the window only what changed, instead of the whole window through softbuffer, so on a 1080 × 2424 screen a frame takes about 8 ms instead of 16, enough for 120 Hz. (#153)
- Wrapping text with few spaces, such as Chinese, measures most of it once instead of twice, so a frame of 2,000 Chinese labels takes about a third less time. (#125)
- A finger no longer hovers: controls under it show no hover look and their `hovered()` stays false, and a scrollbar shows only while its area scrolls; a mouse hovers again as soon as it moves. (#102)
- Scrolling with a finger, or scrolling a page that holds other scroll areas, builds each frame once instead of twice. (#99)
- Scrolling content covered largely by shadows, such as a feed of cards, at a scale of 1, 2 or 4, copies the pixels already drawn and draws only what comes into view, which makes it more than 4 times faster at 6K. (#97)

### Fixed

- Devanagari text with a reph, such as `र्क`, no longer drops the reph or panics, and emoji joined into one, such as families, show as one picture on Windows. (#230)
- Variable fonts with an optical-size axis are drawn at the size the font maps each text size to, instead of past the end of the axis for text smaller than the font's smallest optical size. (#230)
- On Windows and Linux, text keeps an even weight from size to size at scales such as 125% and 175%, and in large Chinese, Japanese and Korean text: glyphs are hinted only at whole pixel sizes where the font asks for it. (#228)
- Alert dialogs keep the chosen button focused after a click on the backdrop or empty padding, so Enter and Space continue to activate it. (#213)
- Checkerboards draw squares at least a pixel and at most the whole area wide, opaque or translucent, instead of panicking on very large squares or stalling on very small ones. (#213)
- Toasts at the top of the window no longer cover an integrated title bar. (#204)
- A table whose rows shrink past its selected row deselects it, instead of selecting the record that later takes that place. (#204)
- Images drawn smaller than their bitmap, such as photo thumbnails, are smooth instead of grainy, and redraw as fast as before: each size is made once and kept while shown. (#159)
- An arc drawn with `Stroke::Arc` at angles more than a turn and a half from 0, as a spinner's become, is drawn whole instead of as its two round ends. (#202)
- A box with a plain background drawn over something declared before it, in a stack or moved with `.offset()`, covers it instead of showing it through its background. (#202)
- On macOS, a window opened with `Options::focused(false)` no longer takes the keyboard when it appears. (#193)
- Screen readers can switch and focus a checked menu item, and read its text once instead of twice. (#201)
- A click in text on a letter written with a combining accent, or on an emoji made of several, such as a family, places the caret before or after it instead of inside it, where typing split it apart. (#201)
- A click on an image, icon, avatar, badge or key in a card or row clicked as a whole clicks the card, as one on its text does, instead of nothing; they still show their tooltips. (#196)
- Calling `Ui::scroll_to_row` or `Ui::scroll_to_end` every frame, such as to keep a selected row in view, lets the window idle instead of drawing frame after frame. (#200)
- A table row, list row or combobox option taller than the visible area shows its start, not its end, when it is selected or scrolled to. (#200)
- Slowly scrolling away from the end of a `stick_to_end` scroll area or list no longer snaps back to the end when a frame's step is within one logical pixel. (#200)
- On Linux, large text copied in another app, which it sends in parts, is pasted instead of nothing. (#156)
- On Windows, Hangul shows in Malgun Gothic instead of as empty boxes when the fonts in use lack it. (#155)
- Text drawn as outlines with `OutlineFonts`, such as in SVG images, shows scripts no requested or fallback font has, such as Thai or Devanagari, in the font the system picks for them, as other text does. (#155)
- On Android, keys an input method sends as key events reach the text input instead of being dropped: Enter, Backspace, characters such as digits, the arrows, Home, End, Page Up, Page Down, forward Delete and Tab. (#152)
- Tapping or long-pressing outside a flinging scroll area, or on an overlay above it, no longer stops the fling or swallows the press. (#151)
- Scrolled content on half physical pixels, such as at quarter logical pixels at 2×, stays on the pixels a full redraw puts it on as it scrolls past the top or left of the window, instead of one pixel off. (#100)
- What the interface shows from `Input::shift` or `Input::command`, such as a hint while Shift is held, also updates when the key is released on its own. (#144)
- A table without `selected` bound keeps the row last chosen: it stays highlighted, the arrow keys move from it, Enter activates it, and choosing it again is not a change. (#138)
- A press on a widget over a combobox, such as a field in a dialog or popup, or over a combobox scrolled out of view, goes to that widget instead of focusing the combobox. (#136)
- A click on the arrow of a select or combobox, or on the check of a chosen option or menu item, acts as a click elsewhere on the field or the row. (#136)
- A number input in a row sized to its content is as wide as its widest value, instead of narrowing to a sliver that hides the value. (#134)
- A frame redrawn whole after `Offscreen::invalidate` or a change of fonts or text antialiasing reports its whole area in `FrameOutput::damaged` instead of 0. (#133)
- On Android, `request_repaint` redraws on each display refresh instead of on a 60 Hz timer, and on Windows and Linux the time between animation frames no longer grows by the time a frame takes to draw. (#132)
- The Copy icon draws its back sheet's edges at full length, so it reads as two stacked sheets at small sizes, as the Files icon does. (#129)
- A canvas or custom area declared opaque inside a container with opacity below 1 blends over the window background instead of black or an earlier frame. (#122)
- Clicking the close button on a toast with an action no longer triggers its action, conflates hover and focus between the two buttons, or hides the close button from assistive technology. (#104)
- Images rebuilt in the same pixel allocation now show their new pixels immediately. (#117)
- Starting input method composition or moving to the end of a line after trailing spaces in a multiline text input no longer panics or places the caret before the spaces. (#94)
- Starting to scroll with a finger on a text input or another control no longer presses or focuses it, and a control now looks pressed while a finger rests on it and briefly after a tap. (#98)
- Shift selection in a table starts at the new target after the previous anchor row is removed. (#118)
- A space after an emoji is as wide as other spaces, and text drawn or measured in parts with `Frame::text_in`, `Frame::measure_in` or `Frame::advances_in` adds up to the whole, keeping kerning and squeezed punctuation across the parts. (#96)
- After `Renderer::set_fonts`, text in a variable font with an optical-size axis uses the optical sizes of the new font, not those cached for the old one. (#96)
- A drawer stays open while its grip is held outside the window and returns to rest if the drag is cancelled. (#119)

## [0.1.3] - 2026-12-03

System notifications, bringing windows forward with badges and attention requests, rich text paragraphs, scroll areas that stay at their end, integrated title bars on macOS, custom areas that take focus and text, macOS text at the width the system draws it, and keys and assistive technology requests handled in the order they arrive.

### Added

- The new `cpui-notify` crate shows system notifications on macOS, iOS, Windows and Linux, replaces or removes them by key, and reports which one the user clicked. (#78)
- `Ui::focus_window` brings a window to the front, `Ui::request_attention` asks for the user's attention with a bouncing Dock icon or a flashing taskbar button, and `Ui::set_badge` shows a count on the application's icon. (#77)
- `Ui::rich_text` lays out one paragraph of bold, italic, inline code, colored text, links and tags that wraps, selects and copies as one text, with links and tags reachable by keyboard and screen readers and reporting the key they were given when clicked. (#76)
- `.stick_to_end()` keeps a scroll area or list at its end while it is there, so new lines stay in view as in a chat or a log, and `Ui::is_scrolled_to_end` and `Ui::scroll_to_end` read and set that. (#75)
- `Options::integrated_title_bar` extends the content of a macOS window into its title bar, `Ui::title_bar_insets` keeps controls clear of the window buttons, and `drag_window` on a container moves the window by its empty space. (#71)
- `Ui::custom_area` declares an area drawn in `App::paint` that can take keyboard focus, keys and input method text, and `Ui::set_ime_caret` opens the candidate window at its caret. (#70)
- `Ui::font_system` measures text and places carets during layout with the fonts the window draws with, `Ui::scale_factor` gives the display scale before drawing, and `cpui` exports `FontSystem`, `TextDirection` and `TextCluster`. (#67)
- `clicks()` on a widget or its `Response` returns how many clicks in a row this frame's click completes, so custom widgets can tell single, double and triple clicks apart. (#66)
- `Ui::animate_with` gives a transition its own duration and curve, set with `Motion` and `Easing`, including cubic Bézier curves. (#57)
- `Ui::clipboard_text` reads text from the clipboard. (#56)
- `Options::max_size` limits how large the user can make a window, and `Options::always_on_top` with `Ui::set_always_on_top` keeps a window above others. (#55)
- `Ui::scroll_to_row` scrolls a list to a row, even one far from the view, and `Ui::scroll_into_view` scrolls a widget into view without focusing it. (#54)
- `Input::push_key` adds an editing key after the text typed so far, so frames driven by hand keep the order of keys and text. (#53)

### Changed

- Setting the same window title again, as a frame may, no longer allocates or sets it on the window again. (#77)
- Comboboxes search large option lists faster for queries containing Han characters. (#60)
- Opening large combobox lists is faster when the search field is empty. (#59)
- Searching large combobox lists is faster when labels start with ASCII text. (#58)
- Closed, unfocused comboboxes take less time to redraw. (#50)

### Deprecated

- `Ui::custom` and `CustomOptions` are deprecated in favor of `Ui::custom_area`, whose `opaque` and `revision` take the same settings, and will be removed in 0.2.0 at the earliest. (#84)

### Fixed

- Text in variable fonts with an optical-size axis, such as the macOS system font, now uses the design the font has for its size, so small text is no longer about 10% narrower than in other apps. (#83)
- A disabled widget whose only accessible description comes from its `aria_*` settings is reported to assistive technology as disabled. (#70)
- Several requests from assistive technology before the same frame each apply to their own control, in the order they arrived, instead of one replacing another or stepping the wrong slider. (#61)
- Keys and text that arrive before the same frame take effect in the order they were typed, so Backspace no longer removes a later character, text typed after Tab goes to the next field, and text typed after Enter follows what Enter did. (#53)
- Pressing an arrow key right after Home or End on tabs no longer lands on the wrong tab. (#52)

## [0.1.2] - 2026-11-30

Visual caret movement in right-to-left text, CJK punctuation that follows the text around it, less copying per frame on Windows and Wayland, and fixes for windows that stayed hidden on Windows, crashes, quitting on macOS, non-Latin keyboard layouts and input methods.

### Added

- `Frame::text_in`, `Frame::measure_in` and `Frame::advances_in` lay out part of a text with its punctuation decided from all of it. (#43)

### Changed

- Left and Right move the caret in visual order in right-to-left and mixed text, by character and by word, and reach every position. (#32, #38, #39)
- Text is shaped word by word from a cache, so long text measures faster, and kerning no longer applies across spaces. (#43)
- On Windows and Wayland, a frame now hands only the areas it changed to the system instead of the whole window, and in browsers each changed area is sent on its own. (#49)

### Fixed

- On Windows, application windows no longer stay hidden at startup. (#18)
- Animations no longer crash on displays that report a 0 Hz refresh rate, as in virtual machines or over Remote Desktop. (#19)
- With a screen reader on, items that share a key no longer crash the application. (#20)
- On macOS, the Quit menu item, Command + Q and the Dock ask `App::close_requested` for each window before quitting. (#21)
- On Windows and X11, keys still held when a window gains focus no longer act in it. (#22)
- Shortcuts such as Ctrl + C work on Russian, Greek, Hebrew and other non-Latin keyboard layouts. (#24)
- On Windows and X11, the input method's candidate window stays at the text after a scale change, and on Windows after switching windows. (#26)
- Modal dialogs keep keyboard and assistive technology input inside the active dialog. (#29)
- Read-only text inputs no longer offer assistive technology a set-value action. (#37)
- On Linux, the dark appearance applies even when the desktop portal answers late, as at the first launch after login. (#23)
- On Windows, the title bar and the content follow appearance changes made at run time. (#25)
- On Windows, a minimized window with a running animation no longer keeps a processor core busy. (#34)
- `Frame::cell_char` keeps glyphs wider than their cells inside them, such as ambiguous-width symbols in CJK monospaced fonts. (#36)
- Sliders reach their upper end when the step does not divide the range, and keep large integer values apart. (#31)
- Calendars leave cells before year 1 and after year 9999 blank. (#30)
- On the web, clicks land on the control under the pointer when the browser emulates a device. (#28)
- On Linux, file dialog results no longer reach another window after the one that opened the dialog closed. (#33)
- Punctuation such as `—` and `“ ”` now takes the font of the CJK text around it, whether or not the line also has Latin letters. (#43)
- Screen readers and other assistive tools can now set a number input to a number, not only to text. (#46)

## [0.1.1] - 2026-11-29

Faster long trees, selects and text inputs, input method text for editors that draw their own text, platform font sizes, and fixes.

### Added

- `FontSystem::revision`, which changes whenever the fonts change, for caches of measurements. (#3)
- Canvases take typed text and input method composition with `Canvas::ime`, so an editor that draws its own text needs no hidden text input. (#6)

### Changed

- Long trees, open selects and comboboxes build and shape only what is near view: a tree of 100,000 items takes about 3 ms a frame instead of 690 ms. (#3)
- Multiline inputs wrap again only the paragraphs an edit changes: about 1.5 ms per keystroke instead of 200 ms in a text of 100,000 lines. (#3)
- A field with an error frames its control in the danger color; `Field::error_frame(false)` keeps only the message. (#8)
- Switches, checkboxes and radios respond to hover and press. (#9)
- An empty state sets its icon in a tile, under a larger title. (#10)
- The default font sizes follow the platform, 13 px on macOS and 14 px elsewhere; `with_font_size` sets one size everywhere. (#11)
- `Theme::with_font_size` keeps control and row heights for text below 14 px; set `control_height` and `row_height` for smaller ones. (#11)

### Fixed

- A multiline input no longer wraps its text one character per line in its first frame. (#3)
- Screen readers announce tree items at their real level. (#4)
- Text in tinted badges and alerts meets the 4.5:1 contrast of WCAG AA in every tone. (#7)
- Without fontconfig, as on Windows and Android, a font set by name uses its regular face, not a bold or medium one. (#13)

## [0.1.0] - 2026-11-28

The first release.

### Added

#### Framework

- **Immediate mode.** The interface is declared every frame, and a frame is rebuilt until it settles, so what is presented always matches the state.
- **Efficient redraws.** Nothing is drawn while idle, only changed regions are redrawn, large redraws use several threads, and a stable frame allocates no memory.
- **Windows and applications.** Window options, full screen, window icons, several windows per application, wake-ups from background threads, close confirmation and system file dialogs on macOS, Windows and Linux.
- **Offscreen rendering** for tests and screenshots through `Offscreen`.

#### Layout

- Rows, columns and stacks whose children fit their content, fill the remaining space or take a fixed size, with minimum and maximum sizes and aspect ratios.
- Alignment along and across the main axis, including baselines and even spacing; per-child alignment, layout priority and offset; separate horizontal and vertical gaps.
- Wrapping flows, adaptive and fixed-column grids with spans, layouts chosen by available width, overlays, scrolling in either direction, virtual lists and resizable panes.

#### Widgets

- **Text and display:** text, headings and titles; icons (290 built in, in 17 categories) and images; avatars and avatar groups; badges, alerts, key hints, skeletons, spinners, progress bars and empty states.
- **Inputs:** buttons in six variants and three sizes; text inputs (single-line, multi-line, password, read-only, with icons and a clear button); number inputs; checkboxes with an indeterminate state; radio buttons; switches; toggles and toggle groups; sliders and range sliders; color pickers; selects and comboboxes with single or multiple selection; calendars and date pickers for single days or ranges.
- **Navigation:** tabs in two variants, sidebar items, collapsible sections and accordions.
- **Forms:** fields with a label, description and error, and forms that align their labels.
- **Data:** tables with sorting, multiple selection and resizable columns; trees; virtual lists.
- **Overlays and menus:** popovers, dialogs, sheets, drawers, alert dialogs, dropdown menus, context menus, a menu bar, tooltips, and toasts at any of six positions.
- **Custom drawing:** canvases and custom-drawn areas.

#### Text

- Line breaking for Chinese, Japanese and Korean with punctuation rules, and by word for Thai, Lao, Khmer and Myanmar behind the `word-break` feature.
- Shaping and bidirectional layout for Arabic, Hebrew and similar scripts; kerning and ligatures for Latin, Greek and Cyrillic, with ligatures disabled in monospaced text.
- Emoji, nine font weights from thin to black, and automatic fallback to system fonts for characters the configured fonts lack. On Linux, fonts are found through fontconfig.
- Truncation, selection, the clipboard and input methods, with touch selection handles and an edit menu on phones.

#### Fonts

- `Options::font` and `Options::mono_font` add fonts by name, file, bytes or generic family ahead of the system fonts. `Options::fonts` takes a complete `FontSet`, including the language used for Han glyph forms (`cjk_language`) and additional `FontStack`s for other kinds of text.
- Text widgets choose a font kind with `.font` and a weight with `.font_weight` or `.font_thin` to `.font_black`. A `Font` draws and measures text in a `Painter` or `Frame`.
- `installed_fonts` lists the installed families, and `OutlineFonts` provides glyph outlines.

#### Input

- Mouse, wheel, and touch with inertia and long press; keyboard focus and navigation; dropped files.
- Actions with user-configurable keymaps.

#### Themes

- Light and dark themes built from design tokens, following the system appearance as it changes, including through the XDG desktop portal on Linux.
- Custom themes, five gray families (`BaseColor`), accent color, font size, radius and compact density.
- A shared control height, row height, radius and focus ring for every widget, with transitions for hover, focus, state and theme changes.

#### Accessibility

- Roles, names and states for every widget through AccessKit, and actions from assistive technology: clicking, focusing and setting values. `aria_label` and `alt` set names.
- Arrow-key navigation within radio and toggle groups, each a single Tab stop. Focus returns to the trigger when a dialog or sheet closes.

#### Internationalization

- The framework's own text comes from a `Locale`, with English, Simplified Chinese, Traditional Chinese, Japanese and Korean built in. `Locale::for_language` and `Locale::system` select one by language tag or system language, and `preferred_languages` returns the user's languages.
- Application text is translated with Fluent files behind the `i18n` feature. `Translations` installs them in the user's language, `t!` looks up messages with arguments and plural forms, `Ui::set_language` switches languages at runtime, and `Translations::check` reports missing or inconsistent messages. Messages without arguments do not allocate.

#### Custom widgets

- A canvas can take keyboard focus and keys (`focusable`, `keys`, `Ui::key_pressed_on`) and describe itself to assistive technology (`aria_role`, `aria_value`, `aria_range`, also available on any `Element`).
- `Element::with` lets widget libraries add chained settings, `Ui::tooltip` shows a tooltip that follows the pointer, and `Style::focus_ring`, `Style::item` and `Style::dimmed` provide the built-in looks.

#### Icons

- `cpui-icons`, a crate with no dependencies that supports `no_std`: 290 line icons on a 24 × 24 grid as `Shape`s (lines, circles and arcs), each with a name, search keywords and a `Category`, and, with the `std` feature, SVG output. CPUI re-exports `IconName` and `IconCategory` and draws the icons from them.

#### Images and dates

- `Bitmap::from_png` and `Bitmap::from_jpeg`, behind the `png` and `jpeg` features.
- `Date`, a calendar day without a time or time zone.

#### Rendering (`cpui-render`)

- Monospaced cell drawing for terminals and editors: `Frame::cell_char`, `cell_text`, `cell_sequence` and `cell_ligatures`, with `clusters` returning `TextCluster`s and the number of cells each needs.
- Window background images through `Wallpaper` and `Renderer::set_wallpaper`.
- Effects: `Frame::capture` to restore or blend drawn pixels, `with_fade`, `checker` for transparency backdrops, `Renderer::set_zoom`, and `draw_transparent` for icons with alpha.
- `FontSystem` loads fonts and measures text independently of any window, and can be shared between renderers.

#### Platforms

- macOS, Windows and Linux.
- Experimental iOS and Android support, including input methods and system insets, with Xcode and Gradle projects to copy for packaging.

#### Documentation

- Guides in English and Chinese, published at [cpui.io](https://cpui.io), and a runnable example for every public item.

[0.3.0]: https://github.com/DEEIX-AI/cpui/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/DEEIX-AI/cpui/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/DEEIX-AI/cpui/compare/v0.1.4...v0.2.0
[0.1.4]: https://github.com/DEEIX-AI/cpui/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/DEEIX-AI/cpui/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/DEEIX-AI/cpui/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/DEEIX-AI/cpui/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/DEEIX-AI/cpui/releases/tag/v0.1.0
