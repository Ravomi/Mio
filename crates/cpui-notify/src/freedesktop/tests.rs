use super::*;

#[test]
fn text_is_escaped_only_for_markup() {
    assert_eq!(
        prepare("Delete <3> files & more?", true),
        "Delete &lt;3&gt; files &amp; more?"
    );
    assert_eq!(prepare("a < b", false), "a < b");
}

#[test]
fn text_loses_nul_and_is_cut_at_a_character_boundary() {
    assert_eq!(prepare("a\0b", false), "ab");
    let long = prepare(&"é".repeat(MAX_TEXT), false);
    assert_eq!(long.len(), MAX_TEXT);
    assert!(long.chars().all(|c| c == 'é'));
    // Escaping counts toward the limit.
    let escaped = prepare(&"&".repeat(MAX_TEXT), true);
    assert!(escaped.len() <= MAX_TEXT && escaped.ends_with("&amp;"));
}

#[test]
fn a_click_reports_the_key_shown() {
    let mut shown = Shown::default();
    assert_eq!(shown.replaces("task-42"), 0);
    shown.insert("task-42".into(), 31);
    assert_eq!(shown.clicked(31, DEFAULT_ACTION), Some("task-42"));
    // Other actions and other applications' ids are not clicks.
    assert_eq!(shown.clicked(31, "reply"), None);
    assert_eq!(shown.clicked(99, DEFAULT_ACTION), None);
}

#[test]
fn sending_a_key_again_replaces_its_notification() {
    let mut shown = Shown::default();
    shown.insert("task-42".into(), 31);
    assert_eq!(shown.replaces("task-42"), 31);
    assert_eq!(shown.replaces("other"), 0);
}

#[test]
fn a_closed_notification_is_not_replaced_or_clicked() {
    let mut shown = Shown::default();
    shown.insert("task-42".into(), 31);
    shown.closed(31);
    assert_eq!(shown.replaces("task-42"), 0);
    assert_eq!(shown.clicked(31, DEFAULT_ACTION), None);
}

#[test]
fn removing_and_clearing_return_the_ids_to_close() {
    let mut shown = Shown::default();
    shown.insert("a".into(), 1);
    shown.insert("b".into(), 2);
    assert_eq!(shown.remove("a"), Some(1));
    assert_eq!(shown.remove("a"), None);
    shown.insert("c".into(), 3);
    let mut ids = shown.clear();
    ids.sort_unstable();
    assert_eq!(ids, [2, 3]);
    assert_eq!(shown.replaces("b"), 0);
}

#[test]
fn a_new_server_forgets_the_old_ids() {
    let mut shown = Shown::default();
    shown.insert("task-42".into(), 31);
    shown.forget();
    assert_eq!(shown.replaces("task-42"), 0);
    assert!(shown.clear().is_empty());
}
