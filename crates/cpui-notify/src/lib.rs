//! System notifications for CPUI applications: post, replace and remove them, and learn which one
//! the user clicked.
//!
//! Create one [`Notifications`] with the [`Waker`] from `Ui::waker` and keep it in the
//! application. [`Notifications::send`] posts a [`Notification`] under a key of your choice; a
//! notification sent with the key of one still shown replaces it, and [`Notifications::remove`]
//! takes it back, for example when the request was answered in the window. When the user clicks
//! one, the waker requests a frame and [`Notifications::clicked`] returns its key.
//!
//! | Platform | Service | Notes |
//! |---|---|---|
//! | macOS, iOS | `UNUserNotificationCenter` | Needs an app bundle and the user's permission |
//! | Windows | Toast notifications | Registers an application id for the current user |
//! | Linux and BSD | `org.freedesktop.Notifications` | A session bus and a notification server |
//! | Android, the web | None | [`Notifications::new`] returns [`Error::Unsupported`] |
//!
//! # Examples
//!
//! ```no_run
//! use cpui::{App, Options, Ui};
//! use cpui_notify::{Notification, Notifications};
//!
//! #[derive(Default)]
//! struct Console {
//!     notifications: Option<Notifications>,
//! }
//!
//! impl App for Console {
//!     fn ui(&mut self, ui: &mut Ui<'_>) {
//!         let notifications = self
//!             .notifications
//!             .get_or_insert_with(|| Notifications::new("Console", ui.waker()).unwrap());
//!         if ui.button("Ask for approval").clicked() {
//!             let notification = Notification::new("Approval needed").body("Run the migration?");
//!             if let Err(error) = notifications.send("task-42", notification) {
//!                 eprintln!("cannot notify: {error}");
//!             }
//!         }
//!         for key in notifications.clicked() {
//!             ui.focus_window();
//!             println!("open {key}");
//!         }
//!     }
//! }
//!
//! cpui::run(Options::new("Console"), Console::default()).unwrap();
//! ```

/// Compiles the code in the README and the notifications guide as doc tests.
#[cfg(doctest)]
mod guides {
    #[doc = include_str!("../README.md")]
    mod readme {}

    #[doc = include_str!("../../../docs/notifications.md")]
    mod notifications {}

    #[doc = include_str!("../../../docs/zh-CN/notifications.md")]
    mod notifications_zh {}
}

// The notification server's interface and the toast content are also compiled for tests on
// every system; there, what only the platform code calls is unused.

/// The notification server's interface.
#[cfg(any(
    test,
    all(unix, not(any(target_vendor = "apple", target_os = "android")))
))]
#[cfg_attr(
    not(all(unix, not(any(target_vendor = "apple", target_os = "android")))),
    allow(dead_code)
)]
mod freedesktop;
mod platform;
// Unused where notifications are unsupported.
#[cfg_attr(any(target_os = "android", not(any(unix, windows))), allow(dead_code))]
mod shared;
/// Toast content.
#[cfg(any(test, windows))]
#[cfg_attr(not(windows), allow(dead_code))]
mod toast;

use std::sync::Arc;

pub use cpui::Waker;

use shared::Shared;

/// The system notification center of the application. Create one and keep it.
///
/// Its methods take `&self` and may be called from any thread, so it can be shared with `Arc`.
/// Dropping it stops reporting clicks; notifications already shown stay until the user or the
/// system removes them, so call [`Notifications::clear`] first to take them back.
///
/// # Examples
///
/// ```no_run
/// use cpui_notify::{Notification, Notifications, Waker};
///
/// # let waker = Waker::new(|| {});
/// let notifications = Notifications::new("Console", waker)?;
/// notifications.send("task-42", Notification::new("Review requested"))?;
/// notifications.remove("task-42");
/// # Ok::<(), cpui_notify::Error>(())
/// ```
pub struct Notifications {
    shared: Arc<Shared>,
    backend: platform::Backend,
}

impl Notifications {
    /// Connects to the system's notification service, calling `waker` whenever there is news for
    /// [`Notifications::clicked`] or [`Notifications::permission`].
    ///
    /// `app_name` is the name notifications show on Windows and Linux; macOS and iOS show the
    /// bundle's name. On Windows the application is identified by the process's
    /// `AppUserModelID` if it set one before running, else by the executable's name, which this
    /// registers for the current user under `HKCU\Software\Classes\AppUserModelId`.
    ///
    /// Create one per application: on macOS and iOS a second one takes over the clicks.
    ///
    /// # Errors
    ///
    /// [`Error::NotBundled`] on macOS when the program does not run from an app bundle,
    /// [`Error::Unavailable`] when the service cannot be reached, such as on Linux without a
    /// session bus or notification server, and [`Error::Unsupported`] on Android and the web.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use cpui_notify::{Error, Notifications};
    /// # cpui::doctest::show(move |ui| {
    /// match Notifications::new("Console", ui.waker()) {
    ///     Ok(notifications) => drop(notifications),
    ///     Err(Error::NotBundled) => eprintln!("run the bundled app to get notifications"),
    ///     Err(error) => eprintln!("no notifications: {error}"),
    /// }
    /// # });
    /// ```
    pub fn new(app_name: impl Into<String>, waker: Waker) -> Result<Notifications, Error> {
        let shared = Arc::new(Shared::new(waker));
        let backend = platform::Backend::new(&app_name.into(), shared.clone())?;
        Ok(Notifications { shared, backend })
    }

    /// Shows `notification` under `key`, replacing the one shown under the same key.
    ///
    /// The key is what [`Notifications::clicked`] returns, exactly as sent, and it may be
    /// anything, such as the id of the task waiting for the user. Keep it short: Windows uses it
    /// as a tag of at most 64 characters and hashes longer keys.
    ///
    /// The call does not wait for the service on Linux, where the text loses any NUL
    /// characters, which the session bus does not carry, and is cut after 64 KiB. Once the
    /// connection to the session bus is lost, it returns [`Error::Unavailable`].
    ///
    /// On macOS and iOS, the user is asked for permission the first time if
    /// [`Notifications::request_permission`] has not been called, and the notification is shown
    /// once allowed. While the application is in front, it is shown only with
    /// [`Notification::show_in_front`].
    ///
    /// # Errors
    ///
    /// [`Error::Denied`] when the user or a policy has turned notifications off for the
    /// application, [`Error::Unavailable`] when the service is gone, and [`Error::System`] with
    /// the system's message when it refuses, such as macOS for a bundle unknown to Launch
    /// Services.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use cpui_notify::{Error, Notification, Notifications};
    ///
    /// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
    /// let notification = Notification::new("Approval needed").body("Delete 3 files?");
    /// match notifications.send("task-42", notification) {
    ///     Ok(()) => {}
    ///     Err(Error::Denied) => eprintln!("notifications are off in the system settings"),
    ///     Err(error) => eprintln!("cannot notify: {error}"),
    /// }
    /// ```
    pub fn send(&self, key: impl Into<String>, notification: Notification) -> Result<(), Error> {
        self.backend.send(key.into(), notification)
    }

    /// Removes the notification shown under `key`, for example once its request was answered in
    /// the window. Does nothing if there is none.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use cpui_notify::Notifications;
    /// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
    /// # let mut approved = true;
    /// # cpui::doctest::show(move |ui| {
    /// if ui.button("Approve").clicked() {
    ///     approved = true;
    ///     notifications.remove("task-42");
    /// }
    /// # });
    /// ```
    pub fn remove(&self, key: &str) {
        self.backend.remove(key);
    }

    /// Removes all notifications of the application.
    ///
    /// On Linux, only those sent through this value are known and removed.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use cpui_notify::Notifications;
    /// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
    /// # cpui::doctest::show(move |ui| {
    /// if ui.button("Quit").clicked() {
    ///     notifications.clear();
    ///     ui.quit();
    /// }
    /// # });
    /// ```
    pub fn clear(&self) {
        self.backend.clear();
    }

    /// Returns the keys of the notifications clicked since the last call, oldest first.
    ///
    /// Call it every frame; the waker requests a frame after each click. Clicks reach the
    /// application while it runs. A click after it quits starts it on macOS and iOS, but is not
    /// reliably reported, and does nothing on Windows and Linux.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// # use cpui_notify::Notifications;
    /// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
    /// # let mut open_task = None;
    /// # cpui::doctest::show(move |ui| {
    /// for key in notifications.clicked() {
    ///     ui.focus_window();
    ///     open_task = Some(key);
    /// }
    /// # });
    /// ```
    #[must_use]
    pub fn clicked(&self) -> Vec<String> {
        self.shared.take_clicks()
    }

    /// Returns whether the application may show notifications.
    ///
    /// macOS and iOS ask the user once; until then this is [`Permission::Undetermined`]. macOS
    /// reports [`Permission::Denied`] from the moment it asks until the user allows
    /// notifications. On Windows the user can turn notifications off for the application in the
    /// system settings, which reads as denied. Linux has no permission and is always
    /// [`Permission::Granted`]. The state is read again on each [`Notifications::send`] and after
    /// a request is answered.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use cpui_notify::{Notifications, Permission};
    ///
    /// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
    /// # cpui::doctest::show(move |ui| {
    /// if notifications.permission() == Permission::Denied {
    ///     ui.text("Turn on notifications in the system settings to hear about approvals.");
    /// }
    /// # });
    /// ```
    #[must_use]
    pub fn permission(&self) -> Permission {
        self.shared.permission()
    }

    /// Asks the user for permission to show notifications if they have not been asked, on macOS
    /// and iOS. The answer arrives later: the waker requests a frame and
    /// [`Notifications::permission`] returns it. Elsewhere it does nothing.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use cpui_notify::{Notifications, Permission};
    ///
    /// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
    /// # cpui::doctest::show(move |ui| {
    /// if notifications.permission() == Permission::Undetermined
    ///     && ui.button("Notify me about approvals").clicked()
    /// {
    ///     notifications.request_permission();
    /// }
    /// # });
    /// ```
    pub fn request_permission(&self) {
        self.backend.request_permission();
    }
}

impl std::fmt::Debug for Notifications {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Notifications").field("permission", &self.permission()).finish()
    }
}

/// A notification: a title and an optional body. Show it with [`Notifications::send`].
///
/// # Examples
///
/// ```
/// use cpui_notify::Notification;
///
/// let notification = Notification::new("Approval needed").body("Run the migration?");
/// assert_eq!(notification.title, "Approval needed");
/// assert_eq!(notification.body.as_deref(), Some("Run the migration?"));
/// assert!(!notification.show_in_front);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Notification {
    /// The first line, in bold on most systems.
    pub title: String,
    /// The text below the title. `None` shows the title alone.
    pub body: Option<String>,
    /// Whether to show it while the application is in front. See
    /// [`Notification::show_in_front`].
    pub show_in_front: bool,
    /// Whether to show it without the system's sound.
    pub silent: bool,
}

impl Notification {
    /// Creates a notification with a title.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_notify::Notification;
    ///
    /// let notification = Notification::new("Review requested");
    /// assert_eq!(notification.body, None);
    /// ```
    pub fn new(title: impl Into<String>) -> Notification {
        Notification {
            title: title.into(),
            body: None,
            show_in_front: false,
            silent: false,
        }
    }

    /// Sets the text below the title.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_notify::Notification;
    ///
    /// let notification = Notification::new("Review requested").body("src/main.rs, 12 lines");
    /// assert_eq!(notification.body.as_deref(), Some("src/main.rs, 12 lines"));
    /// ```
    #[must_use]
    pub fn body(mut self, body: impl Into<String>) -> Notification {
        self.body = Some(body.into());
        self
    }

    /// Sets whether to show the notification while the application is in front.
    ///
    /// Off by default: the window in front already shows what the notification would say, so
    /// interrupting with a banner repeats it. macOS and iOS then do not show it at all, and
    /// Windows does not post it while a window of the process is in the foreground. Linux
    /// notification servers decide for themselves and usually show it.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_notify::Notification;
    ///
    /// let notification = Notification::new("Build finished").show_in_front(true);
    /// assert!(notification.show_in_front);
    /// ```
    #[must_use]
    pub fn show_in_front(mut self, show_in_front: bool) -> Notification {
        self.show_in_front = show_in_front;
        self
    }

    /// Sets whether to show the notification without the system's sound.
    ///
    /// # Examples
    ///
    /// ```
    /// use cpui_notify::Notification;
    ///
    /// let notification = Notification::new("Sync finished").silent(true);
    /// assert!(notification.silent);
    /// ```
    #[must_use]
    pub fn silent(mut self, silent: bool) -> Notification {
        self.silent = silent;
        self
    }
}

/// Whether the application may show notifications. See [`Notifications::permission`].
///
/// # Examples
///
/// ```no_run
/// use cpui_notify::{Notifications, Permission};
///
/// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
/// let hint = match notifications.permission() {
///     Permission::Granted => "Notifications are on.",
///     Permission::Denied => "Notifications are off in the system settings.",
///     _ => "You will be asked for permission at the first notification.",
/// };
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Permission {
    /// Notifications may be shown, including quietly delivered ones on macOS and iOS.
    Granted,
    /// The user or a policy turned notifications off; [`Notifications::send`] fails.
    Denied,
    /// The user has not been asked yet (macOS and iOS).
    Undetermined,
}

/// Why a notification could not be shown.
///
/// # Examples
///
/// ```no_run
/// use cpui_notify::{Error, Notification, Notifications};
///
/// # let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
/// if let Err(error) = notifications.send("task-42", Notification::new("Approval needed")) {
///     let message = match error {
///         Error::Denied => "Turn on notifications in the system settings.".to_owned(),
///         error => error.to_string(),
///     };
///     eprintln!("{message}");
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The platform has no supported notification service: Android and the web.
    Unsupported,
    /// On macOS, the program does not run from an app bundle with a bundle identifier, which the
    /// system requires. Package it as described in the notifications guide.
    NotBundled,
    /// The user or a policy turned notifications off for the application.
    Denied,
    /// The notification service cannot be reached, with the reason.
    Unavailable(String),
    /// The notification service reported an error, with its message.
    System(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unsupported => f.write_str("notifications are not supported on this platform"),
            Error::NotBundled => f.write_str(
                "notifications need the application to run from an app bundle with a bundle \
                 identifier",
            ),
            Error::Denied => f.write_str("notifications are turned off for this application"),
            Error::Unavailable(reason) => {
                write!(f, "the notification service is unavailable: {reason}")
            }
            Error::System(message) => write!(f, "the notification service failed: {message}"),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests;
