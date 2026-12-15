use objc2::runtime::Sel;
use objc2::sel;

use super::*;

#[test]
fn the_delegate_answers_the_center() {
    let delegate = Delegate::new(Arc::new(Shared::new(cpui::Waker::new(|| {}))));
    let methods: [Sel; 2] = [
        sel!(userNotificationCenter:willPresentNotification:withCompletionHandler:),
        sel!(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:),
    ];
    for method in methods {
        // SAFETY: an NSObject method with a selector argument.
        let responds: bool = unsafe { msg_send![&*delegate, respondsToSelector: method] };
        assert!(responds, "{method:?}");
    }
}

#[test]
fn a_request_carries_the_key_exactly() {
    let key = "task\u{0}42\n";
    let request = request(key, &Notification::new("Title").body("Body")).unwrap();
    // SAFETY: a public UNNotificationRequest method; the result is an NSString.
    let identifier = unsafe {
        let identifier: Option<Retained<AnyObject>> = msg_send![&*request, identifier];
        rust_string(identifier.as_deref())
    };
    assert_eq!(identifier, key);
}

#[test]
fn strings_round_trip_through_foundation() {
    // Keys come back exactly, including after a NUL.
    for text in ["审批 needed 😀", "task\u{0}42", "\t\n\r", ""] {
        let string = ns_string(text).unwrap();
        // SAFETY: `string` is an NSString.
        assert_eq!(unsafe { rust_string(Some(&string)) }, text);
    }
    // SAFETY: nil is allowed.
    assert_eq!(unsafe { rust_string(None) }, "");
}
