//! macOS and iOS: `UNUserNotificationCenter`, with a delegate that reports clicks and decides
//! whether a notification shows while the application is in front.
//!
//! The center needs an app bundle: without one, `currentNotificationCenter` raises an exception,
//! so the bundle is checked first. Its completion handlers run on a queue of the system, where
//! waiting for them from the caller's thread is safe.

// Scope: this module. Every `unsafe` block has a `// SAFETY:` comment.
#![allow(unsafe_code)] // Objective-C messaging and runtime

use std::collections::HashSet;
use std::ffi::c_void;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use block2::{DynBlock, RcBlock};
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send};

use crate::shared::Shared;
use crate::{Error, Notification, Permission};

#[link(name = "UserNotifications", kind = "framework")]
// SAFETY: only links the framework so that its classes exist; declares no symbols.
unsafe extern "C" {}

const UTF8: usize = 4;
/// `UNAuthorizationOptions`: sound and alert.
const AUTHORIZE: usize = (1 << 1) | (1 << 2);
/// `UNNotificationPresentationOptions`: sound, list and banner.
const PRESENT: usize = (1 << 1) | (1 << 3) | (1 << 4);
/// `UNAuthorizationStatus` values.
const NOT_DETERMINED: isize = 0;
const DENIED: isize = 1;
/// `UNErrorCodeNotificationsNotAllowed`.
const NOT_ALLOWED: isize = 1;
/// `UNNotificationDefaultActionIdentifier`: the user clicked the notification itself.
const DEFAULT_ACTION: &str = "com.apple.UNNotificationDefaultActionIdentifier";
/// Longest wait for the center to answer a query or accept a request.
const ANSWER: Duration = Duration::from_secs(2);
/// How long sending waits for a permission request: a refusal without asking comes in
/// milliseconds, while asking the user takes far longer.
const REFUSAL: Duration = Duration::from_millis(500);

/// The delegate's state.
struct Ivars {
    shared: Arc<Shared>,
    /// Keys of notifications to show while the application is in front.
    in_front: Mutex<HashSet<String>>,
}

impl Ivars {
    fn in_front(&self) -> MutexGuard<'_, HashSet<String>> {
        self.in_front.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `Delegate` does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "CpuiNotifyDelegate"]
    #[ivars = Ivars]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    /// `UNUserNotificationCenterDelegate`.
    impl Delegate {
        // SAFETY: the signature matches the protocol method; the handler takes
        // `UNNotificationPresentationOptions`, an `NSUInteger`.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &AnyObject,
            notification: &AnyObject,
            handler: &DynBlock<dyn Fn(usize)>,
        ) {
            let key = identifier(notification);
            let show = self.ivars().in_front().contains(&key);
            handler.call((if show { PRESENT } else { 0 },));
        }

        // SAFETY: the signature matches the protocol method; the handler takes no arguments.
        #[unsafe(method(
            userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:
        ))]
        fn did_receive(
            &self,
            _center: &AnyObject,
            response: &AnyObject,
            handler: &DynBlock<dyn Fn()>,
        ) {
            // SAFETY: a public UNNotificationResponse method; the result is an NSString.
            let action = unsafe {
                let action: Option<Retained<AnyObject>> = msg_send![response, actionIdentifier];
                rust_string(action.as_deref())
            };
            if action == DEFAULT_ACTION {
                // SAFETY: a public UNNotificationResponse method; the result is a notification.
                let notification: Option<Retained<AnyObject>> =
                    unsafe { msg_send![response, notification] };
                if let Some(notification) = notification {
                    let key = identifier(&notification);
                    self.ivars().in_front().remove(&key);
                    self.ivars().shared.click(key);
                }
            }
            handler.call(());
        }
    }
);

impl Delegate {
    fn new(shared: Arc<Shared>) -> Retained<Delegate> {
        let this = Delegate::alloc().set_ivars(Ivars {
            shared,
            in_front: Mutex::new(HashSet::new()),
        });
        // SAFETY: NSObject's designated initializer, on a freshly allocated object.
        unsafe { msg_send![super(this), init] }
    }
}

pub(crate) struct Backend {
    delegate: Retained<Delegate>,
}

// SAFETY: the delegate's state is `Send + Sync` Rust data, NSObject's reference counting is
// thread-safe, and the center, which may be used from any thread, is looked up for each call.
unsafe impl Send for Backend {}
// SAFETY: as above; the delegate is only read through `&self` and its locked state.
unsafe impl Sync for Backend {}

impl Backend {
    pub(crate) fn new(_app_name: &str, shared: Arc<Shared>) -> Result<Backend, Error> {
        autoreleasepool(|_| {
            if !bundled() {
                return Err(Error::NotBundled);
            }
            let center = notification_center()?;
            let delegate = Delegate::new(shared.clone());
            // SAFETY: a public UNUserNotificationCenter method; the center keeps a weak reference,
            // and `Backend` keeps the delegate alive until it removes it in `drop`.
            unsafe {
                let _: () = msg_send![&*center, setDelegate: &*delegate];
            }
            if let Some(permission) = permission(&center) {
                shared.set_permission(permission);
            }
            Ok(Backend { delegate })
        })
    }

    fn shared(&self) -> &Arc<Shared> {
        &self.delegate.ivars().shared
    }

    pub(crate) fn send(&self, key: String, notification: Notification) -> Result<(), Error> {
        autoreleasepool(|_| {
            let center = notification_center()?;
            let permission = permission(&center).unwrap_or_else(|| self.shared().permission());
            self.shared().set_permission(permission);
            if permission == Permission::Denied {
                return Err(Error::Denied);
            }
            let request = request(&key, &notification)
                .ok_or_else(|| Error::System("cannot create the notification".into()))?;
            let mut in_front = self.delegate.ivars().in_front();
            if notification.show_in_front {
                in_front.insert(key);
            } else {
                in_front.remove(&key);
            }
            drop(in_front);
            if permission == Permission::Undetermined {
                return authorize(&center, self.shared().clone(), Some(request), REFUSAL);
            }
            add(&center, &request, self.shared(), ANSWER)
        })
    }

    pub(crate) fn remove(&self, key: &str) {
        self.delegate.ivars().in_front().remove(key);
        autoreleasepool(|_| {
            let (Ok(center), Some(key)) = (notification_center(), ns_string(key)) else {
                return;
            };
            // SAFETY: public NSArray and UNUserNotificationCenter methods; the array holds one
            // NSString, as the methods expect.
            unsafe {
                let keys: Option<Retained<AnyObject>> =
                    msg_send![class!(NSArray), arrayWithObject: &*key];
                let Some(keys) = keys else {
                    return;
                };
                let _: () =
                    msg_send![&*center, removeDeliveredNotificationsWithIdentifiers: &*keys];
                let _: () =
                    msg_send![&*center, removePendingNotificationRequestsWithIdentifiers: &*keys];
            }
        });
    }

    pub(crate) fn clear(&self) {
        self.delegate.ivars().in_front().clear();
        autoreleasepool(|_| {
            let Ok(center) = notification_center() else {
                return;
            };
            // SAFETY: public UNUserNotificationCenter methods without arguments.
            unsafe {
                let _: () = msg_send![&*center, removeAllDeliveredNotifications];
                let _: () = msg_send![&*center, removeAllPendingNotificationRequests];
            }
        });
    }

    pub(crate) fn request_permission(&self) {
        autoreleasepool(|_| {
            if let Ok(center) = notification_center() {
                let _ = authorize(&center, self.shared().clone(), None, Duration::ZERO);
            }
        });
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        autoreleasepool(|_| {
            let Ok(center) = notification_center() else {
                return;
            };
            // SAFETY: public UNUserNotificationCenter methods; the delegate is removed only if it
            // is still this one, and nil is a valid delegate.
            unsafe {
                let current: *mut AnyObject = msg_send![&*center, delegate];
                if std::ptr::eq(current, Retained::as_ptr(&self.delegate).cast()) {
                    let _: () = msg_send![&*center, setDelegate: None::<&AnyObject>];
                }
            }
        });
    }
}

/// Whether the program runs from an app bundle with an identifier.
fn bundled() -> bool {
    // SAFETY: public NSBundle methods; the results are nil or NSStrings.
    unsafe {
        let bundle: Option<Retained<AnyObject>> = msg_send![class!(NSBundle), mainBundle];
        let Some(bundle) = bundle else {
            return false;
        };
        let id: Option<Retained<AnyObject>> = msg_send![&*bundle, bundleIdentifier];
        let path: Option<Retained<AnyObject>> = msg_send![&*bundle, bundlePath];
        id.is_some() && rust_string(path.as_deref()).ends_with(".app")
    }
}

fn notification_center() -> Result<Retained<AnyObject>, Error> {
    // SAFETY: a public class method, called only after `bundled` succeeded.
    let center: Option<Retained<AnyObject>> =
        unsafe { msg_send![class!(UNUserNotificationCenter), currentNotificationCenter] };
    center.ok_or_else(|| Error::Unavailable("no notification center".into()))
}

/// Reads the authorization status; `None` if the center does not answer in time.
fn permission(center: &AnyObject) -> Option<Permission> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let handler = RcBlock::new(move |settings: *mut AnyObject| {
        // SAFETY: the center passes a valid UNNotificationSettings; nil is checked.
        let status: Option<isize> =
            unsafe { settings.as_ref().map(|s| msg_send![s, authorizationStatus]) };
        let _ = sender.try_send(status);
    });
    // SAFETY: a public UNUserNotificationCenter method; the center copies the block.
    unsafe {
        let _: () = msg_send![center, getNotificationSettingsWithCompletionHandler: &*handler];
    }
    let status: isize = receiver.recv_timeout(ANSWER).ok().flatten()?;
    Some(match status {
        NOT_DETERMINED => Permission::Undetermined,
        DENIED => Permission::Denied,
        // Authorized, provisional or ephemeral.
        _ => Permission::Granted,
    })
}

/// Asks the user if they have not been asked, then posts `request` if allowed. Returns the
/// answer if it comes within `wait`: the system refuses at once, without asking, for example an
/// application that Launch Services does not know.
fn authorize(
    center: &AnyObject,
    shared: Arc<Shared>,
    request: Option<Retained<AnyObject>>,
    wait: Duration,
) -> Result<(), Error> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let handler = RcBlock::new(move |granted: Bool, error: *mut AnyObject| {
        // SAFETY: the center passes nil or an NSError.
        let failure = unsafe { error.as_ref().map(|error| describe(error)) };
        let granted = granted.as_bool();
        // A failure is no answer from the user, so the status stays as it was.
        if failure.is_none() {
            let permission = if granted {
                Permission::Granted
            } else {
                Permission::Denied
            };
            shared.set_permission(permission);
        }
        if let (true, Some(request), Ok(current)) = (granted, &request, notification_center()) {
            // Not waiting: completion handlers may share one queue.
            let _ = add(&current, request, &shared, Duration::ZERO);
        }
        let _ = sender.try_send((granted, failure));
    });
    // SAFETY: a public UNUserNotificationCenter method; the center copies the block.
    unsafe {
        let _: () = msg_send![
            center,
            requestAuthorizationWithOptions: AUTHORIZE,
            completionHandler: &*handler
        ];
    }
    match receiver.recv_timeout(wait) {
        Ok((_, Some((_, message)))) => Err(Error::System(message)),
        Ok((false, None)) => Err(Error::Denied),
        // Allowed, or the user is being asked.
        Ok((true, None)) | Err(_) => Ok(()),
    }
}

/// Posts `request`, waiting up to `wait` for the center to accept it.
fn add(
    center: &AnyObject,
    request: &AnyObject,
    shared: &Arc<Shared>,
    wait: Duration,
) -> Result<(), Error> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let shared = shared.clone();
    let handler = RcBlock::new(move |error: *mut AnyObject| {
        // SAFETY: the center passes nil or an NSError.
        let failure = unsafe { error.as_ref().map(|error| describe(error)) };
        if matches!(failure, Some((NOT_ALLOWED, _))) {
            shared.set_permission(Permission::Denied);
        }
        let _ = sender.try_send(failure);
    });
    // SAFETY: a public UNUserNotificationCenter method; the center copies the block.
    unsafe {
        let _: () =
            msg_send![center, addNotificationRequest: request, withCompletionHandler: &*handler];
    }
    match receiver.recv_timeout(wait) {
        Ok(Some((NOT_ALLOWED, _))) => Err(Error::Denied),
        Ok(Some((_, message))) => Err(Error::System(message)),
        // Accepted, or not answered yet: a late failure is not reported.
        Ok(None) | Err(_) => Ok(()),
    }
}

/// The code and message of an `NSError`.
///
/// # Safety
///
/// `error` is an `NSError`.
unsafe fn describe(error: &AnyObject) -> (isize, String) {
    // SAFETY: guaranteed by the caller; the methods return an integer and an NSString.
    unsafe {
        let code: isize = msg_send![error, code];
        let message: Option<Retained<AnyObject>> = msg_send![error, localizedDescription];
        (code, rust_string(message.as_deref()))
    }
}

/// Builds the request: an immediate notification with `key` as its identifier.
fn request(key: &str, notification: &Notification) -> Option<Retained<AnyObject>> {
    let key = ns_string(key)?;
    let title = ns_string(&notification.title)?;
    let body = notification.body.as_deref().and_then(ns_string);
    // SAFETY: public UserNotifications methods with NSString arguments; a nil trigger delivers at
    // once. `new` returns an owned object.
    unsafe {
        let content: Option<Retained<AnyObject>> =
            msg_send![class!(UNMutableNotificationContent), new];
        let content = content?;
        let _: () = msg_send![&*content, setTitle: &*title];
        if let Some(body) = body {
            let _: () = msg_send![&*content, setBody: &*body];
        }
        if !notification.silent {
            let sound: Option<Retained<AnyObject>> =
                msg_send![class!(UNNotificationSound), defaultSound];
            let _: () = msg_send![&*content, setSound: sound.as_deref()];
        }
        msg_send![
            class!(UNNotificationRequest),
            requestWithIdentifier: &*key,
            content: &*content,
            trigger: None::<&AnyObject>
        ]
    }
}

/// The identifier of a `UNNotification`'s request: the key.
fn identifier(notification: &AnyObject) -> String {
    // SAFETY: public UNNotification and UNNotificationRequest methods; the results are a request
    // and an NSString.
    unsafe {
        let request: Option<Retained<AnyObject>> = msg_send![notification, request];
        let Some(request) = request else {
            return String::new();
        };
        let key: Option<Retained<AnyObject>> = msg_send![&*request, identifier];
        rust_string(key.as_deref())
    }
}

fn ns_string(text: &str) -> Option<Retained<AnyObject>> {
    // SAFETY: the uninitialized `alloc` result is initialized at once; the bytes are valid for the
    // call with the right length; failure returns nil.
    unsafe {
        let string: Allocated<AnyObject> = msg_send![class!(NSString), alloc];
        let bytes = text.as_ptr().cast::<c_void>();
        msg_send![string, initWithBytes: bytes, length: text.len(), encoding: UTF8]
    }
}

/// Copies an `NSString`; nil is empty.
///
/// Reads by length, not up to the first NUL, so that keys come back exactly as sent.
///
/// # Safety
///
/// `string` is nil or an `NSString`.
unsafe fn rust_string(string: Option<&AnyObject>) -> String {
    let Some(string) = string else {
        return String::new();
    };
    // SAFETY: guaranteed by the caller; the data object owns `length` bytes at `bytes`, which are
    // copied while it is alive.
    unsafe {
        let data: Option<Retained<AnyObject>> = msg_send![string, dataUsingEncoding: UTF8];
        let Some(data) = data else {
            return String::new();
        };
        let length: usize = msg_send![&*data, length];
        let bytes: *const c_void = msg_send![&*data, bytes];
        if bytes.is_null() || length == 0 {
            return String::new();
        }
        let bytes = std::slice::from_raw_parts(bytes.cast::<u8>(), length);
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(test)]
mod tests;
