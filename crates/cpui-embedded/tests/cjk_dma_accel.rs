use cpui_embedded::{
    AsyncDisplaySink, Canvas, ChromArt2dSim, Color, DamageList, DisplaySink, FONT_CJK_12_1BPP,
    FONT_CJK_15_4BPP, FONT_CJK_20_4BPP, IRect, Input, Rgb565, StripBuffer, Style, TextFont, Theme,
    Tone, Ui, WrappedLineIter, Xrgb8888, render_strips, render_strips_accelerated_dma,
    render_strips_dma_ping_pong,
};

#[test]
fn cjk_multi_size_4bpp_anti_aliased_fonts_blend_and_wrap_cleanly() {
    assert!(FONT_CJK_12_1BPP.lookup('嵌').is_some());
    assert!(FONT_CJK_15_4BPP.lookup('动').is_some());
    assert!(FONT_CJK_20_4BPP.lookup('画').is_some());
    assert!(FONT_CJK_20_4BPP.line_height() > FONT_CJK_15_4BPP.line_height());
    assert!(FONT_CJK_15_4BPP.line_height() > FONT_CJK_12_1BPP.line_height());

    // Mixed Chinese + English automatic line wrapping without heap allocation
    let msg = "嵌入式CPUI动画引擎：支持4bpp抗锯齿中文排版与DMA双缓冲加速！";
    let lines: Vec<&str> = WrappedLineIter::new(&FONT_CJK_15_4BPP, msg, 120).collect();
    assert!(
        lines.len() >= 3,
        "expected mixed CJK sentence to wrap into >= 3 lines within 120px, got {lines:?}"
    );
    for line in &lines {
        let (w, _) = FONT_CJK_15_4BPP.measure_line(line);
        assert!(w <= 120, "wrapped line `{line}` width {w} exceeded 120px");
    }

    // Verify 4-bpp grayscale anti-aliasing produces intermediate alpha-blended RGB pixels (not just 0 or 255!)
    let screen = IRect::new(0, 0, 180, 60);
    let mut pixels = [Xrgb8888::BLACK; 180 * 60];
    let bg = Color::from_hex(0x1C222E);
    let fg = Color::WHITE;
    let mut strip = StripBuffer::new(screen, &mut pixels).unwrap();
    strip.clear(bg);
    {
        let mut ui = Ui::new(&mut strip, screen, Theme::DARK, Input::default())
            .with_font(&FONT_CJK_20_4BPP);
        ui.heading("嵌入式动画");
    }
    let bg_raw = bg.to_xrgb8888();
    let fg_raw = fg.to_xrgb8888();
    let intermediate_aa_pixels = strip
        .pixels()
        .iter()
        .filter(|&&p| p != bg_raw && p != fg_raw && p != Theme::DARK.accent.to_xrgb8888())
        .count();
    assert!(
        intermediate_aa_pixels > 40,
        "4-bpp anti-aliased Chinese glyphs must emit smooth intermediate blended edge pixels, got {intermediate_aa_pixels}"
    );
}

struct RecordingDmaSink<const W: usize, const H: usize> {
    fb: Vec<Rgb565>,
    in_flight: Option<(IRect, usize, Vec<Rgb565>)>,
    last_ptr: usize,
    alternated_buffers: u32,
    transfers: u32,
}

impl<const W: usize, const H: usize> RecordingDmaSink<W, H> {
    fn new() -> Self {
        Self {
            fb: vec![Rgb565::BLACK; W * H],
            in_flight: None,
            last_ptr: 0,
            alternated_buffers: 0,
            transfers: 0,
        }
    }
}

impl<const W: usize, const H: usize> DisplaySink<Rgb565> for RecordingDmaSink<W, H> {
    type Error = ();
    fn flush(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), ()> {
        let rw = rect.width() as usize;
        for row in 0..(rect.height() as usize) {
            let dst_y = rect.y0 as usize + row;
            let dst_off = dst_y * W + rect.x0 as usize;
            let src_off = row * rw;
            self.fb[dst_off..dst_off + rw].copy_from_slice(&pixels[src_off..src_off + rw]);
        }
        Ok(())
    }
}

impl<const W: usize, const H: usize> AsyncDisplaySink<Rgb565> for RecordingDmaSink<W, H> {
    type Error = ();

    fn start_dma(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), ()> {
        assert!(
            self.in_flight.is_none(),
            "DMA started while previous DMA transfer was still in flight!"
        );
        let ptr = pixels.as_ptr() as usize;
        if self.last_ptr != 0 && ptr != self.last_ptr {
            self.alternated_buffers += 1;
        }
        self.last_ptr = ptr;
        self.transfers += 1;
        self.in_flight = Some((rect, ptr, pixels.to_vec()));
        Ok(())
    }

    fn wait_dma_idle(&mut self) -> Result<(), ()> {
        if let Some((rect, _ptr, data)) = self.in_flight.take() {
            self.flush(rect, &data)?;
        }
        Ok(())
    }
}

#[test]
fn dma_ping_pong_and_chromart_2d_blitter_match_cpu_pixel_for_pixel() {
    let screen = IRect::new(0, 0, 284, 240);
    let mut dmg = DamageList::<4>::with_bounds(screen);
    dmg.push(screen);

    let draw_scene = |canvas: &mut dyn cpui_embedded::Canvas| {
        let mut sw = true;
        let mut ui = Ui::new(canvas, screen, Theme::DARK, Input::default())
            .with_font(&FONT_CJK_15_4BPP);
        ui.col(Style::column().p(8).gap(6).bg(Theme::DARK.bg), |ui| {
            ui.text_sized("波特律动 嵌入式前端", &FONT_CJK_20_4BPP, Theme::DARK.text);
            ui.row(Style::row().gap(6).h(22), |ui| {
                ui.badge("零堆内存", Tone::Success);
                ui.switch("硬件加速", &mut sw);
            });
            ui.alert(
                Tone::Info,
                "双缓冲流水线就绪",
                "支持4bpp抗锯齿中文自动换行与DMA乒乓传输！",
            );
            ui.progress(260, 14, 78);
        });
    };

    // 1. Reference synchronous single-buffer CPU render
    let mut cpu_sink = RecordingDmaSink::<284, 240>::new();
    let mut single_buf = [Rgb565::BLACK; 284 * 8];
    let cpu_stats = render_strips(&dmg, Theme::DARK.bg, &mut single_buf, &mut cpu_sink, |c| {
        draw_scene(c);
    })
    .unwrap();
    assert_eq!(cpu_stats.flushes, 30);

    // 2. Ping-pong double-strip DMA render (`buf_a` & `buf_b`)
    let mut dma_sink = RecordingDmaSink::<284, 240>::new();
    let mut buf_a = [Rgb565::BLACK; 284 * 8];
    let mut buf_b = [Rgb565::BLACK; 284 * 8];
    let dma_stats = render_strips_dma_ping_pong(
        &dmg,
        Theme::DARK.bg,
        &mut buf_a,
        &mut buf_b,
        &mut dma_sink,
        |c| draw_scene(c),
    )
    .unwrap();
    assert_eq!(dma_stats.frame, cpu_stats);
    assert_eq!(dma_stats.dma_overlapped_strips, 29);
    assert_eq!(
        dma_sink.alternated_buffers, 29,
        "ping-pong DMA must alternate physical stack addresses between buf_a and buf_b on every strip"
    );
    assert_eq!(dma_sink.fb, cpu_sink.fb, "ping-pong DMA output must match CPU reference bit-for-bit");

    // 3. Hardware 2D Blitter (`ChromArt2dSim`: R2M fill + CM_A4 4-bpp CJK glyph blend) + Ping-Pong DMA
    let mut accel_sink = RecordingDmaSink::<284, 240>::new();
    let mut dma2d = ChromArt2dSim::new(16);
    let accel_stats = render_strips_accelerated_dma(
        &dmg,
        Theme::DARK.bg,
        &mut buf_a,
        &mut buf_b,
        &mut dma2d,
        &mut accel_sink,
        |c| draw_scene(c),
    )
    .unwrap();
    assert_eq!(accel_stats.dma_overlapped_strips, 29);
    assert!(
        accel_stats.accel.hw_fills > 60,
        "expected DMA2D R2M hardware fills, got {:?}",
        accel_stats.accel
    );
    assert!(
        accel_stats.accel.hw_alpha_blends > 30,
        "expected DMA2D CM_A4 hardware 4-bpp CJK glyph blends, got {:?}",
        accel_stats.accel
    );
    assert_eq!(
        accel_sink.fb, cpu_sink.fb,
        "2D hardware-accelerated + DMA ping-pong output must match CPU reference bit-for-bit"
    );
}

#[cfg(feature = "embedded")]
#[test]
fn st7789_dma_driver_streams_nonblocking_rgb565_bursts() {
    use cpui_embedded::hal::{AsyncSpiDma, NoPin, St7789Config, St7789Dma};

    #[derive(Default)]
    struct MockSpiDma {
        cmds: Vec<Vec<u8>>,
        dma_pixels: usize,
        busy: bool,
        waits: usize,
    }

    impl AsyncSpiDma for MockSpiDma {
        type Error = core::convert::Infallible;
        fn write_blocking(&mut self, bytes: &[u8]) -> Result<(), Self::Error> {
            assert!(!self.busy, "command issued before previous DMA finished");
            self.cmds.push(bytes.to_vec());
            Ok(())
        }
        fn start_dma_rgb565_be(&mut self, pixels: &[Rgb565]) -> Result<(), Self::Error> {
            assert!(!self.busy);
            self.busy = true;
            self.dma_pixels += pixels.len();
            Ok(())
        }
        fn wait_dma_idle(&mut self) -> Result<(), Self::Error> {
            self.busy = false;
            self.waits += 1;
            Ok(())
        }
    }

    let mut drv = St7789Dma::new(MockSpiDma::default(), NoPin, NoPin, St7789Config::catcat_284x240());
    let mut dmg = DamageList::<2>::with_bounds(drv.bounds());
    dmg.push(IRect::new(0, 0, 284, 8));
    let mut a = [Rgb565(0x1234); 284 * 4];
    let mut b = [Rgb565(0x5678); 284 * 4];

    let stats = render_strips_dma_ping_pong(
        &dmg,
        Color::BLACK,
        &mut a,
        &mut b,
        &mut drv,
        |c| c.fill_rect(IRect::new(0, 0, 284, 8), Theme::DARK.accent),
    )
    .unwrap();

    assert_eq!(stats.frame.flushes, 2);
    assert_eq!(stats.dma_overlapped_strips, 1);
    assert_eq!(drv.bus_mut().dma_pixels, 284 * 8);
    assert!(!drv.bus_mut().busy);
}
