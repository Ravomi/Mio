//! State the system's callbacks share with the application: clicked keys and the permission.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use cpui::Waker;

use crate::Permission;

/// Written from the system's threads, read by the application's frames.
pub(crate) struct Shared {
    clicks: Mutex<Vec<String>>,
    permission: AtomicU8,
    waker: Waker,
}

impl Shared {
    /// Starts granted: only platforms that ask the user change it.
    pub(crate) fn new(waker: Waker) -> Shared {
        Shared {
            clicks: Mutex::new(Vec::new()),
            permission: AtomicU8::new(encode(Permission::Granted)),
            waker,
        }
    }

    /// Records a click on the notification under `key` and requests a frame.
    pub(crate) fn click(&self, key: String) {
        if let Ok(mut clicks) = self.clicks.lock() {
            clicks.push(key);
        }
        self.waker.wake();
    }

    /// Takes the clicks recorded since the last call, oldest first.
    pub(crate) fn take_clicks(&self) -> Vec<String> {
        self.clicks
            .lock()
            .map(|mut clicks| std::mem::take(&mut *clicks))
            .unwrap_or_default()
    }

    pub(crate) fn permission(&self) -> Permission {
        decode(self.permission.load(Ordering::Acquire))
    }

    /// Records the permission, requesting a frame if it changed.
    #[cfg_attr(not(any(target_vendor = "apple", windows, test)), allow(dead_code))]
    pub(crate) fn set_permission(&self, permission: Permission) {
        let old = self.permission.swap(encode(permission), Ordering::AcqRel);
        if old != encode(permission) {
            self.waker.wake();
        }
    }
}

fn encode(permission: Permission) -> u8 {
    match permission {
        Permission::Granted => 0,
        Permission::Denied => 1,
        Permission::Undetermined => 2,
    }
}

fn decode(value: u8) -> Permission {
    match value {
        0 => Permission::Granted,
        1 => Permission::Denied,
        _ => Permission::Undetermined,
    }
}

#[cfg(test)]
mod tests;
