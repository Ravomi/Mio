//! The notification server's interface: its names, the text it is sent, and which of its ids
//! shows which key.

use std::collections::HashMap;

pub(crate) const SERVICE: &str = "org.freedesktop.Notifications";
pub(crate) const PATH: &str = "/org/freedesktop/Notifications";

/// The action a click on the notification itself invokes; servers show no button for it.
pub(crate) const DEFAULT_ACTION: &str = "default";

/// Longest text sent, in bytes: far more than any server shows, and far below the bus's message
/// limit, over which it would disconnect.
const MAX_TEXT: usize = 64 * 1024;

/// `text` as sent: without NUL, which the bus does not carry, cut to at most [`MAX_TEXT`] bytes
/// at a character boundary, and escaped for servers that interpret `markup`.
pub(crate) fn prepare(text: &str, markup: bool) -> String {
    let mut prepared = String::with_capacity(text.len().min(MAX_TEXT));
    let mut utf8 = [0; 4];
    for c in text.chars().filter(|&c| c != '\0') {
        let piece = match c {
            '&' if markup => "&amp;",
            '<' if markup => "&lt;",
            '>' if markup => "&gt;",
            c => c.encode_utf8(&mut utf8),
        };
        if prepared.len() + piece.len() > MAX_TEXT {
            break;
        }
        prepared.push_str(piece);
    }
    prepared
}

/// Which server id shows which key.
#[derive(Debug, Default)]
pub(crate) struct Shown {
    ids: HashMap<String, u32>,
}

impl Shown {
    /// The id a notification for `key` replaces, or 0.
    pub(crate) fn replaces(&self, key: &str) -> u32 {
        self.ids.get(key).copied().unwrap_or(0)
    }

    /// Records that `id` shows `key`.
    pub(crate) fn insert(&mut self, key: String, id: u32) {
        self.ids.insert(key, id);
    }

    /// The key that action `action` of notification `id` reports as clicked.
    pub(crate) fn clicked(&self, id: u32, action: &str) -> Option<&str> {
        (action == DEFAULT_ACTION).then(|| self.key_of(id)).flatten()
    }

    /// Forgets notification `id`, closed by the user or the server.
    pub(crate) fn closed(&mut self, id: u32) {
        self.ids.retain(|_, shown| *shown != id);
    }

    /// Forgets `key`. Returns the id to close.
    pub(crate) fn remove(&mut self, key: &str) -> Option<u32> {
        self.ids.remove(key)
    }

    /// Forgets every key. Returns the ids to close.
    pub(crate) fn clear(&mut self) -> Vec<u32> {
        self.ids.drain().map(|(_, id)| id).collect()
    }

    /// Forgets every key without closing: ids belong to the server that gave them, and another
    /// now owns the service.
    pub(crate) fn forget(&mut self) {
        self.ids.clear();
    }

    fn key_of(&self, id: u32) -> Option<&str> {
        self.ids.iter().find(|&(_, &shown)| shown == id).map(|(key, _)| key.as_str())
    }
}

#[cfg(test)]
mod tests;
