//! Pure-CPU drawing surfaces (`StripBuffer`, `MonoPageBuffer`) and unified `Canvas` trait.
//!
//! Both generic pixel strips (for ST7789 RGB565 / Linux fbdev / desktop XRGB8888) and
//! u8g2-style vertical-byte monochrome pages (128 bytes for a 128x64 OLED) implement
//! [`Canvas`], so the exact same drawing code works across all hardware tiers.

use crate::IRect;
use crate::pixel::{Color, Pixel};

/// Unified CPU drawing target clipped to a physical-pixel tile/strip/page.
pub trait Canvas {
    /// Physical-pixel bounds currently backed by this buffer.
    fn clip_rect(&self) -> IRect;

    /// Clears the entire backing buffer to `color`.
    fn clear(&mut self, color: Color);

    /// Plots a single pixel at physical coordinates `(x, y)` if inside `clip_rect()`.
    fn set_pixel(&mut self, x: i32, y: i32, color: Color);

    /// Alpha-blends `fg` (`alpha` in `0..=255`) over the existing pixel at `(x, y)`.
    ///
    /// On color strip buffers (`Rgb565`, `Xrgb8888`), reads the underlying pixel and performs
    /// integer alpha compositing; on 1-bit monochrome pages, thresholds at `alpha >= 112`.
    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, fg: Color, alpha: u8) {
        if alpha >= 112 {
            self.set_pixel(x, y, fg);
        }
    }

    /// Blends a row-major `1 / 2 / 4 / 8 bpp` packed alpha mask (`width × height`) of `fg` at `pos`.
    ///
    /// Row-packed MSB-first per byte (each row padded OR tightly bit-packed across the glyph:
    /// here **tightly bit-packed MSB-first across `width * height` pixels** for minimum MCU Flash,
    /// matching `lv_font_conv` tight bitmap packing!).
    /// Hardware 2D blitters (`AcceleratedStripBuffer` / `DMA2D CM_A4`/`CM_A8`) override this directly!
    #[allow(clippy::too_many_arguments)]
    fn blend_alpha_mask(
        &mut self,
        pos: (i32, i32),
        width: usize,
        height: usize,
        bpp: u8,
        packed: &[u8],
        fg: Color,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let target = IRect::new(pos.0, pos.1, width as i32, height as i32).intersect(self.clip_rect());
        if target.is_empty() {
            return;
        }
        for py in target.y0..target.y1 {
            let row = (py - pos.1) as usize;
            for px in target.x0..target.x1 {
                let col = (px - pos.0) as usize;
                let p_idx = row * width + col;
                let alpha = unpack_alpha_sample(packed, p_idx, bpp);
                if alpha > 0 {
                    self.blend_pixel(px, py, fg, alpha);
                }
            }
        }
    }

    /// Fills an opaque rectangle clipped to `clip_rect()`.
    fn fill_rect(&mut self, rect: IRect, color: Color) {
        let clipped = rect.intersect(self.clip_rect());
        if clipped.is_empty() {
            return;
        }
        for y in clipped.y0..clipped.y1 {
            for x in clipped.x0..clipped.x1 {
                self.set_pixel(x, y, color);
            }
        }
    }

    /// Draws a horizontal line of length `w` starting at `(x, y)`.
    fn draw_hline(&mut self, x: i32, y: i32, w: i32, color: Color) {
        if w > 0 {
            self.fill_rect(IRect::new(x, y, w, 1), color);
        }
    }

    /// Draws a vertical line of length `h` starting at `(x, y)`.
    fn draw_vline(&mut self, x: i32, y: i32, h: i32, color: Color) {
        if h > 0 {
            self.fill_rect(IRect::new(x, y, 1, h), color);
        }
    }

    /// Draws a 1-pixel or `thickness`-pixel rectangle outline inside `rect`.
    fn stroke_rect(&mut self, rect: IRect, thickness: i32, color: Color) {
        if rect.is_empty() || thickness <= 0 {
            return;
        }
        let t = thickness.min(rect.width()).min(rect.height());
        // Top & bottom
        self.fill_rect(IRect::new(rect.x0, rect.y0, rect.width(), t), color);
        self.fill_rect(IRect::new(rect.x0, rect.y1 - t, rect.width(), t), color);
        // Left & right (between top and bottom)
        let inner_h = rect.height() - 2 * t;
        if inner_h > 0 {
            self.fill_rect(IRect::new(rect.x0, rect.y0 + t, t, inner_h), color);
            self.fill_rect(IRect::new(rect.x1 - t, rect.y0 + t, t, inner_h), color);
        }
    }

    /// Draws an opaque horizontal progress bar with `filled_px` filled pixels on the left.
    fn draw_bar(&mut self, rect: IRect, filled_px: u32, fg: Color, bg: Color) {
        if rect.is_empty() {
            return;
        }
        let split = rect.x0.saturating_add_unsigned(filled_px).min(rect.x1);
        if split > rect.x0 {
            self.fill_rect(
                IRect {
                    x0: rect.x0,
                    y0: rect.y0,
                    x1: split,
                    y1: rect.y1,
                },
                fg,
            );
        }
        if split < rect.x1 {
            self.fill_rect(
                IRect {
                    x0: split,
                    y0: rect.y0,
                    x1: rect.x1,
                    y1: rect.y1,
                },
                bg,
            );
        }
    }

    /// Draws a 1-bit row-major monochrome bitmap (`rect.width()` × `rect.height()`, MSB-first per row)
    /// inside `rect` using `fg` for 1-bits and optional `bg` for 0-bits.
    fn draw_bitmap_1bpp(&mut self, rect: IRect, data: &[u8], fg: Color, bg: Option<Color>) {
        let target = rect.intersect(self.clip_rect());
        if target.is_empty() {
            return;
        }
        let stride = (rect.width() as usize).div_ceil(8);
        for py in target.y0..target.y1 {
            let row_idx = (py - rect.y0) as usize;
            let row_start = row_idx * stride;
            for px in target.x0..target.x1 {
                let col_idx = (px - rect.x0) as usize;
                let byte_idx = row_start + (col_idx >> 3);
                if byte_idx >= data.len() {
                    continue;
                }
                let bit = (data[byte_idx] >> (7 - (col_idx & 7))) & 1;
                if bit != 0 {
                    self.set_pixel(px, py, fg);
                } else if let Some(bg_color) = bg {
                    self.set_pixel(px, py, bg_color);
                }
            }
        }
    }
}

/// Row-major CPU pixel strip buffer backed by a caller-owned slice `&mut [P]`.
///
/// Works for `Mono1`, `Rgb565` (e.g. 284x4 = 1136 pixels = 2272 bytes), and `Xrgb8888`.
pub struct StripBuffer<'a, P: Pixel> {
    rect: IRect,
    pixels: &'a mut [P],
}

impl<'a, P: Pixel> StripBuffer<'a, P> {
    /// Binds `rect` to the leading `rect.width() * rect.height()` elements of `buf`.
    ///
    /// Returns `None` if `rect` is empty or `buf` is too small.
    pub fn new(rect: IRect, buf: &'a mut [P]) -> Option<Self> {
        if rect.is_empty() {
            return None;
        }
        let count = (rect.width() as usize).checked_mul(rect.height() as usize)?;
        if buf.len() < count {
            return None;
        }
        Some(Self {
            rect,
            pixels: &mut buf[..count],
        })
    }

    /// Physical pixel bounds of this strip.
    #[inline]
    pub fn rect(&self) -> IRect {
        self.rect
    }

    /// Rendered row-major pixels (`width * height` elements).
    #[inline]
    pub fn pixels(&self) -> &[P] {
        self.pixels
    }

    /// Mutable row-major pixel slice (used by hardware 2D blitters / DMA2D).
    #[inline]
    pub fn pixels_mut(&mut self) -> &mut [P] {
        self.pixels
    }
}

/// Unpacks sample `p_idx` from a tightly MSB-first bit-packed `1 / 2 / 4 / 8 bpp` alpha slice to `0..=255`.
#[inline]
pub fn unpack_alpha_sample(packed: &[u8], p_idx: usize, bpp: u8) -> u8 {
    match bpp {
        8 => packed.get(p_idx).copied().unwrap_or(0),
        4 => {
            let b = packed.get(p_idx >> 1).copied().unwrap_or(0);
            let nib = if (p_idx & 1) == 0 { b >> 4 } else { b & 0x0F };
            nib * 17 // 0..15 -> 0..255
        }
        2 => {
            let b = packed.get(p_idx >> 2).copied().unwrap_or(0);
            let shift = 6 - ((p_idx & 3) << 1);
            ((b >> shift) & 0x03) * 85 // 0..3 -> 0..255
        }
        1 => {
            let b = packed.get(p_idx >> 3).copied().unwrap_or(0);
            let bit = (b >> (7 - (p_idx & 7))) & 1;
            if bit != 0 { 255 } else { 0 }
        }
        _ => 0,
    }
}

impl<P: Pixel> Canvas for StripBuffer<'_, P> {
    #[inline]
    fn clip_rect(&self) -> IRect {
        self.rect
    }

    #[inline]
    fn clear(&mut self, color: Color) {
        self.pixels.fill(P::from_color(color));
    }

    #[inline]
    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        if !self.rect.contains(x, y) {
            return;
        }
        let w = self.rect.width() as usize;
        let idx = (y - self.rect.y0) as usize * w + (x - self.rect.x0) as usize;
        self.pixels[idx] = P::from_color(color);
    }

    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, fg: Color, alpha: u8) {
        if alpha == 0 || !self.rect.contains(x, y) {
            return;
        }
        let w = self.rect.width() as usize;
        let idx = (y - self.rect.y0) as usize * w + (x - self.rect.x0) as usize;
        self.pixels[idx].blend_mask(fg, alpha);
    }

    fn blend_alpha_mask(
        &mut self,
        pos: (i32, i32),
        width: usize,
        height: usize,
        bpp: u8,
        packed: &[u8],
        fg: Color,
    ) {
        let clip = IRect::new(pos.0, pos.1, width as i32, height as i32).intersect(self.rect);
        if clip.is_empty() {
            return;
        }
        let stride = self.rect.width() as usize;
        for y in clip.y0..clip.y1 {
            let start = (y - self.rect.y0) as usize * stride + (clip.x0 - self.rect.x0) as usize;
            let row = &mut self.pixels[start..start + clip.width() as usize];
            let src = (y - pos.1) as usize * width + (clip.x0 - pos.0) as usize;
            match bpp {
                8 => {
                    for (pixel, &alpha) in row.iter_mut().zip(packed.get(src..).unwrap_or_default())
                    {
                        pixel.blend_mask(fg, alpha);
                    }
                }
                4 => {
                    // A clipped row can start in the low nibble of the previous byte.
                    let (head, rest) = row.split_at_mut(src & 1);
                    if let Some(pixel) = head.first_mut() {
                        pixel.blend_mask(fg, unpack_alpha_sample(packed, src, 4));
                    }
                    let bytes = packed.get(src.div_ceil(2)..).unwrap_or_default();
                    for (pair, &byte) in rest.chunks_mut(2).zip(bytes) {
                        pair[0].blend_mask(fg, (byte >> 4) * 17);
                        if let Some(pixel) = pair.get_mut(1) {
                            pixel.blend_mask(fg, (byte & 15) * 17);
                        }
                    }
                }
                _ => {
                    for (i, pixel) in row.iter_mut().enumerate() {
                        pixel.blend_mask(fg, unpack_alpha_sample(packed, src + i, bpp));
                    }
                }
            }
        }
    }

    fn fill_rect(&mut self, rect: IRect, color: Color) {
        let clipped = rect.intersect(self.rect);
        if clipped.is_empty() {
            return;
        }
        let pixel = P::from_color(color);
        let stride = self.rect.width() as usize;
        let x_start = (clipped.x0 - self.rect.x0) as usize;
        let x_end = (clipped.x1 - self.rect.x0) as usize;
        for y in clipped.y0..clipped.y1 {
            let row_offset = (y - self.rect.y0) as usize * stride;
            self.pixels[row_offset + x_start..row_offset + x_end].fill(pixel);
        }
    }
}

/// u8g2 / SSD1306-compatible 1-bit vertical-byte page buffer.
///
/// Each byte encodes 8 vertical pixels (`bit 0` = `y0`, `bit 7` = `y0 + 7`).
/// For a 128×64 OLED, a full-width page buffer is only **128 bytes** on the stack!
pub struct MonoPageBuffer<'a> {
    page: u8,
    rect: IRect,
    bytes: &'a mut [u8],
}

impl<'a> MonoPageBuffer<'a> {
    /// Binds a page slice (`rect.height() <= 8`, `rect.y0 == page * 8`) to `buf`.
    ///
    /// Returns `None` if `rect` is empty, taller than 8 pixels, or `buf.len() < rect.width()`.
    pub fn new(page: u8, rect: IRect, buf: &'a mut [u8]) -> Option<Self> {
        if rect.is_empty() || rect.height() > 8 || rect.y0 != (page as i32) * 8 {
            return None;
        }
        let w = rect.width() as usize;
        if buf.len() < w {
            return None;
        }
        Some(Self {
            page,
            rect,
            bytes: &mut buf[..w],
        })
    }

    /// Page index (`0..=7` for 64px tall OLEDs).
    #[inline]
    pub fn page(&self) -> u8 {
        self.page
    }

    /// Physical pixel bounds of this page slice.
    #[inline]
    pub fn rect(&self) -> IRect {
        self.rect
    }

    /// Vertical-byte-packed pixels ready to transmit over I2C/SPI to SSD1306/SH1106.
    #[inline]
    pub fn bytes(&self) -> &[u8] {
        self.bytes
    }
}

impl Canvas for MonoPageBuffer<'_> {
    #[inline]
    fn clip_rect(&self) -> IRect {
        self.rect
    }

    #[inline]
    fn clear(&mut self, color: Color) {
        let on = color.to_mono1().0;
        let fill_byte = if on {
            let h = self.rect.height() as u32;
            if h >= 8 { 0xFF } else { ((1u16 << h) - 1) as u8 }
        } else {
            0x00
        };
        self.bytes.fill(fill_byte);
    }

    #[inline]
    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        if !self.rect.contains(x, y) {
            return;
        }
        let col = (x - self.rect.x0) as usize;
        let bit = 1u8 << ((y - self.rect.y0) as u8);
        if color.to_mono1().0 {
            self.bytes[col] |= bit;
        } else {
            self.bytes[col] &= !bit;
        }
    }

    fn fill_rect(&mut self, rect: IRect, color: Color) {
        let clipped = rect.intersect(self.rect);
        if clipped.is_empty() {
            return;
        }
        let y_start = (clipped.y0 - self.rect.y0) as u32;
        let y_len = clipped.height() as u32;
        let mask = (((1u16 << y_len) - 1) << y_start) as u8;
        let x_start = (clipped.x0 - self.rect.x0) as usize;
        let x_end = (clipped.x1 - self.rect.x0) as usize;
        if color.to_mono1().0 {
            for b in &mut self.bytes[x_start..x_end] {
                *b |= mask;
            }
        } else {
            for b in &mut self.bytes[x_start..x_end] {
                *b &= !mask;
            }
        }
    }
}

/// Zero-overhead sub-region clipped view over any [`Canvas`].
///
/// Used by animated reveals (`collapsible`, `accordion`) and pixel-gliding viewports (`list_smooth`)
/// so partially revealed children never bleed outside their animated clip box.
pub struct ClippedCanvas<'a, C: Canvas + ?Sized> {
    inner: &'a mut C,
    clip: IRect,
}

impl<'a, C: Canvas + ?Sized> ClippedCanvas<'a, C> {
    /// Intersects `sub_clip` with `inner.clip_rect()`.
    #[inline]
    pub fn new(inner: &'a mut C, sub_clip: IRect) -> Self {
        let clip = inner.clip_rect().intersect(sub_clip);
        Self { inner, clip }
    }
}

impl<C: Canvas + ?Sized> Canvas for ClippedCanvas<'_, C> {
    #[inline]
    fn clip_rect(&self) -> IRect {
        self.clip
    }

    fn clear(&mut self, color: Color) {
        if !self.clip.is_empty() {
            self.inner.fill_rect(self.clip, color);
        }
    }

    #[inline]
    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        if self.clip.contains(x, y) {
            self.inner.set_pixel(x, y, color);
        }
    }

    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, fg: Color, alpha: u8) {
        if self.clip.contains(x, y) {
            self.inner.blend_pixel(x, y, fg, alpha);
        }
    }

    fn fill_rect(&mut self, rect: IRect, color: Color) {
        let clipped = rect.intersect(self.clip);
        if !clipped.is_empty() {
            self.inner.fill_rect(clipped, color);
        }
    }
}

#[cfg(test)]
mod mask_tests {
    use super::*;
    use crate::Rgb565;

    #[test]
    fn packed_blend_matches_expanded_channels() {
        for value in 0..=u16::MAX {
            let bg = Rgb565(value);
            let fg = Color::rgb(value as u8, 253, (value >> 8) as u8);
            for alpha in [0, 1, 17, 127, 128, 238, 254, 255] {
                let mut actual = bg;
                actual.blend_mask(fg, alpha);
                assert_eq!(
                    actual,
                    Color::blend_over(bg.to_color(), fg, alpha).to_rgb565()
                );
            }
        }
    }

    #[test]
    fn odd_clipped_masks_match_scalar_including_truncated_input() {
        let data = [0x1f, 0x40, 0xac, 0x73, 0x51, 0xe0, 0xb2, 0x6a];
        for bpp in [1, 2, 4, 8] {
            for x in 0..3 {
                for n in 0..=data.len() {
                    let mut buf = [Rgb565(0x3821); 9];
                    let mut strip = StripBuffer::new(IRect::new(x, 0, 3, 3), &mut buf).unwrap();
                    strip.blend_alpha_mask((0, 0), 5, 3, bpp, &data[..n], Color::WHITE);
                    for (i, pixel) in buf.iter().enumerate() {
                        let src = i / 3 * 5 + i % 3 + x as usize;
                        let a = unpack_alpha_sample(&data[..n], src, bpp);
                        assert_eq!(
                            *pixel,
                            Color::blend_over(Rgb565(0x3821).to_color(), Color::WHITE, a)
                                .to_rgb565()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn q16_matches_linear_ramp_in_both_directions() {
        let a = Color::rgba(1, 254, 0, 255);
        let b = Color::rgba(254, 1, 255, 0);
        for t in 0..=65536 {
            assert_eq!(a.lerp_q16(b, t), a.lerp(b, t as f32 / 65536.0));
        }
        assert_eq!(a.lerp_q16(b, u32::MAX), b);
    }
}
