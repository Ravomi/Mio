//! Zero-allocation, zero-`core::fmt` stack text buffer for bare-metal UI labels.
//!
//! Pulling `core::fmt` (`write!`) into a small MCU firmware typically adds 4–10 KB of formatting
//! vtables and padding code. [`FixedText`] formats strings, signed/unsigned integers, fixed-point
//! sensor values, and hex addresses directly into a `[u8; N]` stack array in ~150 bytes of code.

use core::fmt;
use core::str;

/// Stack-allocated UTF-8 string buffer of capacity `N` bytes.
#[derive(Clone, Copy)]
pub struct FixedText<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Default for FixedText<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> PartialEq for FixedText<N> {
    fn eq(&self, other: &Self) -> bool {
        self.as_bytes() == other.as_bytes()
    }
}

impl<const N: usize> Eq for FixedText<N> {}

impl<const N: usize> fmt::Debug for FixedText<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<const N: usize> fmt::Display for FixedText<N> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl<const N: usize> FixedText<N> {
    /// Creates an empty stack text buffer.
    #[inline]
    pub const fn new() -> Self {
        Self {
            buf: [0u8; N],
            len: 0,
        }
    }

    /// Resets length to zero.
    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    /// Current byte length.
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Maximum byte capacity `N`.
    #[inline]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns `true` when empty.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Raw UTF-8 bytes currently stored.
    #[inline]
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    /// Views the buffer as `&str` (guaranteed valid UTF-8).
    #[inline]
    pub fn as_str(&self) -> &str {
        // Every write method preserves UTF-8 codepoint boundaries; `from_utf8` stays zero-unsafe
        // and eliminates any invalid-UTF-8 undefined behavior.
        str::from_utf8(&self.buf[..self.len]).unwrap_or("")
    }

    /// Appends a UTF-8 string slice, truncating cleanly on a codepoint boundary if capacity is reached.
    pub fn push_str(&mut self, s: &str) -> &mut Self {
        let avail = N.saturating_sub(self.len);
        if avail == 0 || s.is_empty() {
            return self;
        }
        let copy_len = if s.len() <= avail {
            s.len()
        } else {
            let mut end = avail;
            while end > 0 && !s.is_char_boundary(end) {
                end -= 1;
            }
            end
        };
        self.buf[self.len..self.len + copy_len].copy_from_slice(&s.as_bytes()[..copy_len]);
        self.len += copy_len;
        self
    }

    /// Appends a single Unicode character if it fits.
    pub fn push_char(&mut self, ch: char) -> &mut Self {
        let mut tmp = [0u8; 4];
        let encoded = ch.encode_utf8(&mut tmp);
        self.push_str(encoded)
    }

    /// Appends a single ASCII byte (`0x00..=0x7F`) if capacity allows.
    #[inline]
    pub fn push_ascii(&mut self, byte: u8) -> &mut Self {
        if byte.is_ascii() && self.len < N {
            self.buf[self.len] = byte;
            self.len += 1;
        }
        self
    }

    /// Appends an unsigned 32-bit decimal integer without pulling `core::fmt`.
    pub fn push_u32(&mut self, mut value: u32) -> &mut Self {
        let mut digits = [0u8; 10];
        let mut idx = digits.len();
        loop {
            idx -= 1;
            digits[idx] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        for &b in &digits[idx..] {
            self.push_ascii(b);
        }
        self
    }

    /// Appends an unsigned 32-bit decimal integer left-padded to `min_width` with `pad_ascii`.
    pub fn push_u32_padded(&mut self, mut value: u32, min_width: u8, pad_ascii: u8) -> &mut Self {
        let pad = if pad_ascii.is_ascii() {
            pad_ascii
        } else {
            b' '
        };
        let mut digits = [0u8; 10];
        let mut idx = digits.len();
        loop {
            idx -= 1;
            digits[idx] = b'0' + (value % 10) as u8;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        let count = digits.len() - idx;
        let width = (min_width as usize).min(16);
        for _ in count..width {
            self.push_ascii(pad);
        }
        for &b in &digits[idx..] {
            self.push_ascii(b);
        }
        self
    }

    /// Appends a signed 32-bit decimal integer without pulling `core::fmt`.
    pub fn push_i32(&mut self, value: i32) -> &mut Self {
        if value < 0 {
            self.push_ascii(b'-');
        }
        self.push_u32(value.unsigned_abs())
    }

    /// Appends a fixed-point tenths integer with 1 decimal place (e.g. `425` -> `"42.5"`, `-5` -> `"-0.5"`).
    pub fn push_fixed_1dp(&mut self, tenths: i32) -> &mut Self {
        if tenths < 0 {
            self.push_ascii(b'-');
        }
        let abs = tenths.unsigned_abs();
        self.push_u32(abs / 10);
        self.push_ascii(b'.');
        self.push_ascii(b'0' + (abs % 10) as u8)
    }

    /// Appends uppercase hexadecimal digits (up to `digits`, `1..=8`).
    pub fn push_hex_u32(&mut self, value: u32, digits: u8) -> &mut Self {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let count = (digits.clamp(1, 8)) as u32;
        for i in (0..count).rev() {
            let nibble = ((value >> (i * 4)) & 0xF) as usize;
            self.push_ascii(HEX[nibble]);
        }
        self
    }
}

impl<const N: usize> fmt::Write for FixedText<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let before = self.len;
        self.push_str(s);
        if self.len - before == s.len() {
            Ok(())
        } else {
            Err(fmt::Error)
        }
    }
}
