//! Static-dispatch rendering backend tiering (`Profile A` vs `Profile B`).
//!
//! Enables identical upper-level UI view code (`Canvas` / `Ui`) to target either:
//! - **Profile A (`RenderTier::LowRamSoftware`)**: low-RAM software strip/page rendering via
//!   [`LowRamStripBackend`] ([`StripBuffer`] + [`DisplaySink`]) or [`LowRamMonoPageBackend`]
//!   ([`MonoPageBuffer`] + [`MonoPageSink`]).
//! - **Profile B (`RenderTier::AccelDmaPsram`)**: Hardware 2D blitter + PSRAM + ping-pong async
//!   DMA via [`AccelDmaBackend`] ([`AcceleratedStripBuffer`] + [`HwAccel2d`] + [`AsyncDisplaySink`]).
//!
//! All backend dispatch is monomorphized at compile time through [`RenderBackend`] with zero
//! heap allocation (`#![no_std]`) and no runtime vtable overhead.

use crate::accel::{
    AccelStats, AcceleratedStripBuffer, AsyncDisplaySink, HwAccel2d, render_strips_accelerated_dma,
};
use crate::damage::DamageList;
use crate::pixel::{Color, Mono1, Pixel};
use crate::render::{DisplaySink, FrameStats, MonoPageSink, render_mono_pages, render_strips};
use crate::surface::{Canvas, MonoPageBuffer, StripBuffer};

/// Rendering backend capability tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum RenderTier {
    /// Profile A: low-RAM software strip or monochrome page rendering with `DamageList`.
    LowRamSoftware,
    /// Profile B: 2.5D hardware blitter (`HwAccel2d`) + PSRAM + ping-pong `AsyncDisplaySink` DMA.
    AccelDmaPsram,
}

/// Static buffer budget validation error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BudgetError {
    /// Caller supplied a zero-length strip or page buffer.
    ZeroBuffer,
    /// Buffer footprint exceeds the declared internal SRAM budget.
    ExceedsSramBudget { required: usize, limit: usize },
    /// Buffer footprint exceeds the combined SRAM + PSRAM budget.
    ExceedsTotalBudget { required: usize, limit: usize },
    /// Backend constructor received an incompatible [`RenderProfile`].
    InvalidProfile,
}

/// Compile-time and runtime capability descriptor for a target board's rendering tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct RenderProfile {
    /// Selected rendering tier (Profile A or Profile B).
    pub tier: RenderTier,
    /// Maximum internal SRAM bytes allocated for strip/page buffers.
    pub max_sram_bytes: usize,
    /// Available PSRAM bytes (`0` for Profile A).
    pub psram_bytes: usize,
    /// Whether a 2D hardware blitter (`HwAccel2d`) is enabled.
    pub has_hw_2d: bool,
    /// Whether asynchronous ping-pong DMA (`AsyncDisplaySink`) is enabled.
    pub has_async_dma: bool,
}

impl RenderProfile {
    /// Creates a **Profile A** (low-RAM software strip/page) capability descriptor.
    #[inline]
    pub const fn low_ram(max_sram_bytes: usize) -> Self {
        Self {
            tier: RenderTier::LowRamSoftware,
            max_sram_bytes,
            psram_bytes: 0,
            has_hw_2d: false,
            has_async_dma: false,
        }
    }

    /// Creates a **Profile B** (2.5D GPU + PSRAM + async DMA) capability descriptor.
    #[inline]
    pub const fn accel_psram(max_sram_bytes: usize, psram_bytes: usize) -> Self {
        Self {
            tier: RenderTier::AccelDmaPsram,
            max_sram_bytes,
            psram_bytes,
            has_hw_2d: true,
            has_async_dma: true,
        }
    }

    /// Returns the total buffer memory budget (`max_sram_bytes + psram_bytes`).
    #[inline]
    pub const fn total_budget_bytes(&self) -> usize {
        self.max_sram_bytes.saturating_add(self.psram_bytes)
    }

    /// Validates a single pixel strip buffer (`strip_len` elements of `P`) against `max_sram_bytes`.
    #[inline]
    pub const fn validate_single_strip<P: Pixel>(&self, strip_len: usize) -> Result<usize, BudgetError> {
        if strip_len == 0 {
            return Err(BudgetError::ZeroBuffer);
        }
        let required = strip_len.saturating_mul(core::mem::size_of::<P>());
        if required > self.max_sram_bytes {
            return Err(BudgetError::ExceedsSramBudget {
                required,
                limit: self.max_sram_bytes,
            });
        }
        Ok(required)
    }

    /// Validates a ping-pong double-strip buffer pair (`buf_a_len + buf_b_len` elements of `P`).
    ///
    /// When `psram_bytes == 0`, both buffers must fit within `max_sram_bytes`. When `psram_bytes > 0`,
    /// the pair must fit within `max_sram_bytes + psram_bytes`.
    #[inline]
    pub const fn validate_ping_pong_strips<P: Pixel>(
        &self,
        buf_a_len: usize,
        buf_b_len: usize,
    ) -> Result<usize, BudgetError> {
        if buf_a_len == 0 || buf_b_len == 0 {
            return Err(BudgetError::ZeroBuffer);
        }
        let required = buf_a_len
            .saturating_add(buf_b_len)
            .saturating_mul(core::mem::size_of::<P>());
        if self.psram_bytes == 0 {
            if required > self.max_sram_bytes {
                return Err(BudgetError::ExceedsSramBudget {
                    required,
                    limit: self.max_sram_bytes,
                });
            }
        } else {
            let limit = self.total_budget_bytes();
            if required > limit {
                return Err(BudgetError::ExceedsTotalBudget { required, limit });
            }
        }
        Ok(required)
    }

    /// Validates a monochrome 8-row vertical page buffer (`page_buf_len` bytes) against `max_sram_bytes`.
    #[inline]
    pub const fn validate_mono_page(&self, page_buf_len: usize) -> Result<usize, BudgetError> {
        if page_buf_len == 0 {
            return Err(BudgetError::ZeroBuffer);
        }
        if page_buf_len > self.max_sram_bytes {
            return Err(BudgetError::ExceedsSramBudget {
                required: page_buf_len,
                limit: self.max_sram_bytes,
            });
        }
        Ok(page_buf_len)
    }

    /// Compile-time assertion that a single strip buffer fits within `max_sram_bytes`.
    #[inline]
    pub const fn assert_single_strip_budget<P: Pixel>(&self, strip_len: usize) {
        assert!(
            self.validate_single_strip::<P>(strip_len).is_ok(),
            "single strip buffer exceeds RenderProfile SRAM budget"
        );
    }

    /// Compile-time assertion that ping-pong strip buffers fit within the profile budget.
    #[inline]
    pub const fn assert_ping_pong_budget<P: Pixel>(&self, buf_a_len: usize, buf_b_len: usize) {
        assert!(
            self.validate_ping_pong_strips::<P>(buf_a_len, buf_b_len)
                .is_ok(),
            "ping-pong strip buffers exceed RenderProfile memory budget"
        );
    }

    /// Compile-time assertion that a monochrome page buffer fits within `max_sram_bytes`.
    #[inline]
    pub const fn assert_mono_page_budget(&self, page_buf_len: usize) {
        assert!(
            self.validate_mono_page(page_buf_len).is_ok(),
            "mono page buffer exceeds RenderProfile SRAM budget"
        );
    }
}

/// Unified frame statistics returned by any [`RenderBackend`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct TierFrameStats {
    /// Tier that executed this frame.
    pub tier: RenderTier,
    /// Base flush, pixel, and byte counts.
    pub frame: FrameStats,
    /// Number of strips overlapped concurrently with DMA (`0` on Profile A).
    pub dma_overlapped_strips: u32,
    /// Hardware 2D blitter offload counters (all zero on Profile A).
    pub accel: AccelStats,
    /// Number of dirty rectangles processed from [`DamageList`].
    pub damage_rects: usize,
    /// Static buffer bytes bound to this backend.
    pub buffer_bytes_used: usize,
}

/// Static-dispatch rendering backend trait.
///
/// Both `Profile A` (low-RAM software strip/page) and `Profile B` (2.5D GPU + PSRAM + async DMA)
/// implement this trait so upper-level UI views run unmodified via monomorphized generic code.
pub trait RenderBackend<P: Pixel + 'static> {
    type Error;
    type Canvas<'a>: Canvas;

    /// Returns the static capability descriptor for this backend.
    fn profile(&self) -> RenderProfile;

    /// Renders all dirty regions in `damage` and flushes them to the underlying display sink.
    fn render_damage<const N: usize, F>(
        &mut self,
        damage: &DamageList<N>,
        clear_color: Color,
        draw: F,
    ) -> Result<TierFrameStats, Self::Error>
    where
        F: FnMut(&mut Self::Canvas<'_>);
}

/// **Profile A** backend: low-RAM software strip rendering into a single caller-owned [`StripBuffer`].
pub struct LowRamStripBackend<'a, P: Pixel, S: DisplaySink<P>> {
    profile: RenderProfile,
    strip_buf: &'a mut [P],
    sink: &'a mut S,
    buffer_bytes_used: usize,
}

impl<'a, P: Pixel, S: DisplaySink<P>> LowRamStripBackend<'a, P, S> {
    /// Binds `strip_buf` and `sink` after validating `strip_buf` against `profile.max_sram_bytes`.
    pub fn new(
        profile: RenderProfile,
        strip_buf: &'a mut [P],
        sink: &'a mut S,
    ) -> Result<Self, BudgetError> {
        if profile.tier != RenderTier::LowRamSoftware {
            return Err(BudgetError::InvalidProfile);
        }
        let buffer_bytes_used = profile.validate_single_strip::<P>(strip_buf.len())?;
        Ok(Self {
            profile,
            strip_buf,
            sink,
            buffer_bytes_used,
        })
    }

    /// Convenience constructor with an explicit `max_sram_bytes` budget.
    pub fn with_budget(
        max_sram_bytes: usize,
        strip_buf: &'a mut [P],
        sink: &'a mut S,
    ) -> Result<Self, BudgetError> {
        Self::new(RenderProfile::low_ram(max_sram_bytes), strip_buf, sink)
    }

    /// Returns a shared reference to the underlying display sink.
    #[inline]
    pub fn sink(&self) -> &S {
        self.sink
    }
}

impl<P: Pixel + 'static, S: DisplaySink<P>> RenderBackend<P> for LowRamStripBackend<'_, P, S> {
    type Error = S::Error;
    type Canvas<'a> = StripBuffer<'a, P>;

    #[inline]
    fn profile(&self) -> RenderProfile {
        self.profile
    }

    fn render_damage<const N: usize, F>(
        &mut self,
        damage: &DamageList<N>,
        clear_color: Color,
        draw: F,
    ) -> Result<TierFrameStats, Self::Error>
    where
        F: FnMut(&mut Self::Canvas<'_>),
    {
        let frame = render_strips(damage, clear_color, self.strip_buf, self.sink, draw)?;
        Ok(TierFrameStats {
            tier: self.profile.tier,
            frame,
            dma_overlapped_strips: 0,
            accel: AccelStats::default(),
            damage_rects: damage.len(),
            buffer_bytes_used: self.buffer_bytes_used,
        })
    }
}

/// **Profile A** backend: ultra-low-RAM 1-bit monochrome vertical-page rendering via [`MonoPageBuffer`].
pub struct LowRamMonoPageBackend<'a, S: MonoPageSink> {
    profile: RenderProfile,
    screen_height: i32,
    page_buf: &'a mut [u8],
    sink: &'a mut S,
    buffer_bytes_used: usize,
}

impl<'a, S: MonoPageSink> LowRamMonoPageBackend<'a, S> {
    /// Binds `page_buf` and `sink` after validating `page_buf` against `profile.max_sram_bytes`.
    pub fn new(
        profile: RenderProfile,
        screen_height: i32,
        page_buf: &'a mut [u8],
        sink: &'a mut S,
    ) -> Result<Self, BudgetError> {
        if profile.tier != RenderTier::LowRamSoftware {
            return Err(BudgetError::InvalidProfile);
        }
        let buffer_bytes_used = profile.validate_mono_page(page_buf.len())?;
        Ok(Self {
            profile,
            screen_height,
            page_buf,
            sink,
            buffer_bytes_used,
        })
    }

    /// Returns a shared reference to the underlying monochrome page sink.
    #[inline]
    pub fn sink(&self) -> &S {
        self.sink
    }
}

impl<S: MonoPageSink> RenderBackend<Mono1> for LowRamMonoPageBackend<'_, S> {
    type Error = S::Error;
    type Canvas<'a> = MonoPageBuffer<'a>;

    #[inline]
    fn profile(&self) -> RenderProfile {
        self.profile
    }

    fn render_damage<const N: usize, F>(
        &mut self,
        damage: &DamageList<N>,
        clear_color: Color,
        draw: F,
    ) -> Result<TierFrameStats, Self::Error>
    where
        F: FnMut(&mut Self::Canvas<'_>),
    {
        let frame = render_mono_pages(
            damage,
            self.screen_height,
            clear_color,
            self.page_buf,
            self.sink,
            draw,
        )?;
        Ok(TierFrameStats {
            tier: self.profile.tier,
            frame,
            dma_overlapped_strips: 0,
            accel: AccelStats::default(),
            damage_rects: damage.len(),
            buffer_bytes_used: self.buffer_bytes_used,
        })
    }
}

/// **Profile B** backend: 2.5D hardware blitter ([`HwAccel2d`]) + PSRAM + ping-pong [`AsyncDisplaySink`] DMA.
pub struct AccelDmaBackend<'a, P: Pixel, A: HwAccel2d<P>, S: AsyncDisplaySink<P>> {
    profile: RenderProfile,
    buf_a: &'a mut [P],
    buf_b: &'a mut [P],
    accel: &'a mut A,
    sink: &'a mut S,
    buffer_bytes_used: usize,
}

impl<'a, P: Pixel, A: HwAccel2d<P>, S: AsyncDisplaySink<P>> AccelDmaBackend<'a, P, A, S> {
    /// Binds ping-pong buffers `buf_a` / `buf_b`, 2D accelerator `accel`, and async DMA `sink`
    /// after validating the static buffer budget against `profile`.
    pub fn new(
        profile: RenderProfile,
        buf_a: &'a mut [P],
        buf_b: &'a mut [P],
        accel: &'a mut A,
        sink: &'a mut S,
    ) -> Result<Self, BudgetError> {
        if profile.tier != RenderTier::AccelDmaPsram || !profile.has_hw_2d || !profile.has_async_dma
        {
            return Err(BudgetError::InvalidProfile);
        }
        let buffer_bytes_used =
            profile.validate_ping_pong_strips::<P>(buf_a.len(), buf_b.len())?;
        Ok(Self {
            profile,
            buf_a,
            buf_b,
            accel,
            sink,
            buffer_bytes_used,
        })
    }

    /// Returns a shared reference to the underlying async DMA sink.
    #[inline]
    pub fn sink(&self) -> &S {
        self.sink
    }
}

impl<P: Pixel + 'static, A: HwAccel2d<P> + 'static, S: AsyncDisplaySink<P>> RenderBackend<P>
    for AccelDmaBackend<'_, P, A, S>
{
    type Error = S::Error;
    type Canvas<'a> = AcceleratedStripBuffer<'a, P, A>;

    #[inline]
    fn profile(&self) -> RenderProfile {
        self.profile
    }

    fn render_damage<const N: usize, F>(
        &mut self,
        damage: &DamageList<N>,
        clear_color: Color,
        draw: F,
    ) -> Result<TierFrameStats, Self::Error>
    where
        F: FnMut(&mut Self::Canvas<'_>),
    {
        let dma = render_strips_accelerated_dma(
            damage,
            clear_color,
            self.buf_a,
            self.buf_b,
            self.accel,
            self.sink,
            draw,
        )?;
        Ok(TierFrameStats {
            tier: self.profile.tier,
            frame: dma.frame,
            dma_overlapped_strips: dma.dma_overlapped_strips,
            accel: dma.accel,
            damage_rects: damage.len(),
            buffer_bytes_used: self.buffer_bytes_used,
        })
    }
}
