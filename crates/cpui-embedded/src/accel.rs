//! Hardware 2D GPU / Blitter acceleration (`STM32 DMA2D`, `ESP32-P4 PPA`, `NXP PXP/VGLite`)
//! and asynchronous SPI/LCD DMA ping-pong double-strip pipeline.
//!
//! Zero heap allocation (`#![no_std]`):
//! - [`HwAccel2d`] offloads `fill_rect` (`R2M`), rectangular `copy_blit` (`M2M`), and `4-bpp`/`8-bpp`
//!   anti-aliased CJK glyph blending (`DMA2D CM_A4` / `CM_A8` `M2M_BLEND`) with automatic CPU fallback.
//! - [`AsyncDisplaySink`] + [`render_strips_dma_ping_pong`] overlap CPU rendering of strip `N + 1`
//!   in buffer B while DMA shifts out strip `N` from buffer A (`T_frame = max(T_cpu, T_dma)`).

use crate::IRect;
use crate::damage::{DamageList, StripIter};
use crate::pixel::{Color, Pixel};
use crate::render::FrameStats;
use crate::surface::{Canvas, StripBuffer, unpack_alpha_sample};

/// Hardware offload counters collected during a render pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct AccelStats {
    /// Rectangular fills executed by the 2D hardware blitter (`DMA2D R2M`).
    pub hw_fills: u32,
    /// Rectangular pixel copies executed by the 2D hardware blitter (`DMA2D M2M`).
    pub hw_blits: u32,
    /// Anti-aliased (`A4` / `A8`) glyph or mask blends executed by hardware (`DMA2D M2M_BLEND`).
    pub hw_alpha_blends: u32,
    /// Operations handled by the transparent CPU fallback path.
    pub cpu_fallbacks: u32,
}

impl AccelStats {
    #[inline]
    pub fn accumulate(&mut self, other: Self) {
        self.hw_fills += other.hw_fills;
        self.hw_blits += other.hw_blits;
        self.hw_alpha_blends += other.hw_alpha_blends;
        self.cpu_fallbacks += other.cpu_fallbacks;
    }
}

/// Hardware 2D graphics accelerator interface (STM32 Chrom-ART `DMA2D`, NXP `PXP`, ESP32-P4 `PPA`).
///
/// Each method returns `true` if the hardware engine completed the operation, or `false` to
/// transparently fall back to the CPU implementation on [`StripBuffer`].
pub trait HwAccel2d<P: Pixel> {
    /// Fills `local_rect` (in buffer-local coordinates `[0..stride) × [0..rows)`) with `color`.
    fn hw_fill_rect(
        &mut self,
        dst: &mut [P],
        stride: usize,
        local_rect: IRect,
        color: Color,
    ) -> bool;

    /// Copies `src_rect` from `src` (`src_stride`) to `dst_pos` in `dst` (`dst_stride`).
    fn hw_copy_blit(
        &mut self,
        _dst: &mut [P],
        _dst_stride: usize,
        _dst_pos: (i32, i32),
        _src: &[P],
        _src_stride: usize,
        _src_rect: IRect,
    ) -> bool {
        false
    }

    /// Blends a `4-bpp` (`CM_A4`) or `8-bpp` (`CM_A8`) alpha mask of `fg` onto `dst`.
    ///
    /// `clip_local` is the buffer-local clip rectangle; `local_pos` is the mask's top-left corner
    /// relative to the strip buffer origin `(strip.x0, strip.y0)`.
    #[allow(clippy::too_many_arguments)]
    fn hw_blend_alpha_mask(
        &mut self,
        _dst: &mut [P],
        _dst_stride: usize,
        _clip_local: IRect,
        _local_pos: (i32, i32),
        _width: usize,
        _height: usize,
        _bpp: u8,
        _packed: &[u8],
        _fg: Color,
    ) -> bool {
        false
    }
}

/// Strip canvas backed by a caller-owned `&mut [P]` slice AND a hardware 2D accelerator `A`.
pub struct AcceleratedStripBuffer<'a, P: Pixel, A: HwAccel2d<P>> {
    strip: StripBuffer<'a, P>,
    accel: &'a mut A,
    stats: AccelStats,
}

impl<'a, P: Pixel, A: HwAccel2d<P>> AcceleratedStripBuffer<'a, P, A> {
    /// Binds `rect` to `buf` with hardware 2D accelerator `accel`.
    pub fn new(rect: IRect, buf: &'a mut [P], accel: &'a mut A) -> Option<Self> {
        let strip = StripBuffer::new(rect, buf)?;
        Some(Self {
            strip,
            accel,
            stats: AccelStats::default(),
        })
    }

    #[inline]
    pub fn rect(&self) -> IRect {
        self.strip.rect()
    }

    #[inline]
    pub fn pixels(&self) -> &[P] {
        self.strip.pixels()
    }

    #[inline]
    pub const fn stats(&self) -> AccelStats {
        self.stats
    }

    /// Blits a source sprite/tile (`src`, `src_stride`) onto `dst_screen_pos`, using `DMA2D M2M`
    /// when accepted by [`HwAccel2d::hw_copy_blit`] and CPU fallback otherwise.
    pub fn blit_pixels(&mut self, dst_screen_pos: (i32, i32), src: &[P], src_w: i32, src_h: i32) {
        let dst_rect = IRect::new(dst_screen_pos.0, dst_screen_pos.1, src_w, src_h);
        let strip_r = self.strip.rect();
        let clipped = dst_rect.intersect(strip_r);
        if clipped.is_empty() {
            return;
        }
        let src_sub = IRect::new(
            clipped.x0 - dst_screen_pos.0,
            clipped.y0 - dst_screen_pos.1,
            clipped.width(),
            clipped.height(),
        );
        let local_dst = (clipped.x0 - strip_r.x0, clipped.y0 - strip_r.y0);
        let dst_stride = strip_r.width() as usize;
        if self.accel.hw_copy_blit(
            self.strip.pixels_mut(),
            dst_stride,
            local_dst,
            src,
            src_w as usize,
            src_sub,
        ) {
            self.stats.hw_blits += 1;
        } else {
            self.stats.cpu_fallbacks += 1;
            let dst_slice = self.strip.pixels_mut();
            for row in 0..(clipped.height() as usize) {
                let s_off = (src_sub.y0 as usize + row) * (src_w as usize) + (src_sub.x0 as usize);
                let d_off = (local_dst.1 as usize + row) * dst_stride + (local_dst.0 as usize);
                let w = clipped.width() as usize;
                dst_slice[d_off..d_off + w].copy_from_slice(&src[s_off..s_off + w]);
            }
        }
    }
}

impl<P: Pixel, A: HwAccel2d<P>> Canvas for AcceleratedStripBuffer<'_, P, A> {
    #[inline]
    fn clip_rect(&self) -> IRect {
        self.strip.clip_rect()
    }

    fn clear(&mut self, color: Color) {
        let r = self.strip.rect();
        let local = IRect::new(0, 0, r.width(), r.height());
        let stride = r.width() as usize;
        if self
            .accel
            .hw_fill_rect(self.strip.pixels_mut(), stride, local, color)
        {
            self.stats.hw_fills += 1;
        } else {
            self.stats.cpu_fallbacks += 1;
            self.strip.clear(color);
        }
    }

    #[inline]
    fn set_pixel(&mut self, x: i32, y: i32, color: Color) {
        self.strip.set_pixel(x, y, color);
    }

    #[inline]
    fn blend_pixel(&mut self, x: i32, y: i32, fg: Color, alpha: u8) {
        self.strip.blend_pixel(x, y, fg, alpha);
    }

    fn fill_rect(&mut self, rect: IRect, color: Color) {
        let sr = self.strip.rect();
        let clipped = rect.intersect(sr);
        if clipped.is_empty() {
            return;
        }
        let local = IRect::new(
            clipped.x0 - sr.x0,
            clipped.y0 - sr.y0,
            clipped.width(),
            clipped.height(),
        );
        let stride = sr.width() as usize;
        if self
            .accel
            .hw_fill_rect(self.strip.pixels_mut(), stride, local, color)
        {
            self.stats.hw_fills += 1;
        } else {
            self.stats.cpu_fallbacks += 1;
            self.strip.fill_rect(clipped, color);
        }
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
        if width == 0 || height == 0 {
            return;
        }
        let sr = self.strip.rect();
        let target = IRect::new(pos.0, pos.1, width as i32, height as i32).intersect(sr);
        if target.is_empty() {
            return;
        }
        let clip_local = IRect::new(0, 0, sr.width(), sr.height());
        let local_pos = (pos.0 - sr.x0, pos.1 - sr.y0);
        let stride = sr.width() as usize;

        if (bpp == 4 || bpp == 8)
            && self.accel.hw_blend_alpha_mask(
                self.strip.pixels_mut(),
                stride,
                clip_local,
                local_pos,
                width,
                height,
                bpp,
                packed,
                fg,
            )
        {
            self.stats.hw_alpha_blends += 1;
        } else {
            self.stats.cpu_fallbacks += 1;
            self.strip
                .blend_alpha_mask(pos, width, height, bpp, packed, fg);
        }
    }
}

/// Reference Chrom-ART `DMA2D` / `PXP` blitter engine supporting `R2M` fill, `M2M` blit, and
/// `CM_A4` (`4-bpp`) / `CM_A8` (`8-bpp`) anti-aliased CJK glyph blending.
///
/// Useful for QEMU bare-metal verification, desktop profiling, and as a register-level template
/// for STM32H7 `DMA2D` (`0x5200_1000`) / ESP32-P4 `PPA`.
#[derive(Debug, Default, Clone, Copy)]
pub struct ChromArt2dSim {
    pub min_hw_area: i32,
}

impl ChromArt2dSim {
    /// Offloads fills/blits with area `>= min_hw_area` pixels (matching real DMA2D setup threshold).
    #[inline]
    pub const fn new(min_hw_area: i32) -> Self {
        Self { min_hw_area }
    }
}

impl<P: Pixel> HwAccel2d<P> for ChromArt2dSim {
    fn hw_fill_rect(
        &mut self,
        dst: &mut [P],
        stride: usize,
        local_rect: IRect,
        color: Color,
    ) -> bool {
        if local_rect.width() * local_rect.height() < self.min_hw_area {
            return false;
        }
        let px = P::from_color(color);
        let x0 = local_rect.x0 as usize;
        let x1 = local_rect.x1 as usize;
        for y in (local_rect.y0 as usize)..(local_rect.y1 as usize) {
            let off = y * stride;
            dst[off + x0..off + x1].fill(px);
        }
        true
    }

    fn hw_copy_blit(
        &mut self,
        dst: &mut [P],
        dst_stride: usize,
        dst_pos: (i32, i32),
        src: &[P],
        src_stride: usize,
        src_rect: IRect,
    ) -> bool {
        if src_rect.is_empty() {
            return false;
        }
        let w = src_rect.width() as usize;
        for r in 0..(src_rect.height() as usize) {
            let s_off = (src_rect.y0 as usize + r) * src_stride + (src_rect.x0 as usize);
            let d_off = (dst_pos.1 as usize + r) * dst_stride + (dst_pos.0 as usize);
            dst[d_off..d_off + w].copy_from_slice(&src[s_off..s_off + w]);
        }
        true
    }

    fn hw_blend_alpha_mask(
        &mut self,
        dst: &mut [P],
        dst_stride: usize,
        clip_local: IRect,
        local_pos: (i32, i32),
        width: usize,
        height: usize,
        bpp: u8,
        packed: &[u8],
        fg: Color,
    ) -> bool {
        if bpp != 4 && bpp != 8 {
            return false;
        }
        let mask_rect = IRect::new(local_pos.0, local_pos.1, width as i32, height as i32);
        let vis = mask_rect.intersect(clip_local);
        if vis.is_empty() {
            return true;
        }
        for ly in vis.y0..vis.y1 {
            let m_row = (ly - local_pos.1) as usize;
            let d_row_off = (ly as usize) * dst_stride;
            for lx in vis.x0..vis.x1 {
                let m_col = (lx - local_pos.0) as usize;
                let a = unpack_alpha_sample(packed, m_row * width + m_col, bpp);
                if a == 255 {
                    dst[d_row_off + lx as usize] = P::from_color(fg);
                } else if a > 0 {
                    let bg = dst[d_row_off + lx as usize].to_color();
                    dst[d_row_off + lx as usize] = P::from_color(Color::blend_over(bg, fg, a));
                }
            }
        }
        true
    }
}

/// Non-blocking DMA display sink for ping-pong double-buffered strip streaming (SPI DMA / QSPI / LCD_CAM).
///
/// Safety / Lifetime contract enforced by [`render_strips_dma_ping_pong`]:
/// The slice passed to [`Self::start_dma`] remains untouched and pinned at its stack address until
/// [`Self::wait_dma_idle`] returns `Ok(())`.
pub trait AsyncDisplaySink<P: Pixel> {
    type Error;

    /// Sets the display controller's address window to `rect` and starts an asynchronous DMA
    /// transfer from `pixels` (`rect.width() * rect.height()` elements), returning immediately
    /// while DMA shifts bytes out in the background.
    fn start_dma(&mut self, rect: IRect, pixels: &[P]) -> Result<(), Self::Error>;

    /// Waits until the previously started DMA transfer completes and releases the SPI/LCD bus.
    fn wait_dma_idle(&mut self) -> Result<(), Self::Error>;
}

/// Extended frame statistics returned by [`render_strips_dma_ping_pong`] and [`render_strips_accelerated_dma`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct DmaFrameStats {
    /// Base flush count, pixel count, and byte count.
    pub frame: FrameStats,
    /// Number of strips rendered by the CPU *concurrently* while the previous strip was still
    /// transmitting over DMA (`flushes - 1` whenever `flushes >= 2`).
    pub dma_overlapped_strips: u32,
    /// 2D hardware blitter offload counters.
    pub accel: AccelStats,
}

/// Ping-pong double-strip DMA renderer (`buf_a` + `buf_b`):
///
/// 1. Renders strip `0` into `buf_a` and kicks off `sink.start_dma(strip_0, buf_a)`.
/// 2. **While DMA transmits `buf_a` in parallel**, renders strip `1` into `buf_b`, then awaits
///    `sink.wait_dma_idle()` and immediately kicks off `sink.start_dma(strip_1, buf_b)`.
/// 3. Alternates `buf_a` and `buf_b` across all dirty strips and awaits `wait_dma_idle()` once at the end.
pub fn render_strips_dma_ping_pong<const N: usize, P, S, F>(
    damage: &DamageList<N>,
    clear_color: Color,
    buf_a: &mut [P],
    buf_b: &mut [P],
    sink: &mut S,
    mut draw: F,
) -> Result<DmaFrameStats, S::Error>
where
    P: Pixel,
    S: AsyncDisplaySink<P>,
    F: FnMut(&mut StripBuffer<'_, P>),
{
    let mut out = DmaFrameStats::default();
    let pixel_bytes = core::mem::size_of::<P>() as u32;
    let budget = buf_a.len().min(buf_b.len());
    if budget == 0 {
        return Ok(out);
    }

    let mut use_b = false;
    let mut dma_in_flight = false;

    for &dirty in damage.as_slice() {
        for strip in StripIter::by_pixel_budget(dirty, budget) {
            let count = (strip.width() as usize) * (strip.height() as usize);
            // Render into the inactive ping-pong buffer WHILE the other buffer is in DMA flight!
            if use_b {
                if let Some(mut canvas) = StripBuffer::new(strip, &mut buf_b[..count]) {
                    canvas.clear(clear_color);
                    draw(&mut canvas);
                }
                if dma_in_flight {
                    out.dma_overlapped_strips += 1;
                    sink.wait_dma_idle()?;
                }
                sink.start_dma(strip, &buf_b[..count])?;
            } else {
                if let Some(mut canvas) = StripBuffer::new(strip, &mut buf_a[..count]) {
                    canvas.clear(clear_color);
                    draw(&mut canvas);
                }
                if dma_in_flight {
                    out.dma_overlapped_strips += 1;
                    sink.wait_dma_idle()?;
                }
                sink.start_dma(strip, &buf_a[..count])?;
            }

            dma_in_flight = true;
            use_b = !use_b;
            out.frame.flushes += 1;
            out.frame.pixels += count as u32;
            out.frame.bytes += (count as u32) * pixel_bytes;
        }
    }

    if dma_in_flight {
        sink.wait_dma_idle()?;
    }

    Ok(out)
}

/// Combined **Hardware 2D Blitter (`DMA2D`/`PXP`/`PPA`) + Ping-Pong SPI/LCD DMA** pipeline!
///
/// Uses `accel` (`HwAccel2d`) to accelerate `fill_rect`, `blit_pixels`, and `4/8-bpp` anti-aliased
/// CJK glyph blending into `buf_a`/`buf_b` while overlapping SPI/LCD DMA transfers via `sink`.
pub fn render_strips_accelerated_dma<const N: usize, P, A, S, F>(
    damage: &DamageList<N>,
    clear_color: Color,
    buf_a: &mut [P],
    buf_b: &mut [P],
    accel: &mut A,
    sink: &mut S,
    mut draw: F,
) -> Result<DmaFrameStats, S::Error>
where
    P: Pixel,
    A: HwAccel2d<P>,
    S: AsyncDisplaySink<P>,
    F: FnMut(&mut AcceleratedStripBuffer<'_, P, A>),
{
    let mut out = DmaFrameStats::default();
    let pixel_bytes = core::mem::size_of::<P>() as u32;
    let budget = buf_a.len().min(buf_b.len());
    if budget == 0 {
        return Ok(out);
    }

    let mut use_b = false;
    let mut dma_in_flight = false;

    for &dirty in damage.as_slice() {
        for strip in StripIter::by_pixel_budget(dirty, budget) {
            let count = (strip.width() as usize) * (strip.height() as usize);
            if use_b {
                if let Some(mut canvas) =
                    AcceleratedStripBuffer::new(strip, &mut buf_b[..count], accel)
                {
                    canvas.clear(clear_color);
                    draw(&mut canvas);
                    out.accel.accumulate(canvas.stats());
                }
                if dma_in_flight {
                    out.dma_overlapped_strips += 1;
                    sink.wait_dma_idle()?;
                }
                sink.start_dma(strip, &buf_b[..count])?;
            } else {
                if let Some(mut canvas) =
                    AcceleratedStripBuffer::new(strip, &mut buf_a[..count], accel)
                {
                    canvas.clear(clear_color);
                    draw(&mut canvas);
                    out.accel.accumulate(canvas.stats());
                }
                if dma_in_flight {
                    out.dma_overlapped_strips += 1;
                    sink.wait_dma_idle()?;
                }
                sink.start_dma(strip, &buf_a[..count])?;
            }

            dma_in_flight = true;
            use_b = !use_b;
            out.frame.flushes += 1;
            out.frame.pixels += count as u32;
            out.frame.bytes += (count as u32) * pixel_bytes;
        }
    }

    if dma_in_flight {
        sink.wait_dma_idle()?;
    }

    Ok(out)
}
