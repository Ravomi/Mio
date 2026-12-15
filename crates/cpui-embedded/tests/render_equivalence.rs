use cpui_embedded::{
    Canvas, Color, DamageList, DisplaySink, IRect, Input, MonoPageSink, Pixel, Rgb565, Style,
    Theme, Ui, Xrgb8888, render_mono_pages, render_strips,
};

struct MemMonoPanel {
    w: usize,
    pages: Vec<u8>,
}

impl MemMonoPanel {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            pages: vec![0; (h / 8) * w],
        }
    }
}

impl MonoPageSink for MemMonoPanel {
    type Error = ();

    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
        let base = (page as usize) * self.w + (x0 as usize);
        self.pages[base..base + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

struct MemPixelPanel<P> {
    w: usize,
    pixels: Vec<P>,
}

impl<P: Copy + Default> MemPixelPanel<P> {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            pixels: vec![P::default(); w * h],
        }
    }
}

impl<P: Pixel> DisplaySink<P> for MemPixelPanel<P> {
    type Error = ();

    fn flush(&mut self, rect: IRect, pixels: &[P]) -> Result<(), Self::Error> {
        let rw = rect.width() as usize;
        for row in 0..rect.height() as usize {
            let dst = ((rect.y0 as usize) + row) * self.w + (rect.x0 as usize);
            let src = row * rw;
            self.pixels[dst..dst + rw].copy_from_slice(&pixels[src..src + rw]);
        }
        Ok(())
    }
}

/// Verifies u8g2-class 128x64 OLED paged incremental rendering (128-byte buffer)
/// matches a full-screen redraw bit-for-bit on every progress bar step.
#[test]
fn mono_oled_128x64_paged_equivalence() {
    let screen = IRect::new(0, 0, 128, 64);
    let draw_scene = |canvas: &mut cpui_embedded::MonoPageBuffer<'_>, filled: u32| -> IRect {
        let mut bar_rect = IRect::EMPTY;
        let mut ui = Ui::new(canvas, screen, Theme::MONO, Input::default());
        ui.col(Style::new().p(4).gap(4).bg(Color::BLACK).border(Color::WHITE), |ui| {
            ui.label("u8g2 OLED 128x64");
            bar_rect = ui.bar(120, 12, filled).rect;
            ui.button("OK", Style::new().w(36).h(14));
        });
        bar_rect
    };

    let mut incremental = MemMonoPanel::new(128, 64);
    let mut full_ref = MemMonoPanel::new(128, 64);
    let mut page_buf = [0u8; 128];

    // Initial full paint
    let mut damage = DamageList::<8>::with_bounds(screen);
    damage.push(screen);
    let mut bar_rect = IRect::EMPTY;
    let init_stats =
        render_mono_pages(&damage, 64, Color::BLACK, &mut page_buf, &mut incremental, |c| {
            bar_rect = draw_scene(c, 0);
        })
        .unwrap();
    assert_eq!(init_stats.bytes, 1024); // 128 * 64 / 8

    // Idle frame must flush 0 bytes
    damage.clear();
    let idle_stats =
        render_mono_pages(&damage, 64, Color::BLACK, &mut page_buf, &mut incremental, |c| {
            draw_scene(c, 0);
        })
        .unwrap();
    assert_eq!(idle_stats.flushes, 0);
    assert_eq!(idle_stats.bytes, 0);

    let mut prev = 0u32;
    for next in [1, 2, 15, 60, 119, 120, 80, 79, 0] {
        damage.clear();
        if let Some(d) = bar_rect.bar_damage(prev, next) {
            damage.push(d);
        }
        render_mono_pages(&damage, 64, Color::BLACK, &mut page_buf, &mut incremental, |c| {
            draw_scene(c, next);
        })
        .unwrap();

        let mut full_dmg = DamageList::<4>::with_bounds(screen);
        full_dmg.push(screen);
        render_mono_pages(&full_dmg, 64, Color::BLACK, &mut page_buf, &mut full_ref, |c| {
            draw_scene(c, next);
        })
        .unwrap();

        assert_eq!(
            incremental.pages, full_ref.pages,
            "OLED mismatch transitioning {prev} -> {next}"
        );
        prev = next;
    }
}

/// Verifies CATCAT ST7789 284x240 RGB565 4-row strip buffer (2272 bytes) matches
/// full-screen redraw pixel-for-pixel and transfers exactly 64 bytes per 1px bar delta.
#[test]
fn st7789_284x240_rgb565_strip_equivalence_and_budget() {
    let screen = IRect::new(0, 0, 284, 240);
    let bar_rect = IRect::new(16, 40, 252, 32);

    let draw_scene = |canvas: &mut cpui_embedded::StripBuffer<'_, Rgb565>, filled: u32| {
        canvas.fill_rect(screen, Theme::DARK.bg);
        canvas.draw_bar(bar_rect, filled, Theme::DARK.bar_fg, Theme::DARK.bar_bg);
    };

    let mut incremental = MemPixelPanel::<Rgb565>::new(284, 240);
    let mut full_ref = MemPixelPanel::<Rgb565>::new(284, 240);
    // 4-line single strip buffer = 284 * 4 pixels = 2272 bytes (matches README target!)
    let mut strip_buf = [Rgb565::BLACK; 284 * 4];
    assert_eq!(core::mem::size_of_val(&strip_buf), 2272);

    let mut damage = DamageList::<8>::with_bounds(screen);
    damage.push(screen);
    let full_stats = render_strips(&damage, Theme::DARK.bg, &mut strip_buf, &mut incremental, |c| {
        draw_scene(c, 0);
    })
    .unwrap();
    assert_eq!(full_stats.bytes, 136_320); // 284 * 240 * 2
    assert_eq!(full_stats.flushes, 60); // 240 / 4

    // Step +1px and verify exact 64 B transfer (1 * 32 * 2 B) in a single flush!
    let mut prev = 0u32;
    for next in [1, 2, 3, 2, 1, 128, 252, 251] {
        damage.clear();
        if let Some(d) = bar_rect.bar_damage(prev, next) {
            damage.push(d);
        }
        let step_stats =
            render_strips(&damage, Theme::DARK.bg, &mut strip_buf, &mut incremental, |c| {
                draw_scene(c, next);
            })
            .unwrap();

        if prev.abs_diff(next) == 1 {
            assert_eq!(step_stats.flushes, 1);
            assert_eq!(step_stats.bytes, 64);
        }

        let mut full_dmg = DamageList::<2>::with_bounds(screen);
        full_dmg.push(screen);
        render_strips(&full_dmg, Theme::DARK.bg, &mut strip_buf, &mut full_ref, |c| {
            draw_scene(c, next);
        })
        .unwrap();

        assert_eq!(
            incremental.pixels, full_ref.pixels,
            "ST7789 mismatch transitioning {prev} -> {next}"
        );
        prev = next;
    }
}

/// Verifies Xrgb8888 MPU/Desktop dirty-rect merging, capacity overflow fallback,
/// and interactive button/list responses.
#[test]
fn xrgb8888_damage_merge_and_ui_interaction() {
    let screen = IRect::new(0, 0, 320, 200);
    let mut dmg = DamageList::<2>::with_bounds(screen);
    // Adjacent rectangles should merge into one
    dmg.push(IRect::new(10, 10, 20, 20));
    dmg.push(IRect::new(30, 10, 20, 20));
    assert_eq!(dmg.len(), 1);
    assert_eq!(dmg.as_slice()[0], IRect::new(10, 10, 40, 20));

    // Overflowing capacity=2 collapses into bounding box without losing pixels
    dmg.push(IRect::new(100, 100, 10, 10));
    assert_eq!(dmg.len(), 2);
    dmg.push(IRect::new(200, 150, 10, 10));
    assert_eq!(dmg.len(), 1);
    assert_eq!(dmg.as_slice()[0], IRect::new(10, 10, 200, 150));

    // Verify interactive pointer & keypad confirm responses
    let mut fb = [Xrgb8888::BLACK; 320 * 200];
    let mut canvas = cpui_embedded::StripBuffer::new(screen, &mut fb).unwrap();
    let items = &["Item A", "Item B", "Item C"];

    let mut btn_clicked = false;
    let mut list_clicked = None;
    let input = Input {
        pointer: Some((20, 46)),
        pointer_down: false,
        pointer_clicked: true,
        confirm: true,
    };
    {
        let mut ui = Ui::new(&mut canvas, screen, Theme::DARK, input).with_focus(0);
        ui.col(Style::new().p(8).gap(4), |ui| {
            btn_clicked = ui.button("GO", Style::new().w(60).h(20)).clicked();
            let (_, hit) = ui.list(items, 0, 1, 3, 18, Some(120));
            list_clicked = hit;
        });
    }
    assert!(btn_clicked);
    assert_eq!(list_clicked, Some(0));
}

#[cfg(all(feature = "linux-fb", target_os = "linux"))]
#[test]
fn linux_fb_sink_writes_exact_dirty_bytes_and_decodes_evdev() {
    use cpui_embedded::linux_fb::{FbInfo, LinuxFbSink, RawInputEvent};
    use std::fs;

    let path = std::env::temp_dir().join("cpui_embedded_test_fb0.bin");
    // 16x8 RGB565 framebuffer = 256 bytes
    fs::write(&path, vec![0u8; 16 * 8 * 2]).unwrap();

    let info = FbInfo {
        width: 16,
        height: 8,
        bits_per_pixel: 16,
        stride_bytes: 32,
    };
    let mut sink = LinuxFbSink::open_with_info(&path, info).unwrap();
    let mut strip = [Rgb565::BLACK; 64];
    let mut dmg = DamageList::<4>::with_bounds(info.bounds());
    let dirty = IRect::new(2, 1, 4, 2);
    dmg.push(dirty);

    let stats = render_strips(&dmg, Color::BLACK, &mut strip, &mut sink, |c| {
        c.fill_rect(dirty, Color::WHITE);
    })
    .unwrap();
    assert_eq!(stats.bytes, 16); // 4 * 2 * 2 B

    let raw = fs::read(&path).unwrap();
    let _ = fs::remove_file(&path);

    for y in 0..8usize {
        for x in 0..16usize {
            let off = y * 32 + x * 2;
            let px = u16::from_le_bytes([raw[off], raw[off + 1]]);
            let expected = if dirty.contains(x as i32, y as i32) {
                Rgb565::WHITE.0
            } else {
                0
            };
            assert_eq!(px, expected, "fb0 pixel mismatch at ({x}, {y})");
        }
    }

    // Verify 64-bit Linux input_event decoding (EV_KEY=1, KEY_ENTER=28, value=1)
    let mut ev64 = [0u8; 24];
    ev64[16..18].copy_from_slice(&1u16.to_le_bytes());
    ev64[18..20].copy_from_slice(&28u16.to_le_bytes());
    ev64[20..24].copy_from_slice(&1i32.to_le_bytes());
    assert_eq!(
        RawInputEvent::from_le_bytes(&ev64),
        Some(RawInputEvent {
            event_type: 1,
            code: 28,
            value: 1,
        })
    );
}
