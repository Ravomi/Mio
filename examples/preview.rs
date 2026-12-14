//! Renders the SAME CPUI-style immediate-mode UI across all 3 hardware tiers:
//! 1. u8g2-class 128×64 1-bit OLED (128-byte stack page buffer)
//! 2. CATCAT-class 284×240 RGB565 SPI TFT (4-line 2272-byte stack strip buffer)
//! 3. Linux MPU / Desktop 480×320 XRGB8888 surface
//!
//! Exports crisp upscaled BMP previews to `/tmp/cpui_preview_*.bmp` and reports exact
//! byte-transfer stats for idle, +1px bar update, and full redraw.

use std::fs::File;
use std::io::{self, Write};

use cpui_embedded::{
    Canvas, Color, DamageList, DisplaySink, IRect, Input, MonoPageSink, Rgb565, Style, Theme, Ui,
    Xrgb8888, render_mono_pages, render_strips,
};

const MENU_ITEMS: &[&str] = &[
    "01. CPU Temp: 42C",
    "02. SPI Bus: 20MHz",
    "03. Mode: Strip 4L",
    "04. Dirty Rect: ON",
    "05. Target: no_std",
];

/// Shared CPUI-style immediate-mode UI rendered identically on OLED, ST7789, and MPU/Desktop.
fn draw_app<C: Canvas + ?Sized>(
    canvas: &mut C,
    screen: IRect,
    theme: Theme,
    progress_px: u32,
    selected: usize,
) -> IRect {
    let compact = screen.width() <= 160;
    let pad = if compact { 3 } else { 12 };
    let gap = if compact { 3 } else { 8 };
    let mut bar_rect = IRect::EMPTY;

    let mut ui = Ui::new(canvas, screen, theme, Input::default()).with_focus(0);
    ui.col(
        Style::new().p(pad).gap(gap).bg(theme.bg).border(theme.border),
        |ui| {
            ui.label(if compact {
                "CPUI 128x64 OLED"
            } else {
                "cpui-embedded // pure CPU no_std"
            });

            let bar_w = if compact {
                screen.width() - pad * 2
            } else {
                (screen.width() - pad * 2).min(252)
            };
            let bar_h = if compact { 10 } else { 32 };
            bar_rect = if compact {
                ui.bar_framed(bar_w, bar_h, progress_px, theme.border).rect
            } else {
                ui.bar(bar_w, bar_h, progress_px).rect
            };

            if compact {
                ui.row(Style::new().gap(4).h(13), |ui| {
                    ui.button("RUN", Style::new().w(44).h(13));
                    ui.button("SET", Style::new().w(44).h(13));
                });
                ui.list(MENU_ITEMS, 0, selected, 2, 10, Some(bar_w));
            } else {
                ui.row(Style::new().gap(8).h(22), |ui| {
                    ui.button("START", Style::new().w(68).h(22));
                    ui.button("BENCH", Style::new().w(68).h(22));
                    ui.button("RESET", Style::new().w(68).h(22));
                });
                let rows = if screen.height() >= 300 { 5 } else { 4 };
                ui.list(MENU_ITEMS, 0, selected, rows, 20, Some(bar_w));
            }
        },
    );

    bar_rect
}

struct MonoFb {
    w: usize,
    h: usize,
    pages: Vec<u8>, // (h/8) * w
}

impl MonoFb {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            pages: vec![0; (h / 8) * w],
        }
    }

    fn to_rgb888(&self) -> Vec<[u8; 3]> {
        let mut out = vec![[12, 16, 22]; self.w * self.h];
        for y in 0..self.h {
            let page = y / 8;
            let bit = 1u8 << (y & 7);
            for x in 0..self.w {
                if (self.pages[page * self.w + x] & bit) != 0 {
                    // Classic cyan-white OLED pixel look
                    out[y * self.w + x] = [180, 245, 255];
                }
            }
        }
        out
    }
}

impl MonoPageSink for MonoFb {
    type Error = ();

    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
        let base = (page as usize) * self.w + (x0 as usize);
        self.pages[base..base + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

struct PixelFb<P> {
    w: usize,
    pixels: Vec<P>,
}

impl<P: Copy + Default> PixelFb<P> {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            pixels: vec![P::default(); w * h],
        }
    }
}

impl<P: cpui_embedded::Pixel> DisplaySink<P> for PixelFb<P> {
    type Error = ();

    fn flush(&mut self, rect: IRect, pixels: &[P]) -> Result<(), Self::Error> {
        let rw = rect.width() as usize;
        for row in 0..rect.height() as usize {
            let dst_y = (rect.y0 as usize) + row;
            let dst_start = dst_y * self.w + (rect.x0 as usize);
            let src_start = row * rw;
            self.pixels[dst_start..dst_start + rw]
                .copy_from_slice(&pixels[src_start..src_start + rw]);
        }
        Ok(())
    }
}

fn write_bmp(path: &str, w: usize, h: usize, scale: usize, rgb: &[[u8; 3]]) -> io::Result<()> {
    let out_w = w * scale;
    let out_h = h * scale;
    let row_stride = (out_w * 3 + 3) & !3;
    let pixel_bytes = row_stride * out_h;
    let file_size = 54 + pixel_bytes;

    let mut f = File::create(path)?;
    let mut header = [0u8; 54];
    header[0..2].copy_from_slice(b"BM");
    header[2..6].copy_from_slice(&(file_size as u32).to_le_bytes());
    header[10..14].copy_from_slice(&54u32.to_le_bytes());
    header[14..18].copy_from_slice(&40u32.to_le_bytes());
    header[18..22].copy_from_slice(&(out_w as i32).to_le_bytes());
    header[22..26].copy_from_slice(&(out_h as i32).to_le_bytes());
    header[26..28].copy_from_slice(&1u16.to_le_bytes());
    header[28..30].copy_from_slice(&24u16.to_le_bytes());
    header[34..38].copy_from_slice(&(pixel_bytes as u32).to_le_bytes());
    f.write_all(&header)?;

    let mut row_buf = vec![0u8; row_stride];
    for oy in (0..out_h).rev() {
        let sy = oy / scale;
        row_buf.fill(0);
        for ox in 0..out_w {
            let sx = ox / scale;
            let [r, g, b] = rgb[sy * w + sx];
            row_buf[ox * 3] = b;
            row_buf[ox * 3 + 1] = g;
            row_buf[ox * 3 + 2] = r;
        }
        f.write_all(&row_buf)?;
    }
    Ok(())
}

fn main() -> io::Result<()> {
    // 1. u8g2-class 128x64 OLED (128-byte stack page buffer!)
    {
        let screen = IRect::new(0, 0, 128, 64);
        let mut fb = MonoFb::new(128, 64);
        let mut page_buf = [0u8; 128];
        let mut damage = DamageList::<8>::with_bounds(screen);
        damage.push(screen);
        let stats_full = render_mono_pages(&damage, 64, Color::BLACK, &mut page_buf, &mut fb, |c| {
            draw_app(c, screen, Theme::MONO, 76, 1);
        })
        .unwrap();
        write_bmp("/tmp/cpui_preview_oled_128x64.bmp", 128, 64, 4, &fb.to_rgb888())?;
        println!(
            "[OLED 128x64 Mono1]   full flush: {} flushes, {} B (page buf = 128 B)",
            stats_full.flushes, stats_full.bytes
        );
    }

    // 2. CATCAT-class 284x240 ST7789 RGB565 (4-line 2272-byte stack strip buffer!)
    {
        let screen = IRect::new(0, 0, 284, 240);
        let mut fb = PixelFb::<Rgb565>::new(284, 240);
        let mut strip_buf = [Rgb565::BLACK; 284 * 4];
        let mut damage = DamageList::<8>::with_bounds(screen);
        damage.push(screen);
        let mut bar_rect = IRect::EMPTY;
        let stats_full = render_strips(&damage, Theme::DARK.bg, &mut strip_buf, &mut fb, |c| {
            bar_rect = draw_app(c, screen, Theme::DARK, 160, 2);
        })
        .unwrap();

        // Incremental +1px bar delta
        damage.clear();
        if let Some(d) = bar_rect.bar_damage(160, 161) {
            damage.push(d);
        }
        let stats_delta = render_strips(&damage, Theme::DARK.bg, &mut strip_buf, &mut fb, |c| {
            draw_app(c, screen, Theme::DARK, 161, 2);
        })
        .unwrap();

        // Idle frame
        damage.clear();
        let stats_idle = render_strips(&damage, Theme::DARK.bg, &mut strip_buf, &mut fb, |c| {
            draw_app(c, screen, Theme::DARK, 161, 2);
        })
        .unwrap();

        let rgb: Vec<[u8; 3]> = fb
            .pixels
            .iter()
            .map(|p| {
                let r = (((p.0 >> 11) & 0x1F) * 255 / 31) as u8;
                let g = (((p.0 >> 5) & 0x3F) * 255 / 63) as u8;
                let b = ((p.0 & 0x1F) * 255 / 31) as u8;
                [r, g, b]
            })
            .collect();
        write_bmp("/tmp/cpui_preview_st7789_284x240.bmp", 284, 240, 2, &rgb)?;
        println!(
            "[ST7789 284x240 RGB565] full: {} B ({} strips) | +1px bar: {} B ({} flush) | idle: {} B",
            stats_full.bytes,
            stats_full.flushes,
            stats_delta.bytes,
            stats_delta.flushes,
            stats_idle.bytes
        );
    }

    // 3. Linux MPU / Desktop 480x320 XRGB8888
    {
        let screen = IRect::new(0, 0, 480, 320);
        let mut fb = PixelFb::<Xrgb8888>::new(480, 320);
        let mut strip_buf = vec![Xrgb8888::BLACK; 480 * 32];
        let mut damage = DamageList::<8>::with_bounds(screen);
        damage.push(screen);
        let stats_full = render_strips(&damage, Theme::DARK.bg, &mut strip_buf, &mut fb, |c| {
            draw_app(c, screen, Theme::DARK, 190, 3);
        })
        .unwrap();
        let rgb: Vec<[u8; 3]> = fb
            .pixels
            .iter()
            .map(|p| {
                [
                    ((p.0 >> 16) & 0xFF) as u8,
                    ((p.0 >> 8) & 0xFF) as u8,
                    (p.0 & 0xFF) as u8,
                ]
            })
            .collect();
        write_bmp("/tmp/cpui_preview_desktop_480x320.bmp", 480, 320, 1, &rgb)?;
        println!(
            "[MPU/Desktop 480x320]  full flush: {} flushes, {} B",
            stats_full.flushes, stats_full.bytes
        );
    }

    Ok(())
}
