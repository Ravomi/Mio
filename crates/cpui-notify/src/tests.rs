use super::*;

#[test]
fn notifications_can_be_shared_between_threads() {
    fn shared<T: Send + Sync>() {}
    shared::<Notifications>();
}

#[test]
fn a_notification_starts_with_its_title_alone() {
    let notification = Notification::new("Approval needed");
    assert_eq!(notification.title, "Approval needed");
    assert_eq!(notification.body, None);
    assert!(!notification.show_in_front);
    assert!(!notification.silent);
    let notification = notification.body("Run it?").show_in_front(true).silent(true);
    assert_eq!(notification.body.as_deref(), Some("Run it?"));
    assert!(notification.show_in_front && notification.silent);
}

/// Outside an app bundle, as under `cargo test`, the center is not touched.
#[cfg(target_os = "macos")]
#[test]
fn macos_requires_an_app_bundle() {
    let error = Notifications::new("Tests", Waker::new(|| {})).unwrap_err();
    assert_eq!(error, Error::NotBundled);
}
