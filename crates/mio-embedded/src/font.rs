//! `#![no_std]` zero-heap typography engine:
//! - [`BitmapFont`] & [`FONT_5X7`] (ultra-compact `475 B` 5×7 printable ASCII bitmap font).
//! - [`TextFont`] & [`PackedFont`] (`1 / 2 / 4 / 8 bpp` anti-aliased proportional + CJK + symbol
//!   subset font engine with `O(log N)` binary-search glyph lookup, `lv_font_conv`-class bit packing,
//!   and automatic [`FONT_5X7`] fallback).
//! - [`WrappedLineIter`], [`measure_text_wrapped`], and [`draw_text_wrapped`] (zero-heap automatic
//!   line wrapping across `\n`, ASCII word spaces, CJK ideographs, fullwidth punctuation, and symbols).

use crate::IRect;
use crate::pixel::Color;
use crate::surface::Canvas;

struct DynCanvasWrap<'a, C: Canvas + ?Sized>(&'a mut C);

impl<C: Canvas + ?Sized> Canvas for DynCanvasWrap<'_, C> {
    #[inline]
    fn clip_rect(&self) -> IRect {
        self.0.clip_rect()
    }
    #[inline]
    fn clear(&mut self, color: Color) {
        self.0.clear(color);
    }
    #[inline]
    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        self.0.set_pixel(x, y, color);
    }
    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, fg: Color, alpha: u8) {
        self.0.blend_pixel(x, y, fg, alpha);
    }
    #[inline]
    fn fill_rect(&mut self, rect: IRect, color: Color) {
        self.0.fill_rect(rect, color);
    }
    #[inline]
    fn blend_alpha_mask(
        &mut self,
        pos: (i32, i32),
        width: usize,
        height: usize,
        bpp: u8,
        packed: &[u8],
        fg: Color,
    ) {
        self.0
            .blend_alpha_mask(pos, width, height, bpp, packed, fg);
    }
}

/// Object-safe `#![no_std]` proportional, multi-size, anti-aliased & CJK-capable font interface.
///
/// Implemented by both [`Font5x7`] (`7px` 1-bpp ASCII) and [`PackedFont`] (`1/2/4/8 bpp` CJK & multi-size).
pub trait TextFont: Sync {
    /// Nominal line height in physical pixels.
    fn line_height(&self) -> i32;

    /// Baseline ascent from top of line box in physical pixels.
    fn ascent(&self) -> i32;

    /// Horizontal advance of a single character in physical pixels.
    fn char_advance(&self, ch: char) -> i32;

    /// Measures a single line of UTF-8 text (`(width, height)` in physical pixels).
    fn measure_line(&self, text: &str) -> (i32, i32) {
        let mut w = 0i32;
        for ch in text.chars() {
            if ch == '\n' {
                break;
            }
            w += self.char_advance(ch);
        }
        (w, self.line_height())
    }

    /// Draws a single line of UTF-8 text onto an object-safe [`Canvas`].
    fn draw_line_dyn(
        &self,
        canvas: &mut dyn Canvas,
        x: i32,
        y: i32,
        text: &str,
        fg: Color,
        bg: Option<Color>,
    ) -> IRect;
}

/// Ergonomic extension helpers for any [`TextFont`] on any generic `C: Canvas + ?Sized`.
pub fn draw_text_line<C: Canvas + ?Sized>(
    font: &dyn TextFont,
    canvas: &mut C,
    x: i32,
    y: i32,
    text: &str,
    fg: Color,
    bg: Option<Color>,
) -> IRect {
    let mut wrap = DynCanvasWrap(canvas);
    font.draw_line_dyn(&mut wrap, x, y, text, fg, bg)
}

/// Returns `true` for CJK ideographs, Kana, Hangul, fullwidth punctuation, and Emoji where a line
/// break is permitted immediately after (or before) the character without requiring ASCII spaces.
#[inline]
pub const fn is_cjk_breakable(ch: char) -> bool {
    let u = ch as u32;
    (u >= 0x2E80 && u <= 0x9FFF)
        || (u >= 0xF900 && u <= 0xFAFF)
        || (u >= 0xFE30 && u <= 0xFE6F)
        || (u >= 0xFF01 && u <= 0xFFEF)
        || (u >= 0x1F300 && u <= 0x1FAFF)
}

/// Zero-heap iterator yielding wrapped UTF-8 line slices fitting within `max_width` pixels.
///
/// Honors explicit `\n`, breaks on ASCII spaces for Latin words, breaks cleanly between CJK
/// ideographs / fullwidth punctuation, and falls back to character-level breaking if a single
/// unspaced token exceeds `max_width`.
pub struct WrappedLineIter<'a> {
    font: &'a dyn TextFont,
    rem: &'a str,
    max_width: i32,
    done: bool,
}

impl<'a> WrappedLineIter<'a> {
    #[inline]
    pub fn new(font: &'a dyn TextFont, text: &'a str, max_width: i32) -> Self {
        Self {
            font,
            rem: text,
            max_width: max_width.max(1),
            done: text.is_empty(),
        }
    }
}

impl<'a> Iterator for WrappedLineIter<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        if self.rem.is_empty() {
            self.done = true;
            return None;
        }

        let mut width = 0i32;
        let mut last_break_end: Option<(usize, usize)> = None;

        for (chars_in_line, (byte_idx, ch)) in self.rem.char_indices().enumerate() {
            let ch_len = ch.len_utf8();
            if ch == '\n' {
                let line = &self.rem[..byte_idx];
                self.rem = &self.rem[byte_idx + 1..];
                if self.rem.is_empty() {
                    self.done = true;
                }
                return Some(line);
            }

            let adv = self.font.char_advance(ch);
            if chars_in_line > 0 && width + adv > self.max_width {
                if ch == ' ' || ch == '\t' {
                    let line = &self.rem[..byte_idx];
                    self.rem = self.rem[byte_idx + ch_len..].trim_start_matches(' ');
                    if self.rem.is_empty() {
                        self.done = true;
                    }
                    return Some(line);
                }
                if let Some((end_b, next_b)) = last_break_end {
                    let line = &self.rem[..end_b];
                    self.rem = &self.rem[next_b..];
                    if self.rem.is_empty() {
                        self.done = true;
                    }
                    return Some(line);
                }
                // Single token wider than max_width: break at current char boundary
                let line = &self.rem[..byte_idx];
                self.rem = &self.rem[byte_idx..];
                return Some(line);
            }

            width += adv;

            if ch == ' ' || ch == '\t' {
                last_break_end = Some((byte_idx, byte_idx + ch_len));
            } else if is_cjk_breakable(ch) {
                let after = byte_idx + ch_len;
                last_break_end = Some((after, after));
            }
        }

        let line = self.rem;
        self.rem = "";
        self.done = true;
        Some(line)
    }
}

/// Measures multi-line wrapped UTF-8 text (`(max_line_width, total_height)` in physical pixels).
pub fn measure_text_wrapped(font: &dyn TextFont, text: &str, max_width: i32) -> (i32, i32) {
    let lh = font.line_height();
    if text.is_empty() {
        return (0, lh);
    }
    let mut widest = 0i32;
    let mut lines = 0i32;
    for line in WrappedLineIter::new(font, text, max_width) {
        let (w, _) = font.measure_line(line);
        if w > widest {
            widest = w;
        }
        lines += 1;
    }
    (widest, (lines.max(1)) * lh)
}

/// Draws multi-line wrapped UTF-8 text starting at `(x, y)` within `max_width` and returns its bounds.
pub fn draw_text_wrapped<C: Canvas + ?Sized>(
    font: &dyn TextFont,
    canvas: &mut C,
    x: i32,
    y: i32,
    max_width: i32,
    text: &str,
    fg: Color,
) -> IRect {
    let lh = font.line_height();
    let clip = canvas.clip_rect();
    let mut cur_y = y;
    let mut widest = 0i32;
    let mut wrap = DynCanvasWrap(canvas);

    for line in WrappedLineIter::new(font, text, max_width) {
        if cur_y + lh > clip.y0 && cur_y < clip.y1 {
            let r = font.draw_line_dyn(&mut wrap, x, cur_y, line, fg, None);
            if r.width() > widest {
                widest = r.width();
            }
        } else {
            let (w, _) = font.measure_line(line);
            if w > widest {
                widest = w;
            }
        }
        cur_y += lh;
    }
    IRect::new(x, y, widest, (cur_y - y).max(lh))
}

/// Glyph descriptor inside an offline-packed [`PackedFont`] (`lv_font_conv`-equivalent format).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedGlyph {
    /// Unicode scalar value (table MUST be sorted ascending by `ch` for `O(log N)` binary search).
    pub ch: char,
    /// Horizontal cursor advance in pixels.
    pub advance_x: u8,
    /// Horizontal bearing offset from cursor `x` in pixels.
    pub offset_x: i8,
    /// Vertical offset from top of line box (`y`) in pixels.
    pub offset_y: i8,
    /// Bitmap bounding box width in pixels.
    pub width: u8,
    /// Bitmap bounding box height in pixels.
    pub height: u8,
    /// Byte offset into [`PackedFont::data`].
    pub data_offset: u32,
}

/// `#![no_std]` zero-heap `1 / 2 / 4 / 8 bpp` anti-aliased proportional & CJK subset font.
///
/// Generated offline by `tools/cpui-fontconv` from any `.ttf` / `.otf` font (such as Fusion Pixel
/// Font, HarmonyOS Sans SC, or Noto Sans CJK) and stored purely in Flash `.rodata` (`0` RAM / `0` Heap).
#[derive(Debug, Clone, Copy)]
pub struct PackedFont {
    /// Line height in physical pixels.
    pub line_height: u8,
    /// Baseline ascent from top of line box in physical pixels.
    pub ascent: u8,
    /// Bits per alpha sample (`1`, `2`, `4`, or `8`).
    pub bpp: u8,
    /// Sorted glyph table (`O(log N)` binary search).
    pub glyphs: &'static [PackedGlyph],
    /// Tightly MSB-first bit-packed glyph alpha bitmaps in `.rodata`.
    pub data: &'static [u8],
}

impl PackedFont {
    /// Looks up `ch` via `O(log N)` binary search.
    #[inline]
    pub fn lookup(&self, ch: char) -> Option<&'static PackedGlyph> {
        self.glyphs
            .binary_search_by_key(&(ch as u32), |g| g.ch as u32)
            .ok()
            .map(|idx| &self.glyphs[idx])
    }
}

impl TextFont for PackedFont {
    #[inline]
    fn line_height(&self) -> i32 {
        self.line_height as i32
    }

    #[inline]
    fn ascent(&self) -> i32 {
        self.ascent as i32
    }

    #[inline]
    fn char_advance(&self, ch: char) -> i32 {
        if let Some(g) = self.lookup(ch) {
            g.advance_x as i32
        } else if ch.is_ascii() {
            FONT_5X7.advance_x()
        } else {
            self.line_height as i32
        }
    }

    fn draw_line_dyn(
        &self,
        canvas: &mut dyn Canvas,
        x: i32,
        y: i32,
        text: &str,
        fg: Color,
        bg: Option<Color>,
    ) -> IRect {
        let lh = self.line_height as i32;
        let clip = canvas.clip_rect();
        if let Some(bg_c) = bg {
            let (tw, _) = self.measure_line(text);
            canvas.fill_rect(IRect::new(x, y, tw, lh), bg_c);
        }
        let mut cursor_x = x;
        for ch in text.chars() {
            if ch == '\n' {
                break;
            }
            if let Some(g) = self.lookup(ch) {
                let adv = g.advance_x as i32;
                let gx = cursor_x + g.offset_x as i32;
                let gy = y + g.offset_y as i32;
                let gw = g.width as usize;
                let gh = g.height as usize;
                if gw > 0
                    && gh > 0
                    && gx + (gw as i32) > clip.x0
                    && gx < clip.x1
                    && gy + (gh as i32) > clip.y0
                    && gy < clip.y1
                {
                    let total_bits = gw * gh * (self.bpp as usize);
                    let byte_len = total_bits.div_ceil(8);
                    let start = g.data_offset as usize;
                    if let Some(slice) = self.data.get(start..start + byte_len) {
                        canvas.blend_alpha_mask((gx, gy), gw, gh, self.bpp, slice, fg);
                    }
                }
                cursor_x += adv;
            } else if ch.is_ascii() {
                // Automatic compact ASCII fallback if subset omitted an ASCII glyph
                let y_off = y + (lh - FONT_5X7.glyph_height()).max(0) / 2;
                FONT_5X7.draw_char(canvas, cursor_x, y_off, ch, fg, None);
                cursor_x += FONT_5X7.advance_x();
            } else {
                // Missing CJK placeholder box
                let box_sz = (lh - 2).max(6);
                canvas.stroke_rect(IRect::new(cursor_x + 1, y + 1, box_sz - 2, box_sz), 1, fg);
                cursor_x += lh;
            }
        }
        IRect::new(x, y, (cursor_x - x).max(0), lh)
    }
}

/// Fixed-pitch monochrome bitmap font interface.
pub trait BitmapFont {
    /// Glyph bitmap width in pixels.
    fn glyph_width(&self) -> i32;
    /// Glyph bitmap height in pixels.
    fn glyph_height(&self) -> i32;
    /// Horizontal advance per character (including inter-glyph spacing).
    fn advance_x(&self) -> i32;
    /// Vertical line height (including line spacing).
    fn line_height(&self) -> i32;
    /// Draws a single character at `(x, y)` onto `canvas`.
    fn draw_char<C: Canvas + ?Sized>(
        &self,
        canvas: &mut C,
        x: i32,
        y: i32,
        ch: char,
        fg: Color,
        bg: Option<Color>,
    );

    /// Measures a single-line ASCII/UTF-8 string's width and height in pixels.
    fn measure_str(&self, text: &str) -> (i32, i32) {
        let count = text.chars().count() as i32;
        if count == 0 {
            return (0, self.glyph_height());
        }
        let w = (count - 1) * self.advance_x() + self.glyph_width();
        (w, self.glyph_height())
    }

    /// Draws a string starting at `(x, y)` and returns its bounding rectangle.
    fn draw_str<C: Canvas + ?Sized>(
        &self,
        canvas: &mut C,
        x: i32,
        y: i32,
        text: &str,
        fg: Color,
        bg: Option<Color>,
    ) -> IRect {
        let mut cursor_x = x;
        let adv = self.advance_x();
        let h = self.glyph_height();
        let clip = canvas.clip_rect();
        for ch in text.chars() {
            // Fast horizontal reject against current strip/page clip rect.
            if cursor_x + adv > clip.x0 && cursor_x < clip.x1 && y + h > clip.y0 && y < clip.y1 {
                self.draw_char(canvas, cursor_x, y, ch, fg, bg);
                if let Some(bg_color) = bg {
                    let gap = adv - self.glyph_width();
                    if gap > 0 {
                        canvas.fill_rect(
                            IRect::new(cursor_x + self.glyph_width(), y, gap, h),
                            bg_color,
                        );
                    }
                }
            }
            cursor_x += adv;
        }
        let (w, _) = self.measure_str(text);
        IRect::new(x, y, w, h)
    }
}

/// Classic 5×7 printable ASCII bitmap font (6×8 cell), column-major (`5 bytes` per glyph,
/// `475 bytes` total in `.rodata`). Fits comfortably on STM32F103C8T6 / CH32 / OLED 128×64.
#[derive(Debug, Clone, Copy, Default)]
pub struct Font5x7;

/// Singleton instance of [`Font5x7`].
pub const FONT_5X7: Font5x7 = Font5x7;

impl BitmapFont for Font5x7 {
    #[inline]
    fn glyph_width(&self) -> i32 {
        5
    }

    #[inline]
    fn glyph_height(&self) -> i32 {
        7
    }

    #[inline]
    fn advance_x(&self) -> i32 {
        6
    }

    #[inline]
    fn line_height(&self) -> i32 {
        9
    }

    fn draw_char<C: Canvas + ?Sized>(
        &self,
        canvas: &mut C,
        x: i32,
        y: i32,
        ch: char,
        fg: Color,
        bg: Option<Color>,
    ) {
        let code = ch as u32;
        let idx = if (0x20..=0x7E).contains(&code) {
            (code - 0x20) as usize
        } else {
            (b'?' - 0x20) as usize
        };
        let cols = &GLYPHS_5X7[idx];
        let clip = canvas.clip_rect();
        let target = IRect::new(x, y, 5, 7).intersect(clip);
        if target.is_empty() {
            return;
        }
        for px in target.x0..target.x1 {
            let col_bits = cols[(px - x) as usize];
            for py in target.y0..target.y1 {
                let row = (py - y) as u8;
                if (col_bits >> row) & 1 != 0 {
                    canvas.set_pixel(px, py, fg);
                } else if let Some(bg_color) = bg {
                    canvas.set_pixel(px, py, bg_color);
                }
            }
        }
    }
}

impl TextFont for Font5x7 {
    #[inline]
    fn line_height(&self) -> i32 {
        7
    }

    #[inline]
    fn ascent(&self) -> i32 {
        7
    }

    #[inline]
    fn char_advance(&self, _ch: char) -> i32 {
        6
    }

    #[inline]
    fn measure_line(&self, text: &str) -> (i32, i32) {
        self.measure_str(text)
    }

    fn draw_line_dyn(
        &self,
        canvas: &mut dyn Canvas,
        x: i32,
        y: i32,
        text: &str,
        fg: Color,
        bg: Option<Color>,
    ) -> IRect {
        self.draw_str(canvas, x, y, text, fg, bg)
    }
}

/// 5x7 column-major ASCII glyphs (`0x20` ' ' through `0x7E` '~'), LSB = top row.
#[rustfmt::skip]
const GLYPHS_5X7: [[u8; 5]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00], // ' '
    [0x00, 0x00, 0x5F, 0x00, 0x00], // '!'
    [0x00, 0x07, 0x00, 0x07, 0x00], // '"'
    [0x14, 0x7F, 0x14, 0x7F, 0x14], // '#'
    [0x24, 0x2A, 0x7F, 0x2A, 0x12], // '$'
    [0x23, 0x13, 0x08, 0x64, 0x62], // '%'
    [0x36, 0x49, 0x55, 0x22, 0x50], // '&'
    [0x00, 0x05, 0x03, 0x00, 0x00], // '\''
    [0x00, 0x1C, 0x22, 0x41, 0x00], // '('
    [0x00, 0x41, 0x22, 0x1C, 0x00], // ')'
    [0x14, 0x08, 0x3E, 0x08, 0x14], // '*'
    [0x08, 0x08, 0x3E, 0x08, 0x08], // '+'
    [0x00, 0x50, 0x30, 0x00, 0x00], // ','
    [0x08, 0x08, 0x08, 0x08, 0x08], // '-'
    [0x00, 0x60, 0x60, 0x00, 0x00], // '.'
    [0x20, 0x10, 0x08, 0x04, 0x02], // '/'
    [0x3E, 0x51, 0x49, 0x45, 0x3E], // '0'
    [0x00, 0x42, 0x7F, 0x40, 0x00], // '1'
    [0x42, 0x61, 0x51, 0x49, 0x46], // '2'
    [0x21, 0x41, 0x45, 0x4B, 0x31], // '3'
    [0x18, 0x14, 0x12, 0x7F, 0x10], // '4'
    [0x27, 0x45, 0x45, 0x45, 0x39], // '5'
    [0x3C, 0x4A, 0x49, 0x49, 0x30], // '6'
    [0x01, 0x71, 0x09, 0x05, 0x03], // '7'
    [0x36, 0x49, 0x49, 0x49, 0x36], // '8'
    [0x06, 0x49, 0x49, 0x29, 0x1E], // '9'
    [0x00, 0x36, 0x36, 0x00, 0x00], // ':'
    [0x00, 0x56, 0x36, 0x00, 0x00], // ';'
    [0x08, 0x14, 0x22, 0x41, 0x00], // '<'
    [0x14, 0x14, 0x14, 0x14, 0x14], // '='
    [0x00, 0x41, 0x22, 0x14, 0x08], // '>'
    [0x02, 0x01, 0x51, 0x09, 0x06], // '?'
    [0x32, 0x49, 0x79, 0x41, 0x3E], // '@'
    [0x7E, 0x11, 0x11, 0x11, 0x7E], // 'A'
    [0x7F, 0x49, 0x49, 0x49, 0x36], // 'B'
    [0x3E, 0x41, 0x41, 0x41, 0x22], // 'C'
    [0x7F, 0x41, 0x41, 0x22, 0x1C], // 'D'
    [0x7F, 0x49, 0x49, 0x49, 0x41], // 'E'
    [0x7F, 0x09, 0x09, 0x09, 0x01], // 'F'
    [0x3E, 0x41, 0x49, 0x49, 0x7A], // 'G'
    [0x7F, 0x08, 0x08, 0x08, 0x7F], // 'H'
    [0x00, 0x41, 0x7F, 0x41, 0x00], // 'I'
    [0x20, 0x40, 0x41, 0x3F, 0x01], // 'J'
    [0x7F, 0x08, 0x14, 0x22, 0x41], // 'K'
    [0x7F, 0x40, 0x40, 0x40, 0x40], // 'L'
    [0x7F, 0x02, 0x0C, 0x02, 0x7F], // 'M'
    [0x7F, 0x04, 0x08, 0x10, 0x7F], // 'N'
    [0x3E, 0x41, 0x41, 0x41, 0x3E], // 'O'
    [0x7F, 0x09, 0x09, 0x09, 0x06], // 'P'
    [0x3E, 0x41, 0x51, 0x21, 0x5E], // 'Q'
    [0x7F, 0x09, 0x19, 0x29, 0x46], // 'R'
    [0x46, 0x49, 0x49, 0x49, 0x31], // 'S'
    [0x01, 0x01, 0x7F, 0x01, 0x01], // 'T'
    [0x3F, 0x40, 0x40, 0x40, 0x3F], // 'U'
    [0x1F, 0x20, 0x40, 0x20, 0x1F], // 'V'
    [0x3F, 0x40, 0x38, 0x40, 0x3F], // 'W'
    [0x63, 0x14, 0x08, 0x14, 0x63], // 'X'
    [0x07, 0x08, 0x70, 0x08, 0x07], // 'Y'
    [0x61, 0x51, 0x49, 0x45, 0x43], // 'Z'
    [0x00, 0x7F, 0x41, 0x41, 0x00], // '['
    [0x02, 0x04, 0x08, 0x10, 0x20], // '\\'
    [0x00, 0x41, 0x41, 0x7F, 0x00], // ']'
    [0x04, 0x02, 0x01, 0x02, 0x04], // '^'
    [0x40, 0x40, 0x40, 0x40, 0x40], // '_'
    [0x00, 0x01, 0x02, 0x04, 0x00], // '`'
    [0x20, 0x54, 0x54, 0x54, 0x78], // 'a'
    [0x7F, 0x48, 0x44, 0x44, 0x38], // 'b'
    [0x38, 0x44, 0x44, 0x44, 0x20], // 'c'
    [0x38, 0x44, 0x44, 0x48, 0x7F], // 'd'
    [0x38, 0x54, 0x54, 0x54, 0x18], // 'e'
    [0x08, 0x7E, 0x09, 0x01, 0x02], // 'f'
    [0x0C, 0x52, 0x52, 0x52, 0x3E], // 'g'
    [0x7F, 0x08, 0x04, 0x04, 0x78], // 'h'
    [0x00, 0x44, 0x7D, 0x40, 0x00], // 'i'
    [0x20, 0x40, 0x44, 0x3D, 0x00], // 'j'
    [0x7F, 0x10, 0x28, 0x44, 0x00], // 'k'
    [0x00, 0x41, 0x7F, 0x40, 0x00], // 'l'
    [0x7C, 0x04, 0x18, 0x04, 0x78], // 'm'
    [0x7C, 0x08, 0x04, 0x04, 0x78], // 'n'
    [0x38, 0x44, 0x44, 0x44, 0x38], // 'o'
    [0x7C, 0x14, 0x14, 0x14, 0x08], // 'p'
    [0x08, 0x14, 0x14, 0x18, 0x7C], // 'q'
    [0x7C, 0x08, 0x04, 0x04, 0x08], // 'r'
    [0x48, 0x54, 0x54, 0x54, 0x20], // 's'
    [0x04, 0x3F, 0x44, 0x40, 0x20], // 't'
    [0x3C, 0x40, 0x40, 0x20, 0x7C], // 'u'
    [0x1C, 0x20, 0x40, 0x20, 0x1C], // 'v'
    [0x3C, 0x40, 0x30, 0x40, 0x3C], // 'w'
    [0x44, 0x28, 0x10, 0x28, 0x44], // 'x'
    [0x0C, 0x50, 0x50, 0x50, 0x3C], // 'y'
    [0x44, 0x64, 0x54, 0x4C, 0x44], // 'z'
    [0x00, 0x08, 0x36, 0x41, 0x00], // '{'
    [0x00, 0x00, 0x7F, 0x00, 0x00], // '|'
    [0x00, 0x41, 0x36, 0x08, 0x00], // '}'
    [0x10, 0x08, 0x08, 0x10, 0x08], // '~'
];
