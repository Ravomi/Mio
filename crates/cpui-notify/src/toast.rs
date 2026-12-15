use crate::Notification;

/// Group of every toast, so that a tag names one of this application's toasts.
pub(crate) const GROUP: &str = "cpui";

/// Longest tag Windows accepts, in UTF-16 units.
const MAX_TAG: usize = 64;

/// The tag of the toast for `key`, which replaces and removes it.
///
/// Keys that fit are used as they are. Longer ones, and ones starting with `#`, which cannot then
/// be mistaken for them, become `#` and a hash.
pub(crate) fn tag(key: &str) -> String {
    if key.encode_utf16().count() <= MAX_TAG && !key.starts_with('#') {
        return key.to_owned();
    }
    format!("#{:016x}", fnv1a(key.as_bytes()))
}

/// The 64-bit FNV-1a hash: stable across runs and Rust versions, unlike the standard hasher.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Longest `AppUserModelID`.
const MAX_APP_ID: usize = 128;

/// An `AppUserModelID` made from the executable's name `stem`: ASCII letters and numbers, `.`, `-`
/// and `_`, with other characters replaced by `_`.
pub(crate) fn app_id(stem: &str) -> String {
    let id: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_APP_ID)
        .collect();
    if id.is_empty() {
        "cpui-app".to_owned()
    } else {
        id
    }
}

/// The toast's XML: the generic template with the title and body, launched with the key.
pub(crate) fn xml(key: &str, notification: &Notification) -> String {
    let mut xml = String::from("<toast launch=\"");
    escape(&mut xml, key, true);
    xml.push_str("\"><visual><binding template=\"ToastGeneric\"><text>");
    escape(&mut xml, &notification.title, false);
    xml.push_str("</text>");
    if let Some(body) = &notification.body {
        xml.push_str("<text>");
        escape(&mut xml, body, false);
        xml.push_str("</text>");
    }
    xml.push_str("</binding></visual>");
    if notification.silent {
        xml.push_str("<audio silent=\"true\"/>");
    }
    xml.push_str("</toast>");
    xml
}

/// Appends `text` escaped for XML, dropping characters XML cannot hold. In an `attribute`,
/// whitespace is written as references, which attribute normalization keeps.
fn escape(xml: &mut String, text: &str, attribute: bool) {
    for c in text.chars() {
        match c {
            '&' => xml.push_str("&amp;"),
            '<' => xml.push_str("&lt;"),
            '>' => xml.push_str("&gt;"),
            '"' => xml.push_str("&quot;"),
            '\'' => xml.push_str("&apos;"),
            '\t' if attribute => xml.push_str("&#9;"),
            '\n' if attribute => xml.push_str("&#10;"),
            '\r' if attribute => xml.push_str("&#13;"),
            '\t' | '\n' | '\r' => xml.push(c),
            c if c < ' ' || c == '\u{fffe}' || c == '\u{ffff}' => {}
            c => xml.push(c),
        }
    }
}

#[cfg(test)]
mod tests;
