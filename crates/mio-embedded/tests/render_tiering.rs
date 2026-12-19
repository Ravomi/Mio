use mio_embedded::{
    AccelDmaBackend, AsyncDisplaySink, BudgetError, Canvas, ChromArt2dSim, Color, DamageList,
    DisplaySink, FONT_CJK_15_4BPP, IRect, Input, LowRamMonoPageBackend, LowRamStripBackend, Mono1,
    MonoPageSink, RenderBackend, RenderProfile, RenderTier, Rgb565, Theme, TierFrameStats, Ui,
};

// Compile-time static budget assertions (verified at compile time via `const`).
const PROFILE_A_CONST: RenderProfile = RenderProfile::low_ram(4 * 1024);
const PROFILE_B_CONST: RenderProfile = RenderProfile::accel_psram(16 * 1024, 2 * 1024 * 1024);
const _: () = {
    PROFILE_A_CONST.assert_single_strip_budget::<Rgb565>(240 * 8);
    PROFILE_A_CONST.assert_mono_page_budget(128);
    PROFILE_B_CONST.assert_ping_pong_budget::<Rgb565>(240 * 16, 240 * 16);
};

struct RecordingSink<const W: usize, const H: usize> {
    fb: Vec<Rgb565>,
    in_flight: Option<(IRect, Vec<Rgb565>)>,
}

impl<const W: usize, const H: usize> RecordingSink<W, H> {
    fn new() -> Self {
        Self {
            fb: vec![Rgb565::BLACK; W * H],
            in_flight: None,
        }
    }
}

impl<const W: usize, const H: usize> DisplaySink<Rgb565> for RecordingSink<W, H> {
    type Error = ();

    fn flush(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), ()> {
        let rw = rect.width() as usize;
        for row in 0..(rect.height() as usize) {
            let dst_off = (rect.y0 as usize + row) * W + rect.x0 as usize;
            let src_off = row * rw;
            self.fb[dst_off..dst_off + rw].copy_from_slice(&pixels[src_off..src_off + rw]);
        }
        Ok(())
    }
}

impl<const W: usize, const H: usize> AsyncDisplaySink<Rgb565> for RecordingSink<W, H> {
    type Error = ();

    fn start_dma(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), ()> {
        assert!(self.in_flight.is_none(), "overlapping DMA start");
        self.in_flight = Some((rect, pixels.to_vec()));
        Ok(())
    }

    fn wait_dma_idle(&mut self) -> Result<(), ()> {
        if let Some((rect, data)) = self.in_flight.take() {
            self.flush(rect, &data)?;
        }
        Ok(())
    }
}

struct RecordingMonoSink {
    pages_flushed: u32,
    bytes_flushed: u32,
}

impl RecordingMonoSink {
    fn new() -> Self {
        Self {
            pages_flushed: 0,
            bytes_flushed: 0,
        }
    }
}

impl MonoPageSink for RecordingMonoSink {
    type Error = ();

    fn flush_page(&mut self, _page: u8, _x0: i32, bytes: &[u8]) -> Result<(), ()> {
        self.pages_flushed += 1;
        self.bytes_flushed += bytes.len() as u32;
        Ok(())
    }
}

fn render_shared_view<B: RenderBackend<Rgb565>>(
    backend: &mut B,
    screen: IRect,
    damage: &DamageList<4>,
    progress: f32,
) -> Result<TierFrameStats, B::Error> {
    backend.render_damage(damage, Theme::DARK.bg, |canvas| {
        canvas.fill_rect(IRect::new(8, 8, 96, 20), Theme::DARK.accent);
        canvas.draw_bar(
            IRect::new(8, 36, 120, 10),
            (120.0 * progress) as u32,
            Theme::DARK.accent,
            Theme::DARK.surface,
        );
        let mut ui = Ui::new(canvas, screen, Theme::DARK, Input::default())
            .with_font(&FONT_CJK_15_4BPP);
        ui.heading("嵌入式动画");
        ui.progress(120, 12, (progress * 100.0) as u8);
    })
}

#[test]
fn profile_budget_validation_enforces_sram_and_psram_limits() {
    let profile_a = RenderProfile::low_ram(1024);
    assert_eq!(
        profile_a.validate_single_strip::<Rgb565>(0),
        Err(BudgetError::ZeroBuffer)
    );
    assert_eq!(profile_a.validate_single_strip::<Rgb565>(512), Ok(1024));
    assert_eq!(
        profile_a.validate_single_strip::<Rgb565>(513),
        Err(BudgetError::ExceedsSramBudget {
            required: 1026,
            limit: 1024,
        })
    );
    assert_eq!(
        profile_a.validate_mono_page(0),
        Err(BudgetError::ZeroBuffer)
    );
    assert_eq!(profile_a.validate_mono_page(128), Ok(128));
    assert_eq!(
        profile_a.validate_mono_page(1025),
        Err(BudgetError::ExceedsSramBudget {
            required: 1025,
            limit: 1024,
        })
    );

    let profile_b = RenderProfile::accel_psram(2048, 4096);
    assert_eq!(profile_b.total_budget_bytes(), 6144);
    assert_eq!(
        profile_b.validate_ping_pong_strips::<Rgb565>(1536, 1536),
        Ok(6144)
    );
    assert_eq!(
        profile_b.validate_ping_pong_strips::<Rgb565>(1537, 1536),
        Err(BudgetError::ExceedsTotalBudget {
            required: 6146,
            limit: 6144,
        })
    );
    assert_eq!(
        profile_b.validate_ping_pong_strips::<Rgb565>(0, 64),
        Err(BudgetError::ZeroBuffer)
    );

    let mut strip = [Rgb565::BLACK; 64];
    let mut sink = RecordingSink::<64, 64>::new();
    assert!(matches!(
        LowRamStripBackend::new(profile_b, &mut strip, &mut sink),
        Err(BudgetError::InvalidProfile)
    ));

    let mut buf_a = [Rgb565::BLACK; 64];
    let mut buf_b = [Rgb565::BLACK; 64];
    let mut accel = ChromArt2dSim::new(16);
    assert!(matches!(
        AccelDmaBackend::new(profile_a, &mut buf_a, &mut buf_b, &mut accel, &mut sink),
        Err(BudgetError::InvalidProfile)
    ));
}

#[test]
fn profile_a_and_profile_b_produce_identical_pixels_and_damage_stats() {
    const W: usize = 240;
    const H: usize = 120;
    let screen = IRect::new(0, 0, W as i32, H as i32);

    let mut full_damage = DamageList::<4>::with_bounds(screen);
    full_damage.push(screen);

    // Profile A: 240x8 RGB565 strip = 3840 bytes (fits in 4 KiB SRAM budget).
    let mut strip_a = [Rgb565::BLACK; W * 8];
    let mut sink_a = RecordingSink::<W, H>::new();
    let mut backend_a =
        LowRamStripBackend::with_budget(4096, &mut strip_a, &mut sink_a).expect("valid Profile A");
    let stats_a = render_shared_view(&mut backend_a, screen, &full_damage, 0.65).unwrap();

    // Profile B: 240x16 ping-pong RGB565 strips + ChromArt2dSim + PSRAM.
    let mut buf_a = [Rgb565::BLACK; W * 16];
    let mut buf_b = [Rgb565::BLACK; W * 16];
    let mut accel = ChromArt2dSim::new(16);
    let mut sink_b = RecordingSink::<W, H>::new();
    let mut backend_b = AccelDmaBackend::new(
        RenderProfile::accel_psram(16 * 1024, 1024 * 1024),
        &mut buf_a,
        &mut buf_b,
        &mut accel,
        &mut sink_b,
    )
    .expect("valid Profile B");
    let stats_b = render_shared_view(&mut backend_b, screen, &full_damage, 0.65).unwrap();

    assert_eq!(stats_a.tier, RenderTier::LowRamSoftware);
    assert_eq!(stats_b.tier, RenderTier::AccelDmaPsram);
    assert_eq!(stats_a.damage_rects, 1);
    assert_eq!(stats_b.damage_rects, 1);
    assert_eq!(stats_a.frame.pixels, (W * H) as u32);
    assert_eq!(stats_b.frame.pixels, (W * H) as u32);
    assert_eq!(stats_a.frame.bytes, stats_b.frame.bytes);
    assert_eq!(stats_a.dma_overlapped_strips, 0);
    assert!(stats_b.dma_overlapped_strips > 0);
    assert_eq!(stats_a.accel, Default::default());
    assert!(stats_b.accel.hw_fills > 0);
    assert!(stats_b.accel.hw_alpha_blends > 0);
    assert_eq!(stats_a.buffer_bytes_used, W * 8 * 2);
    assert_eq!(stats_b.buffer_bytes_used, W * 16 * 2 * 2);

    assert_eq!(
        backend_a.sink().fb,
        backend_b.sink().fb,
        "Profile A and Profile B must render pixel-identical output"
    );

    // Partial damage update should also match pixel-for-pixel.
    let mut partial = DamageList::<4>::with_bounds(screen);
    partial.push(IRect::new(8, 36, 120, 10));
    let p_stats_a = render_shared_view(&mut backend_a, screen, &partial, 0.90).unwrap();
    let p_stats_b = render_shared_view(&mut backend_b, screen, &partial, 0.90).unwrap();
    assert_eq!(p_stats_a.damage_rects, 1);
    assert_eq!(p_stats_b.damage_rects, 1);
    assert_eq!(p_stats_a.frame.pixels, 120 * 10);
    assert_eq!(p_stats_b.frame.pixels, 120 * 10);
    assert_eq!(backend_a.sink().fb, backend_b.sink().fb);

    // Empty damage must emit zero flushes, zero pixels, zero bytes.
    let empty = DamageList::<4>::with_bounds(screen);
    let e_a = render_shared_view(&mut backend_a, screen, &empty, 0.90).unwrap();
    let e_b = render_shared_view(&mut backend_b, screen, &empty, 0.90).unwrap();
    assert_eq!(e_a.damage_rects, 0);
    assert_eq!(e_b.damage_rects, 0);
    assert_eq!(e_a.frame.flushes, 0);
    assert_eq!(e_b.frame.flushes, 0);
}

#[test]
fn low_ram_mono_page_backend_implements_render_backend() {
    let screen = IRect::new(0, 0, 128, 64);
    let mut damage = DamageList::<4>::with_bounds(screen);
    damage.push(screen);

    let mut page_buf = [0u8; 128];
    let mut sink = RecordingMonoSink::new();
    let mut backend =
        LowRamMonoPageBackend::new(RenderProfile::low_ram(512), 64, &mut page_buf, &mut sink)
            .expect("valid MonoPage backend");

    fn draw_mono<B: RenderBackend<Mono1>>(
        backend: &mut B,
        screen: IRect,
        damage: &DamageList<4>,
    ) -> Result<TierFrameStats, B::Error> {
        backend.render_damage(damage, Color::BLACK, |canvas| {
            let mut ui = Ui::new(canvas, screen, Theme::DARK, Input::default());
            ui.heading("OLED");
            ui.progress(96, 10, 50);
        })
    }

    let stats = draw_mono(&mut backend, screen, &damage).unwrap();
    assert_eq!(stats.tier, RenderTier::LowRamSoftware);
    assert_eq!(stats.damage_rects, 1);
    assert_eq!(stats.buffer_bytes_used, 128);
    assert_eq!(stats.frame.flushes, 8);
    assert_eq!(stats.frame.bytes, 1024);
    assert_eq!(backend.sink().pages_flushed, 8);
    assert_eq!(backend.sink().bytes_flushed, 1024);
}
