//! The harness: an app, its interface state and what it draws into, with a clock of their own.

use std::time::{Duration, Instant};

use cpui::accesskit::Role;
use cpui::{
    App, Context, FontSet, FrameOutput, Key, KeyCode, Length, Mods, Offscreen, Shortcut, Snapshot,
    TextAntialias, Theme,
};

use crate::element::{Element, names};
use crate::snapshot;

/// The time between two frames of a 60 Hz display.
const REFRESH: Duration = Duration::from_nanos(1_000_000_000 / 60);
/// How long [`Harness::settle`] goes on before it gives up.
const SETTLE_LIMIT: Duration = Duration::from_secs(10);

/// How a [`Harness`] is set up, for [`Harness::with`]: a window of 800 × 600 logical pixels at
/// scale 1, as [`Options`](cpui::Options) opens one, the light theme, the fonts of
/// [`fonts`](crate::fonts) and no transitions.
///
/// # Examples
///
/// ```
/// use cpui::Theme;
/// use cpui_test::{Harness, Setup};
///
/// # struct Hello;
/// # impl cpui::App for Hello {
/// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
/// #         ui.text("Hello");
/// #     }
/// # }
/// let setup = Setup::new().size(360, 640).scale(2.0).theme(Theme::dark());
/// let harness = Harness::with(setup, Hello);
/// assert_eq!(harness.snapshot().width, 720);
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct Setup {
    size: (f32, f32),
    scale: f32,
    theme: Theme,
    fonts: FontSet,
    motion: bool,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup::new()
    }
}

impl Setup {
    /// Creates the default setup.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Setup};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Hello");
    /// #     }
    /// # }
    /// let harness = Harness::with(Setup::new(), Hello);
    /// assert_eq!((harness.snapshot().width, harness.snapshot().height), (800, 600));
    /// ```
    pub fn new() -> Setup {
        Setup {
            size: (800.0, 600.0),
            scale: 1.0,
            theme: Theme::light(),
            fonts: crate::fonts(),
            motion: false,
        }
    }

    /// Sets the size of the window in logical pixels.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Setup};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Hello");
    /// #     }
    /// # }
    /// let harness = Harness::with(Setup::new().size(320, 200), Hello);
    /// assert_eq!((harness.snapshot().width, harness.snapshot().height), (320, 200));
    /// ```
    pub fn size(mut self, width: impl Length, height: impl Length) -> Setup {
        self.size = (width.px(), height.px());
        self
    }

    /// Sets the scale factor of the screen: 2 draws each logical pixel as four.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Setup};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Hello");
    /// #     }
    /// # }
    /// let harness = Harness::with(Setup::new().scale(1.5), Hello);
    /// assert_eq!(harness.snapshot().width, 1200);
    /// ```
    pub fn scale(mut self, scale: f32) -> Setup {
        self.scale = scale;
        self
    }

    /// Sets the theme. Its transitions are off unless [`Setup::motion`] keeps them.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui::Theme;
    /// use cpui_test::{Harness, Setup};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Hello");
    /// #     }
    /// # }
    /// let harness = Harness::with(Setup::new().theme(Theme::dark()), Hello);
    /// assert!(harness.ctx.theme().is_dark());
    /// ```
    pub fn theme(mut self, theme: Theme) -> Setup {
        self.theme = theme;
        self
    }

    /// Sets the fonts, such as the app's own, or [`fonts`](crate::fonts) with one added for a
    /// script they lack. Characters that none of them has are drawn with a font of the machine,
    /// as are all with `FontSet::default()`, and then differ from one machine to another.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui::FontSpec;
    /// use cpui_test::{Harness, Setup};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Hello");
    /// #     }
    /// # }
    /// let mut fonts = cpui_test::fonts();
    /// // Geist Mono for the interface too.
    /// fonts.ui = fonts.mono.clone();
    /// let harness = Harness::with(Setup::new().fonts(fonts), Hello);
    /// ```
    pub fn fonts(mut self, fonts: FontSet) -> Setup {
        self.fonts = fonts;
        self
    }

    /// Keeps the theme's transitions, to test how something moves: [`Harness::advance`] and
    /// [`Harness::settle`] run them. Without it a change shows at once, in the frame it is made;
    /// with it, what an action starts, such as a popover fading in, shows once time has passed.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role, Setup};
    ///
    /// # struct Settings(bool);
    /// # impl cpui::App for Settings {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.switch(&mut self.0, "Wi-Fi");
    /// #     }
    /// # }
    /// let mut harness = Harness::with(Setup::new().motion(true), Settings(false));
    /// // The thumb is on its way, so the interface asks for the next frame.
    /// assert!(harness.click(Role::Switch, "Wi-Fi").repaint);
    /// assert!(!harness.settle().repaint);
    /// ```
    pub fn motion(mut self, motion: bool) -> Setup {
        self.motion = motion;
        self
    }
}

/// An app running without a window, for a test to drive.
///
/// It is created with its first frame drawn. A test then finds widgets by role and name, as
/// assistive technology does, and acts on them with the pointer and the keyboard, as a user does.
///
/// Each action draws the frames its input takes, a click one for the press and one for the
/// release, and returns what the last of them asked of the window. A frame rebuilds the
/// interface until it is stable, so what an action leads to is there when it returns.
///
/// Time is the harness's own: it starts when the harness is created and passes only in
/// [`advance`](Harness::advance) and [`settle`](Harness::settle), so a test runs the same on a
/// fast machine and a slow one.
///
/// # Examples
///
/// ```
/// use cpui::{App, Ui};
/// use cpui_test::{Harness, Role};
///
/// struct Counter(u32);
///
/// impl App for Counter {
///     fn ui(&mut self, ui: &mut Ui<'_>) {
///         if ui.button("Add one").clicked() {
///             self.0 += 1;
///         }
///         ui.text(format!("Count {}", self.0));
///     }
/// }
///
/// let mut harness = Harness::new(Counter(0));
/// harness.click(Role::Button, "Add one");
/// assert_eq!(harness.app.0, 1);
/// assert!(harness.find(Role::Label, "Count 1").is_some());
/// ```
pub struct Harness<A: App> {
    /// The app, to read what the interface did to it. After changing it, draw a
    /// [`frame`](Harness::frame).
    pub app: A,
    /// The state of the interface, for what the harness has no method for: input a window
    /// reports that is set in [`ctx.input`](Context::input) before a [`frame`](Harness::frame),
    /// such as a touch or files dropped, the theme, the language. A theme set here brings its
    /// transitions with it.
    pub ctx: Context,
    target: Offscreen,
    size: (f32, f32),
    scale: f32,
    fonts: FontSet,
    now: Instant,
    /// What the last frame returned.
    output: FrameOutput,
}

impl<A: App> Harness<A> {
    /// Runs `app` with the default [`Setup`].
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Hello");
    /// #     }
    /// # }
    /// let harness = Harness::new(Hello);
    /// assert!(harness.find(Role::Label, "Hello").is_some());
    /// ```
    pub fn new(app: A) -> Harness<A> {
        Harness::with(Setup::new(), app)
    }

    /// Runs `app` as `setup` says.
    ///
    /// # Panics
    ///
    /// Panics when the fonts of the setup hold no usable font.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Setup};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Hello");
    /// #     }
    /// # }
    /// let harness = Harness::with(Setup::new().size(480, 320), Hello);
    /// assert_eq!(harness.snapshot().width, 480);
    /// ```
    pub fn with(setup: Setup, app: A) -> Harness<A> {
        let Setup {
            size,
            scale,
            mut theme,
            fonts,
            motion,
        } = setup;
        if !motion {
            theme.motion = 0.0;
        }
        let mut ctx = Context::new(theme);
        // The system's setting differs from one machine to another.
        ctx.set_text_antialias(TextAntialias::Grayscale);
        let (mut app, mut target, now) = (app, target(size, scale, &fonts), Instant::now());
        ctx.input.time = Some(now);
        let output = ctx.frame(&mut target, &mut app);
        Harness {
            app,
            ctx,
            target,
            size,
            scale,
            fonts,
            now,
            output,
        }
    }

    /// Draws a frame, at the time the clock stands at: after changing [`app`](Harness::app) or
    /// input in [`ctx`](Harness::ctx), or for the frame after an action's.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text(format!("Count {}", self.0));
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.app.0 = 5;
    /// harness.frame();
    /// assert!(harness.find(Role::Label, "Count 5").is_some());
    /// ```
    pub fn frame(&mut self) -> FrameOutput {
        self.ctx.input.time = Some(self.now);
        self.output = self.ctx.frame(&mut self.target, &mut self.app);
        self.output.clone()
    }

    /// The time the harness's clock stands at: the time of the last frame, and of the next
    /// until the clock is moved.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    ///
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Toolbar;
    /// # impl cpui::App for Toolbar {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.button("Save").tooltip("Writes the file");
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Toolbar);
    /// let start = harness.now();
    /// // The interface asks to be drawn again when the tooltip is due.
    /// let due = harness.hover(Role::Button, "Save").wake.unwrap();
    /// assert!(due > start);
    /// harness.advance(Duration::from_secs(1));
    /// assert_eq!(harness.now(), start + Duration::from_secs(1));
    /// ```
    #[must_use]
    pub fn now(&self) -> Instant {
        self.now
    }

    /// What the last frame asked of the window, which the action that drew it returned too. Right
    /// after the harness is created it is the first frame's: the title an app sets as it starts,
    /// or a window it opens.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::Harness;
    ///
    /// # struct Editor;
    /// # impl cpui::App for Editor {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.set_title("Untitled");
    /// #     }
    /// # }
    /// let harness = Harness::new(Editor);
    /// assert_eq!(harness.output().title.as_deref(), Some("Untitled"));
    /// ```
    #[must_use]
    pub fn output(&self) -> &FrameOutput {
        &self.output
    }

    /// Resizes the window to `width` × `height` logical pixels and draws a frame, as when a user
    /// drags its edge.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.button("Save").w_fill();
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Hello);
    /// let wide = harness.get(Role::Button, "Save").rect().w;
    /// harness.resize(400, 600);
    /// assert_eq!(harness.get(Role::Button, "Save").rect().w, wide - 400.0);
    /// ```
    pub fn resize(&mut self, width: impl Length, height: impl Length) -> FrameOutput {
        self.size = (width.px(), height.px());
        // The state of the interface is in the context: a target holds only pixels.
        self.target = target(self.size, self.scale, &self.fonts);
        self.frame()
    }

    /// Lets `time` pass and draws the frames a window would in it: one each refresh of a 60 Hz
    /// display while the interface asks for the next, one whenever a time it waits for comes, as
    /// for a tooltip or a toast that leaves, and one at the end, a refresh or more after the one
    /// before it.
    ///
    /// It is the interface's time that passes. An app that reads the system's clock is not
    /// moved by it.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::time::Duration;
    ///
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.button("Save").tooltip("Writes the file");
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Hello);
    /// harness.hover(Role::Button, "Save");
    /// assert!(harness.find(Role::Label, "Writes the file").is_none());
    ///
    /// harness.advance(Duration::from_secs(1));
    /// assert!(harness.find(Role::Label, "Writes the file").is_some());
    /// ```
    pub fn advance(&mut self, time: Duration) -> FrameOutput {
        let end = self.now + time;
        loop {
            // No sooner than a display shows the next frame, which also keeps a time already
            // past from holding the clock in place.
            let refresh = self.now + REFRESH;
            let next = match (self.output.repaint, self.output.wake) {
                (true, _) => refresh,
                (false, Some(wake)) => wake.max(refresh),
                (false, None) => break,
            };
            // The frame at the end follows, and a display shows no two closer than a refresh.
            if next + REFRESH > end {
                break;
            }
            self.now = next;
            self.frame();
        }
        self.now = end;
        self.frame()
    }

    /// Draws a frame, then one each refresh of a 60 Hz display for as long as the interface asks
    /// for the next right away: until a transition has run, a scroll has come to rest.
    ///
    /// # Panics
    ///
    /// Panics when the interface still asks after 10 seconds: something moves without end, such
    /// as a spinner. Let a time pass with [`advance`](Harness::advance) instead.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role, Setup};
    ///
    /// # struct Settings(bool);
    /// # impl cpui::App for Settings {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.switch(&mut self.0, "Wi-Fi");
    /// #     }
    /// # }
    /// let mut harness = Harness::with(Setup::new().motion(true), Settings(false));
    /// harness.click(Role::Switch, "Wi-Fi");
    /// // The thumb has slid across.
    /// assert!(!harness.settle().repaint);
    /// ```
    #[track_caller]
    pub fn settle(&mut self) -> FrameOutput {
        let end = self.now + SETTLE_LIMIT;
        let mut output = self.frame();
        while output.repaint {
            assert!(
                self.now < end,
                "the interface still asks for the next frame after {SETTLE_LIMIT:?}: something \
                 moves without end, such as a spinner"
            );
            self.now += REFRESH;
            output = self.frame();
        }
        output
    }

    /// The pixels of the last frame.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui::Theme;
    /// use cpui_test::{Harness, Setup};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, _: &mut cpui::Ui<'_>) {}
    /// # }
    /// let harness = Harness::with(Setup::new().theme(Theme::dark()), Hello);
    /// let corner = harness.snapshot().pixels[0];
    /// assert!((corner >> 16) & 0xff < 0x40, "a dark background");
    /// ```
    #[must_use]
    pub fn snapshot(&self) -> &Snapshot {
        self.target.snapshot()
    }

    /// Compares what the last frame drew with the reference image `name`, a PNG file in the
    /// package under test at `tests/snapshots/<system>/<name>.png`, where the system is `macos`,
    /// `windows` or `linux`: text is drawn as each system draws it, so each has its own images.
    /// Every pixel has to be the same.
    ///
    /// Running the test with `CPUI_UPDATE_SNAPSHOTS=1` records what is drawn as the reference
    /// instead. Commit the references with the tests.
    ///
    /// # Panics
    ///
    /// Panics when a pixel differs, the size does, or there is no reference yet. What was drawn
    /// is then left beside the reference as `<name>.new.png`, and with it `<name>.diff.png`, which
    /// marks the pixels that differ in red; keep both out of version control.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Settings(bool);
    /// # impl cpui::App for Settings {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.switch(&mut self.0, "Wi-Fi");
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Settings(false));
    /// harness.assert_snapshot("settings");
    /// harness.click(Role::Switch, "Wi-Fi");
    /// harness.assert_snapshot("settings-wifi-on");
    /// ```
    #[track_caller]
    pub fn assert_snapshot(&self, name: &str) {
        let image = self.snapshot();
        let (path, pixels) = (snapshot::reference(name), snapshot::rgba(image));
        let checked = snapshot::check(
            &path,
            image.width,
            image.height,
            &pixels,
            snapshot::records(),
        );
        if let Err(problem) = checked {
            panic!("snapshot {name:?}: {problem}");
        }
    }
}

/// A target of `size` logical pixels at `scale`, drawing with `fonts`.
fn target(size: (f32, f32), scale: f32, fonts: &FontSet) -> Offscreen {
    match Offscreen::with_fonts(size.0, size.1, scale, fonts) {
        Ok(target) => target,
        Err(problem) => panic!("the harness has nothing to draw with: {problem}"),
    }
}

/// Finding widgets.
impl<A: App> Harness<A> {
    /// The widget of `role` named `name`: by its label, or text by its words, which have the
    /// role `Label`. The name has to match in full.
    ///
    /// What is not shown to assistive technology is not found, such as what lies behind an open
    /// dialog.
    ///
    /// Called for nothing but this, it asserts that the widget is there.
    ///
    /// # Panics
    ///
    /// Panics when no widget is such, naming those of the role that are there, and when several
    /// are: a test that acts on the first of them by chance tells little. Tell them apart with
    /// [`all`](Harness::all).
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Form(String);
    /// # impl cpui::App for Form {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.field("Name").children(|ui| {
    /// #             ui.text_input(&mut self.0);
    /// #         });
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Form("Ada".into()));
    /// assert_eq!(harness.get(Role::TextInput, "Name").node.value(), Some("Ada"));
    /// ```
    #[track_caller]
    pub fn get(&self, role: Role, name: &str) -> Element {
        if let Some(element) = self.find(role, name) {
            return element;
        }
        let there = self.all(role);
        if there.is_empty() {
            panic!("no {role:?} is shown");
        }
        panic!(
            "no {role:?} is named {name:?}: those shown are {}",
            names(&there)
        );
    }

    /// Like [`get`](Harness::get), with `None` when there is no such widget: to tell that
    /// something is not shown.
    ///
    /// # Panics
    ///
    /// Panics when several widgets are such.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Hello;
    /// # impl cpui::App for Hello {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text("Saved");
    /// #     }
    /// # }
    /// let harness = Harness::new(Hello);
    /// assert!(harness.find(Role::Label, "Saved").is_some());
    /// assert!(harness.find(Role::Label, "Failed").is_none());
    /// ```
    #[track_caller]
    #[must_use]
    pub fn find(&self, role: Role, name: &str) -> Option<Element> {
        let mut found = self.all(role);
        found.retain(|element| element.name() == Some(name));
        assert!(
            found.len() <= 1,
            "{} widgets with the role {role:?} are named {name:?}: tell them apart with `all`",
            found.len()
        );
        found.pop()
    }

    /// The one widget of `role`, whatever its name.
    ///
    /// # Panics
    ///
    /// Panics when there is none, or more than one.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Form(String);
    /// # impl cpui::App for Form {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.text_input(&mut self.0);
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Form(String::new()));
    /// harness.click_at(harness.only(Role::TextInput).center());
    /// harness.type_text("Ada");
    /// assert_eq!(harness.app.0, "Ada");
    /// ```
    #[track_caller]
    pub fn only(&self, role: Role) -> Element {
        let mut found = self.all(role);
        match found.len() {
            1 => found.remove(0),
            0 => panic!("no {role:?} is shown"),
            n => panic!(
                "{n} widgets with the role {role:?} are shown: {}",
                names(&found)
            ),
        }
    }

    /// Every widget of `role`, in the order they are declared; what is declared later, such as a
    /// popup, comes later.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct List;
    /// # impl cpui::App for List {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         for name in ["Open", "Save", "Close"] {
    /// #             ui.button(name);
    /// #         }
    /// #     }
    /// # }
    /// let harness = Harness::new(List);
    /// let buttons = harness.all(Role::Button);
    /// let names: Vec<_> = buttons.iter().filter_map(|button| button.name()).collect();
    /// assert_eq!(names, ["Open", "Save", "Close"]);
    /// ```
    #[must_use]
    pub fn all(&self, role: Role) -> Vec<Element> {
        let nodes = self.ctx.accessibility().nodes.into_iter();
        nodes
            .filter(|(_, node)| node.role() == role)
            .map(|(id, node)| Element { id, node })
            .collect()
    }

    /// The widget that has the keyboard.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui::Key;
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct List;
    /// # impl cpui::App for List {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.button("Open");
    /// #         ui.button("Save");
    /// #     }
    /// # }
    /// let mut harness = Harness::new(List);
    /// harness.key(Key::Tab);
    /// harness.key(Key::Tab);
    /// assert_eq!(harness.focused().unwrap().name(), Some("Save"));
    /// ```
    #[must_use]
    pub fn focused(&self) -> Option<Element> {
        let tree = self.ctx.accessibility();
        let mut nodes = tree.nodes.into_iter();
        let (id, node) = nodes.find(|(id, _)| *id == tree.focus)?;
        // Nothing focused is reported as the window.
        (node.role() != Role::Window).then_some(Element { id, node })
    }

    /// Where the pointer goes to act on the widget of `role` named `name`.
    #[track_caller]
    fn point(&self, role: Role, name: &str) -> (f32, f32) {
        let (x, y) = self.get(role, name).center();
        let (width, height) = self.size;
        assert!(
            (0.0..width).contains(&x) && (0.0..height).contains(&y),
            "the {role:?} named {name:?} is outside the window, at ({x}, {y}): scroll it into \
             view first"
        );
        (x, y)
    }
}

/// The pointer.
impl<A: App> Harness<A> {
    /// Clicks the widget of `role` named `name`, found as by [`get`](Harness::get): the pointer
    /// goes to its middle, presses in one frame and lets go in the next.
    ///
    /// The click goes where a user's would: to what covers the middle, if anything does, and a
    /// disabled widget does nothing with it. A second click in the same place before time has
    /// passed is a double click.
    ///
    /// # Panics
    ///
    /// Panics when there is no such widget or several, and when its middle is outside the
    /// window.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Add one").clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.click(Role::Button, "Add one");
    /// assert_eq!(harness.app.0, 1);
    /// ```
    #[track_caller]
    pub fn click(&mut self, role: Role, name: &str) -> FrameOutput {
        self.click_at(self.point(role, name))
    }

    /// Clicks the widget of `role` named `name` twice in one place, with no time between.
    ///
    /// # Panics
    ///
    /// Panics as [`click`](Harness::click) does.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Open").double_clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.double_click(Role::Button, "Open");
    /// assert_eq!(harness.app.0, 1);
    /// ```
    #[track_caller]
    pub fn double_click(&mut self, role: Role, name: &str) -> FrameOutput {
        let at = self.point(role, name);
        self.click_at(at);
        self.click_at(at)
    }

    /// Clicks the widget of `role` named `name` with the secondary button, as for its context
    /// menu.
    ///
    /// # Panics
    ///
    /// Panics as [`click`](Harness::click) does.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("File").secondary_clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.secondary_click(Role::Button, "File");
    /// assert_eq!(harness.app.0, 1);
    /// ```
    #[track_caller]
    pub fn secondary_click(&mut self, role: Role, name: &str) -> FrameOutput {
        self.secondary_click_at(self.point(role, name))
    }

    /// Moves the pointer onto the widget of `role` named `name`.
    ///
    /// # Panics
    ///
    /// Panics as [`click`](Harness::click) does.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Toolbar(bool);
    /// # impl cpui::App for Toolbar {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         self.0 = ui.button("Save").hovered();
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Toolbar(false));
    /// harness.hover(Role::Button, "Save");
    /// assert!(harness.app.0);
    /// ```
    #[track_caller]
    pub fn hover(&mut self, role: Role, name: &str) -> FrameOutput {
        self.move_to(self.point(role, name))
    }

    /// Clicks at a point of the window, in logical pixels: a press there in one frame and the
    /// release in the next.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Add one").clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// let button = harness.get(Role::Button, "Add one").rect();
    /// harness.click_at((button.x + 4.0, button.y + 4.0));
    /// assert_eq!(harness.app.0, 1);
    /// ```
    pub fn click_at(&mut self, at: (f32, f32)) -> FrameOutput {
        self.press_at(at);
        self.release_at(at)
    }

    /// Clicks at a point with the secondary button.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("File").secondary_clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.secondary_click_at(harness.get(Role::Button, "File").center());
    /// assert_eq!(harness.app.0, 1);
    /// ```
    pub fn secondary_click_at(&mut self, at: (f32, f32)) -> FrameOutput {
        self.ctx.input.pointer = Some(at);
        self.ctx.input.secondary = true;
        self.frame()
    }

    /// Presses the primary button at a point and keeps it down, to begin a drag.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Mixer(f32);
    /// # impl cpui::App for Mixer {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.slider(&mut self.0, 0.0..=100.0).aria_label("Volume");
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Mixer(0.0));
    /// let track = harness.get(Role::Slider, "Volume").rect();
    /// let y = track.y + track.h / 2.0;
    /// harness.press_at((track.x + 2.0, y));
    /// harness.move_to((track.x + track.w / 2.0, y));
    /// harness.release_at((track.x + track.w / 2.0, y));
    /// assert!((40.0..=60.0).contains(&harness.app.0));
    /// ```
    pub fn press_at(&mut self, at: (f32, f32)) -> FrameOutput {
        let input = &mut self.ctx.input;
        input.pointer = Some(at);
        (input.pressed, input.down) = (true, true);
        self.frame()
    }

    /// Moves the pointer to a point, the button as it is: a hover, or with the button down a
    /// drag.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Toolbar(bool);
    /// # impl cpui::App for Toolbar {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         self.0 = ui.button("Save").hovered();
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Toolbar(false));
    /// let button = harness.get(Role::Button, "Save").rect();
    /// harness.move_to((button.x + 2.0, button.y + 2.0));
    /// assert!(harness.app.0);
    /// harness.move_to((button.right() + 20.0, button.y));
    /// assert!(!harness.app.0);
    /// ```
    pub fn move_to(&mut self, at: (f32, f32)) -> FrameOutput {
        self.ctx.input.pointer = Some(at);
        self.frame()
    }

    /// Lets go of the primary button at a point.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Add one").clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// let button = harness.get(Role::Button, "Add one").center();
    /// harness.press_at(button);
    /// assert_eq!(harness.app.0, 0, "not before the button is let go");
    /// harness.release_at(button);
    /// assert_eq!(harness.app.0, 1);
    /// ```
    pub fn release_at(&mut self, at: (f32, f32)) -> FrameOutput {
        let input = &mut self.ctx.input;
        input.pointer = Some(at);
        (input.released, input.down) = (true, false);
        self.frame()
    }

    /// Presses the primary button where the pointer is and keeps it down.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Add one").clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.hover(Role::Button, "Add one");
    /// harness.press();
    /// harness.release();
    /// assert_eq!(harness.app.0, 1);
    /// ```
    pub fn press(&mut self) -> FrameOutput {
        let input = &mut self.ctx.input;
        (input.pressed, input.down) = (true, true);
        self.frame()
    }

    /// Lets go of the primary button where the pointer is.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Add one").clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.press_at(harness.get(Role::Button, "Add one").center());
    /// // Let go away from the button, the press is no click.
    /// harness.move_to((700.0, 500.0));
    /// harness.release();
    /// assert_eq!(harness.app.0, 0);
    /// ```
    pub fn release(&mut self) -> FrameOutput {
        let input = &mut self.ctx.input;
        (input.released, input.down) = (true, false);
        self.frame()
    }

    /// Drags with the primary button from one point to another: a press, the move and the
    /// release, a frame each.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Mixer(f32);
    /// # impl cpui::App for Mixer {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.slider(&mut self.0, 0.0..=100.0).aria_label("Volume");
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Mixer(0.0));
    /// let track = harness.get(Role::Slider, "Volume").rect();
    /// let y = track.y + track.h / 2.0;
    /// harness.drag_at((track.x + 2.0, y), (track.x + track.w / 2.0, y));
    /// assert!((40.0..=60.0).contains(&harness.app.0));
    /// ```
    pub fn drag_at(&mut self, from: (f32, f32), to: (f32, f32)) -> FrameOutput {
        self.press_at(from);
        self.move_to(to);
        self.release_at(to)
    }

    /// Clicks at a point with the middle button: a press there in one frame and the release in
    /// the next.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Tabs(u32);
    /// # impl cpui::App for Tabs {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Notes").middle_clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Tabs(0));
    /// harness.middle_click_at(harness.get(Role::Button, "Notes").center());
    /// assert_eq!(harness.app.0, 1);
    /// ```
    pub fn middle_click_at(&mut self, at: (f32, f32)) -> FrameOutput {
        let input = &mut self.ctx.input;
        input.pointer = Some(at);
        (input.middle_pressed, input.middle_down) = (true, true);
        self.frame();
        let input = &mut self.ctx.input;
        (input.middle_released, input.middle_down) = (true, false);
        self.frame()
    }

    /// Moves the pointer out of the window, which ends a hover.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Toolbar(bool);
    /// # impl cpui::App for Toolbar {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         self.0 = ui.button("Save").hovered();
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Toolbar(false));
    /// harness.hover(Role::Button, "Save");
    /// assert!(harness.app.0);
    /// harness.leave();
    /// assert!(!harness.app.0);
    /// ```
    pub fn leave(&mut self) -> FrameOutput {
        self.ctx.input.pointer = None;
        self.frame()
    }

    /// Scrolls with the pointer at a point, by logical pixels: `dx` rightwards and `dy`
    /// downwards, as a trackpad does.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct List;
    /// # impl cpui::App for List {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.scroll().w_fill().h(200).children(|ui| {
    /// #             for n in 0..100 {
    /// #                 ui.text(format!("Row {n}"));
    /// #             }
    /// #         });
    /// #     }
    /// # }
    /// let mut harness = Harness::new(List);
    /// let before = harness.get(Role::Label, "Row 0").rect().y;
    /// harness.scroll_at((400.0, 100.0), 0.0, 120.0);
    /// assert_eq!(harness.get(Role::Label, "Row 0").rect().y, before - 120.0);
    /// ```
    pub fn scroll_at(&mut self, at: (f32, f32), dx: f32, dy: f32) -> FrameOutput {
        let input = &mut self.ctx.input;
        input.pointer = Some(at);
        (input.scroll_x, input.scroll) = (dx, dy);
        self.frame()
    }
}

/// The keyboard.
impl<A: App> Harness<A> {
    /// Presses a key alone, as [`shortcut`](Harness::shortcut) does with no modifier keys.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui::Key;
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Counter(u32);
    /// # impl cpui::App for Counter {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         if ui.button("Add one").clicked() {
    /// #             self.0 += 1;
    /// #         }
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Counter(0));
    /// harness.key(Key::Tab);
    /// harness.key(Key::Enter);
    /// assert_eq!(harness.app.0, 1);
    /// ```
    pub fn key(&mut self, key: Key) -> FrameOutput {
        self.shortcut(Shortcut::new(key))
    }

    /// Presses a key with modifier keys held, and brings what a window brings with the press: the
    /// shortcut, the editing key it stands for, Shift and the command key held for that frame,
    /// and the character of a key pressed alone.
    ///
    /// What a character key types with Shift or Option depends on the keyboard: give it with
    /// [`type_text`](Harness::type_text). There is no clipboard here: what a copy takes is in the
    /// [`clipboard`](FrameOutput::clipboard) of the frame returned, and what a paste brings is
    /// put in [`ctx.input.text`](cpui::Input::text) before its shortcut.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui::Shortcut;
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Form(String);
    /// # impl cpui::App for Form {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.field("Name").children(|ui| {
    /// #             ui.text_input(&mut self.0);
    /// #         });
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Form("Ada".into()));
    /// harness.click(Role::TextInput, "Name");
    /// harness.shortcut(Shortcut::command('a'));
    /// let output = harness.shortcut(Shortcut::command('x'));
    /// assert_eq!(output.clipboard.as_deref(), Some("Ada"));
    /// assert_eq!(harness.app.0, "");
    /// ```
    pub fn shortcut(&mut self, shortcut: Shortcut) -> FrameOutput {
        let input = &mut self.ctx.input;
        let held = (input.shift, input.command);
        let mods = shortcut.mods;
        // The command key is the one a shortcut made for it holds.
        let command = Shortcut::command(shortcut.key).mods;
        input.shift |= mods.shift;
        input.command |= (command.cmd && mods.cmd) || (command.ctrl && mods.ctrl);
        input.push_shortcut(shortcut);
        if let KeyCode::Char(c) = shortcut.key
            && mods == Mods::default()
        {
            input.text.push(c);
        }
        let output = self.frame();
        (self.ctx.input.shift, self.ctx.input.command) = held;
        output
    }

    /// Holds Shift down for what follows, or lets it go: a click with it extends a selection.
    /// No frame is drawn. A key pressed with Shift needs none of this: give it as
    /// [`Shortcut::shift`] to [`shortcut`](Harness::shortcut).
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # use std::collections::BTreeSet;
    /// # struct Files(BTreeSet<usize>);
    /// # impl cpui::App for Files {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         let columns = [cpui::TableColumn::new("Name")];
    /// #         ui.table(&columns, 5).selection(&mut self.0).show(|row, i| {
    /// #             row.text(format!("File {i}"));
    /// #         });
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Files(BTreeSet::new()));
    /// harness.click(Role::Label, "File 1");
    /// harness.hold_shift(true);
    /// harness.click(Role::Label, "File 3");
    /// harness.hold_shift(false);
    /// assert_eq!(harness.app.0, BTreeSet::from([1, 2, 3]));
    /// ```
    pub fn hold_shift(&mut self, held: bool) {
        self.ctx.input.shift = held;
    }

    /// Holds the command key down for what follows, or lets it go: Command on Apple platforms
    /// and Control elsewhere. A click with it adds a row to a selection or takes it out. No frame
    /// is drawn.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # use std::collections::BTreeSet;
    /// # struct Files(BTreeSet<usize>);
    /// # impl cpui::App for Files {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         let columns = [cpui::TableColumn::new("Name")];
    /// #         ui.table(&columns, 5).selection(&mut self.0).show(|row, i| {
    /// #             row.text(format!("File {i}"));
    /// #         });
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Files(BTreeSet::new()));
    /// harness.click(Role::Label, "File 1");
    /// harness.hold_command(true);
    /// harness.click(Role::Label, "File 3");
    /// harness.hold_command(false);
    /// assert_eq!(harness.app.0, BTreeSet::from([1, 3]));
    /// ```
    pub fn hold_command(&mut self, held: bool) {
        self.ctx.input.command = held;
    }

    /// Shows `preedit` as the text an input method is composing in the widget that has the
    /// keyboard: what is typed before a candidate is chosen. [`type_text`](Harness::type_text)
    /// commits text and ends the composition; an empty `preedit` cancels it. The caret is at the
    /// end of `preedit`: one placed inside it is set in `ctx.input.preedit_cursor`.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Form(String);
    /// # impl cpui::App for Form {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.field("Name").children(|ui| {
    /// #             ui.text_input(&mut self.0);
    /// #         });
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Form(String::new()));
    /// harness.click(Role::TextInput, "Name");
    /// harness.compose("nihao");
    /// assert_eq!(harness.app.0, "", "not text of the app's yet");
    /// harness.type_text("你好");
    /// assert_eq!(harness.app.0, "你好");
    /// ```
    pub fn compose(&mut self, preedit: &str) -> FrameOutput {
        let input = &mut self.ctx.input;
        input.preedit.clear();
        input.preedit.push_str(preedit);
        input.preedit_cursor = None;
        self.frame()
    }

    /// Enters text into the widget that has the keyboard, as typed or as an input method
    /// commits it, which ends a composition. No key presses come with it: a single character
    /// that is a shortcut is pressed with [`shortcut`](Harness::shortcut).
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui::Key;
    /// use cpui_test::{Harness, Role};
    ///
    /// # struct Form(String);
    /// # impl cpui::App for Form {
    /// #     fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
    /// #         ui.field("Name").children(|ui| {
    /// #             ui.text_input(&mut self.0);
    /// #         });
    /// #     }
    /// # }
    /// let mut harness = Harness::new(Form(String::new()));
    /// harness.click(Role::TextInput, "Name");
    /// harness.type_text("Adaa");
    /// harness.key(Key::Backspace);
    /// assert_eq!(harness.app.0, "Ada");
    /// ```
    pub fn type_text(&mut self, text: &str) -> FrameOutput {
        let input = &mut self.ctx.input;
        input.preedit.clear();
        input.preedit_cursor = None;
        input.text.push_str(text);
        self.frame()
    }
}
