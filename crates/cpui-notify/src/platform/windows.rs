//! Windows: toast notifications of an unpackaged desktop application.
//!
//! A toast needs an `AppUserModelID` that the shell knows. Without a Start menu shortcut, the id is
//! registered for the current user under `HKCU\Software\Classes\AppUserModelId\<id>` with a
//! display name. The process's own id is not changed: windows exist already when this runs, and
//! changing it would split them from later ones on the taskbar.
//!
//! Clicks arrive through each toast's `Activated` event while the process runs, so the toasts are
//! kept until replaced or removed. Without a COM activator, a click after the process exits does
//! nothing.

// Scope: this module. Every `unsafe` block has a `// SAFETY:` comment.
#![allow(unsafe_code)] // Win32 calls

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{
    NotificationSetting, ToastNotification, ToastNotificationManager, ToastNotifier,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
    RegCreateKeyExW, RegSetValueExW,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::GetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::{HSTRING, IInspectable, w};

use crate::shared::Shared;
use crate::toast::{self, GROUP};
use crate::{Error, Notification, Permission};

pub(crate) struct Backend {
    id: HSTRING,
    notifier: ToastNotifier,
    shared: Arc<Shared>,
    /// Shown toasts by key, with their `Activated` registration.
    toasts: Mutex<HashMap<String, (ToastNotification, i64)>>,
}

impl Backend {
    pub(crate) fn new(app_name: &str, shared: Arc<Shared>) -> Result<Backend, Error> {
        let id = process_id().unwrap_or_else(|| {
            let exe = std::env::current_exe().ok();
            let stem = exe.as_deref().and_then(|exe| exe.file_stem()?.to_str());
            toast::app_id(stem.unwrap_or_default())
        });
        register(&id, app_name).map_err(|error| Error::Unavailable(error.message()))?;
        let id = HSTRING::from(id);
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&id).map_err(system)?;
        let backend = Backend {
            id,
            notifier,
            shared,
            toasts: Mutex::new(HashMap::new()),
        };
        backend.read_permission();
        Ok(backend)
    }

    fn toasts(&self) -> MutexGuard<'_, HashMap<String, (ToastNotification, i64)>> {
        self.toasts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Reads whether the user or a policy turned the application's notifications off.
    fn read_permission(&self) -> Permission {
        let permission = match self.notifier.Setting() {
            Ok(setting) if setting != NotificationSetting::Enabled => Permission::Denied,
            // Unknown: sending reports any failure.
            _ => Permission::Granted,
        };
        self.shared.set_permission(permission);
        permission
    }

    pub(crate) fn send(&self, key: String, notification: Notification) -> Result<(), Error> {
        if self.read_permission() == Permission::Denied {
            return Err(Error::Denied);
        }
        if !notification.show_in_front && in_front() {
            // Not shown, so the one it would replace is out of date.
            self.remove(&key);
            return Ok(());
        }
        let document = XmlDocument::new().map_err(system)?;
        document
            .LoadXml(&HSTRING::from(toast::xml(&key, &notification)))
            .map_err(system)?;
        let toast = ToastNotification::CreateToastNotification(&document).map_err(system)?;
        toast.SetTag(&HSTRING::from(toast::tag(&key))).map_err(system)?;
        toast.SetGroup(&HSTRING::from(GROUP)).map_err(system)?;
        let (shared, clicked) = (self.shared.clone(), key.clone());
        // The captured key is reported, not the launch argument, which XML cannot carry for
        // every key: it drops control characters.
        let handler = TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, _| {
            shared.click(clicked.clone());
            Ok(())
        });
        let token = toast.Activated(&handler).map_err(system)?;
        self.notifier.Show(&toast).map_err(system)?;
        if let Some((old, token)) = self.toasts().insert(key, (toast, token)) {
            let _ = old.RemoveActivated(token);
        }
        Ok(())
    }

    pub(crate) fn remove(&self, key: &str) {
        if let Some((toast, token)) = self.toasts().remove(key) {
            let _ = toast.RemoveActivated(token);
            // Takes down the banner if it is still up.
            let _ = self.notifier.Hide(&toast);
        }
        if let Ok(history) = ToastNotificationManager::History() {
            let tag = HSTRING::from(toast::tag(key));
            let _ = history.RemoveGroupedTagWithId(&tag, &HSTRING::from(GROUP), &self.id);
        }
    }

    pub(crate) fn clear(&self) {
        for (_, (toast, token)) in self.toasts().drain() {
            let _ = toast.RemoveActivated(token);
            let _ = self.notifier.Hide(&toast);
        }
        if let Ok(history) = ToastNotificationManager::History() {
            let _ = history.ClearWithId(&self.id);
        }
    }

    /// Windows does not ask; the user turns notifications off in the settings.
    pub(crate) fn request_permission(&self) {}
}

fn system(error: windows::core::Error) -> Error {
    Error::System(error.message())
}

/// The `AppUserModelID` the process set for itself, such as the one of its installer's shortcut.
fn process_id() -> Option<String> {
    // SAFETY: on success the shell returns a string allocated with `CoTaskMemAlloc`, which is
    // copied and then freed once.
    unsafe {
        let id = GetCurrentProcessExplicitAppUserModelID().ok()?;
        let text = id.to_string().ok();
        CoTaskMemFree(Some(id.0.cast_const().cast()));
        text.filter(|text| !text.is_empty())
    }
}

/// Registers `id` with its display name for the current user, as toasts require.
fn register(id: &str, name: &str) -> windows::core::Result<()> {
    let path = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{id}"));
    let name: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let mut key = HKEY::default();
    // SAFETY: the key path is a valid string, `key` receives the opened key, which is closed
    // after the value, a NUL-terminated UTF-16 string, is written.
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &path,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let written = RegSetValueExW(key, w!("DisplayName"), None, REG_SZ, Some(&name));
        let _ = RegCloseKey(key);
        written.ok()
    }
}

/// Whether a window of this process is in the foreground.
fn in_front() -> bool {
    // SAFETY: plain Win32 queries; a null window yields process id 0, which is no process.
    unsafe {
        let window = GetForegroundWindow();
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        process != 0 && process == GetCurrentProcessId()
    }
}
