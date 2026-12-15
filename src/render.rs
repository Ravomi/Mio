//! Display sink traits and damage-driven strip/page render loops.
//!
//! When `damage` is empty (idle frame), zero pixels are rendered and zero bytes are flushed.

use crate::IRect;
use crate::damage::{DamageList, PageIter, StripIter};
use crate::pixel::{Color, Pixel};
use crate::surface::{Canvas, MonoPageBuffer, StripBuffer};

/// Output sink receiving row-major rendered pixel strips (ST7789 SPI, Linux `/dev/fb0`, desktop).
pub trait DisplaySink<P: Pixel> {
    type Error;

    /// Flushes `pixels` (`rect.width() * rect.height()` elements) to physical region `rect`.
    fn flush(&mut self, rect: IRect, pixels: &[P]) -> Result<(), Self::Error>;
}

/// Output sink receiving u8g2 / SSD1306 vertical-byte 8-pixel monochrome pages.
pub trait MonoPageSink {
    type Error;

    /// Flushes `bytes` (`rect.width()` bytes) to page `page` starting at column `x0`.
    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error>;
}

/// Summary statistics returned by a render pass (useful for benchmarking SPI/bus traffic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct FrameStats {
    /// Number of strip/page flush calls issued to the sink.
    pub flushes: u32,
    /// Total logical pixels flushed (for `MonoPage`, counts `bytes.len() * 8` or actual page pixels).
    pub pixels: u32,
    /// Total payload bytes flushed to the sink.
    pub bytes: u32,
}

/// Renders all rectangles in `damage` using a caller-owned pixel strip buffer `strip_buf`,
/// flushing each strip to `sink`.
///
/// The strip height is chosen automatically from `strip_buf.len()` so narrow dirty regions
/// (such as a 1-pixel progress bar delta) flush in a single transfer when they fit.
pub fn render_strips<const N: usize, P, S, F>(
    damage: &DamageList<N>,
    clear_color: Color,
    strip_buf: &mut [P],
    sink: &mut S,
    mut draw: F,
) -> Result<FrameStats, S::Error>
where
    P: Pixel,
    S: DisplaySink<P>,
    F: FnMut(&mut StripBuffer<'_, P>),
{
    let mut stats = FrameStats::default();
    let pixel_bytes = core::mem::size_of::<P>() as u32;

    for &dirty in damage.as_slice() {
        for strip in StripIter::by_pixel_budget(dirty, strip_buf.len()) {
            let Some(mut canvas) = StripBuffer::new(strip, strip_buf) else {
                continue;
            };
            canvas.clear(clear_color);
            draw(&mut canvas);
            let pixels = canvas.pixels();
            sink.flush(strip, pixels)?;
            stats.flushes += 1;
            stats.pixels += pixels.len() as u32;
            stats.bytes += (pixels.len() as u32) * pixel_bytes;
        }
    }

    Ok(stats)
}

/// Renders all rectangles in `damage` into u8g2-style 8-row vertical-byte pages using a
/// caller-owned `page_buf` (e.g. `[u8; 128]` for a 128×64 OLED), flushing each page to `sink`.
pub fn render_mono_pages<const N: usize, S, F>(
    damage: &DamageList<N>,
    screen_height: i32,
    clear_color: Color,
    page_buf: &mut [u8],
    sink: &mut S,
    mut draw: F,
) -> Result<FrameStats, S::Error>
where
    S: MonoPageSink,
    F: FnMut(&mut MonoPageBuffer<'_>),
{
    let mut stats = FrameStats::default();

    for &dirty in damage.as_slice() {
        for mp in PageIter::new(dirty, screen_height) {
            // If a dirty rect is wider than `page_buf`, split horizontally into column chunks.
            let max_cols = page_buf.len().min(i32::MAX as usize) as i32;
            if max_cols == 0 {
                break;
            }
            let mut x = mp.rect.x0;
            while x < mp.rect.x1 {
                let x1 = x.saturating_add(max_cols).min(mp.rect.x1);
                let slice_rect = IRect {
                    x0: x,
                    y0: mp.rect.y0,
                    x1,
                    y1: mp.rect.y1,
                };
                if let Some(mut canvas) = MonoPageBuffer::new(mp.page, slice_rect, page_buf) {
                    canvas.clear(clear_color);
                    draw(&mut canvas);
                    let bytes = canvas.bytes();
                    sink.flush_page(mp.page, x, bytes)?;
                    stats.flushes += 1;
                    stats.bytes += bytes.len() as u32;
                    stats.pixels += (bytes.len() as u32) * (slice_rect.height() as u32);
                }
                x = x1;
            }
        }
    }

    Ok(stats)
}
