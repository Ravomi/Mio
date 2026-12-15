use super::*;

#[test]
fn short_keys_are_their_own_tag() {
    assert_eq!(tag("task-42"), "task-42");
    let longest = "k".repeat(64);
    assert_eq!(tag(&longest), longest);
    // Counted in UTF-16 units: 32 characters outside the basic plane take 64.
    let wide = "😀".repeat(32);
    assert_eq!(tag(&wide), wide);
}

#[test]
fn long_keys_and_hash_signs_are_hashed() {
    let long = "k".repeat(65);
    let hashed = tag(&long);
    assert_eq!(hashed.len(), 17);
    assert!(hashed.starts_with('#'));
    assert_eq!(tag(&long), hashed);
    assert_ne!(tag(&"k".repeat(66)), hashed);
    // A key cannot pose as the hash of another.
    assert_ne!(tag(&hashed), hashed);
    assert!(tag("#1").starts_with('#'));
    assert_eq!(tag("#1").len(), 17);
    // The FNV-1a test vectors.
    assert_eq!(
        (fnv1a(b""), fnv1a(b"a")),
        (0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c)
    );
}

#[test]
fn builds_a_generic_toast_launched_with_the_key() {
    let notification = Notification::new("Approval needed").body("Run it?");
    assert_eq!(
        xml("task-42", &notification),
        "<toast launch=\"task-42\"><visual><binding template=\"ToastGeneric\">\
         <text>Approval needed</text><text>Run it?</text></binding></visual></toast>",
    );
}

#[test]
fn a_silent_toast_without_body() {
    let notification = Notification::new("Done").silent(true);
    assert_eq!(
        xml("k", &notification),
        "<toast launch=\"k\"><visual><binding template=\"ToastGeneric\"><text>Done</text>\
         </binding></visual><audio silent=\"true\"/></toast>",
    );
}

#[test]
fn escapes_text_and_drops_characters_xml_cannot_hold() {
    let notification = Notification::new("<a href=\"x\">R&D</a>").body("it's\u{1}\tok\u{ffff}");
    let xml = xml("\"quoted\" & <key>", &notification);
    assert!(xml.starts_with("<toast launch=\"&quot;quoted&quot; &amp; &lt;key&gt;\">"));
    assert!(xml.contains("<text>&lt;a href=&quot;x&quot;&gt;R&amp;D&lt;/a&gt;</text>"));
    assert!(xml.contains("<text>it&apos;s\tok</text>"));
}

#[test]
fn the_launch_argument_keeps_whitespace_through_attribute_normalization() {
    let xml = xml("a\tb\nc\rd", &Notification::new("Title\twith\ttabs"));
    assert!(xml.starts_with("<toast launch=\"a&#9;b&#10;c&#13;d\">"));
    // Element text keeps whitespace as it is.
    assert!(xml.contains("<text>Title\twith\ttabs</text>"));
}

#[test]
fn derives_an_application_id_from_the_executable() {
    assert_eq!(app_id("agent-console"), "agent-console");
    assert_eq!(app_id("Agent Console 2.0"), "Agent_Console_2.0");
    assert_eq!(app_id("控制台"), "___");
    assert_eq!(app_id(""), "cpui-app");
    assert_eq!(app_id(&"a".repeat(200)).len(), 128);
}
