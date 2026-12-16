//! Bare-metal `#![no_std]` RISC-V32 (`riscv32imc-unknown-none-elf`, ESP32-C3 / CH32 ISA)
//! verification firmware executed directly inside `qemu-system-riscv32 -machine virt`.
//!
//! Exercises `St7789` (`284×240` RGB565 with `2,272 B` 4-line stack strip buffer), `Ssd1306I2c`
//! (`128×64` SH1106 OLED with `128 B` stack page buffer), `EmbeddedPal`, `InputTracker`,
//! `FixedText`, the CPUI component library, 1/4-bpp CJK fonts, the `ChromArt2dSim` DMA2D model
//! and the `St7789Dma` async ping-pong pipeline, all with zero heap allocation.

#![no_std]
#![no_main]

use core::arch::global_asm;
use core::convert::Infallible;
use core::panic::PanicInfo;
use core::ptr::write_volatile;

use mio_embedded::hal::{
    AsyncSpiDma, NoPin, OledConfig, Ssd1306I2c, St7789, St7789Config, St7789Dma,
};
use mio_embedded::pal::{Clock, EmbeddedPal, InputTracker, NullInput, Pal, PalEvent};
use mio_embedded::{
    Animator, ButtonVariant, Canvas, ChromArt2dSim, Color, DamageList, FONT_CJK_12_1BPP,
    FONT_CJK_15_4BPP, FONT_CJK_20_4BPP, FixedText, IRect, IconName, Input, Rgb565, Style, Theme,
    Tone, Ui, render_mono_pages, render_strips, render_strips_accelerated_dma,
};
use embedded_hal::delay::DelayNs;
use embedded_hal::i2c::{ErrorType as I2cErrType, I2c, Operation as I2cOp};
use embedded_hal::spi::{ErrorType as SpiErrType, Operation as SpiOp, SpiDevice};

const UART0_TX: *mut u8 = 0x1000_0000 as *mut u8;
const SIFIVE_TEST_FINISHER: *mut u32 = 0x0010_0000 as *mut u32;

global_asm!(
    r#"
    .section .text.init
    .global _start
_start:
    la sp, _estack
    la t0, _sbss
    la t1, _ebss
1:
    bgeu t0, t1, 2f
    sw zero, 0(t0)
    addi t0, t0, 4
    j 1b
2:
    call riscv_main
3:
    wfi
    j 3b
"#
);

fn uart_puts(s: &str) {
    for &b in s.as_bytes() {
        unsafe {
            write_volatile(UART0_TX, b);
        }
    }
}

fn qemu_exit(pass: bool) -> ! {
    let code = if pass { 0x5555u32 } else { 0x3333u32 };
    unsafe {
        write_volatile(SIFIVE_TEST_FINISHER, code);
    }
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    uart_puts("[QEMU-RISCV32] PANIC!\n");
    qemu_exit(false)
}

struct DummyDelay;
impl DelayNs for DummyDelay {
    fn delay_ns(&mut self, _ns: u32) {}
}

struct FixedClock(u32);
impl Clock for FixedClock {
    fn now_ms(&self) -> u32 {
        self.0
    }
}

struct CountingSpi {
    writes: u32,
    bytes: u32,
}

impl SpiErrType for CountingSpi {
    type Error = Infallible;
}

impl SpiDevice<u8> for CountingSpi {
    fn transaction(&mut self, operations: &mut [SpiOp<'_, u8>]) -> Result<(), Self::Error> {
        for op in operations {
            if let SpiOp::Write(buf) = op {
                self.writes += 1;
                self.bytes += buf.len() as u32;
            }
        }
        Ok(())
    }
}

struct CountingI2c {
    writes: u32,
    bytes: u32,
}

impl I2cErrType for CountingI2c {
    type Error = Infallible;
}

impl I2c for CountingI2c {
    fn transaction(&mut self, _addr: u8, ops: &mut [I2cOp<'_>]) -> Result<(), Self::Error> {
        for op in ops {
            if let I2cOp::Write(buf) = op {
                self.writes += 1;
                self.bytes += buf.len() as u32;
            }
        }
        Ok(())
    }
}

struct QemuSpiDma {
    busy: bool,
    dma_pixels: u32,
    bursts: u32,
}

impl AsyncSpiDma for QemuSpiDma {
    type Error = Infallible;
    fn write_blocking(&mut self, _bytes: &[u8]) -> Result<(), Self::Error> {
        if self.busy {
            uart_puts("[QEMU-RISCV32] FAIL: SPI command issued during DMA burst\n");
            qemu_exit(false);
        }
        Ok(())
    }
    fn start_dma_rgb565_be(&mut self, pixels: &[Rgb565]) -> Result<(), Self::Error> {
        self.busy = true;
        self.bursts += 1;
        self.dma_pixels += pixels.len() as u32;
        Ok(())
    }
    fn wait_dma_idle(&mut self) -> Result<(), Self::Error> {
        self.busy = false;
        Ok(())
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn riscv_main() -> ! {
    uart_puts("[QEMU-RISCV32] Booting Mio bare-metal verification...\n");

    // 1. Verify CATCAT ST7789 284x240 RGB565 over SPI with 4-line 2272-byte stack strip buffer
    let st_cfg = St7789Config::catcat_284x240();
    let mut st7789 = St7789::new(
        CountingSpi {
            writes: 0,
            bytes: 0,
        },
        NoPin,
        NoPin,
        st_cfg,
    );
    st7789.init(&mut DummyDelay).unwrap();

    let mut pal = EmbeddedPal::new(st7789.bounds(), st7789, NullInput, FixedClock(100));
    let mut strip_buf = [Rgb565::BLACK; 284 * 4];
    let screen = pal.screen_bounds();
    let mut damage = DamageList::<8>::with_bounds(screen);
    damage.push(screen);

    let mut tab = 0usize;
    let mut sw = true;
    let mut chk = false;
    let mut sld = 160i32;
    let mut bar_rect = IRect::EMPTY;

    let full_stats = render_strips(
        &damage,
        Theme::DARK.bg,
        &mut strip_buf,
        pal.display(),
        |canvas| {
            let mut ui = Ui::new(canvas, screen, Theme::DARK, Input::default());
            ui.col(Style::column().p(10).gap(6).bg(Theme::DARK.bg), |ui| {
                ui.tabs(&["DASH", "COMP"], &mut tab, 264, 18);
                ui.row(Style::row().gap(6).h(14), |ui| {
                    ui.heading("RISC-V32 ST7789");
                    ui.badge("0 HEAP", Tone::Success);
                });
                bar_rect = ui.bar(252, 32, 160).rect;
                ui.row(Style::row().gap(6).h(18), |ui| {
                    ui.button_variant("RUN", ButtonVariant::Primary, Style::new().w(60).h(18));
                    ui.switch("DMA", &mut sw);
                    ui.checkbox("CRC", &mut chk);
                });
                ui.slider(200, &mut sld, 0..=252);
            });
        },
    )
    .unwrap();

    if full_stats.bytes != 136_320 || full_stats.flushes != 60 {
        uart_puts("[QEMU-RISCV32] FAIL: ST7789 full flush mismatch\n");
        qemu_exit(false);
    }

    // +1px bar incremental update -> exactly 1 flush, 64 payload bytes!
    damage.clear();
    damage.push(bar_rect.bar_damage(160, 161).unwrap());
    let delta_stats = render_strips(
        &damage,
        Theme::DARK.bg,
        &mut strip_buf,
        pal.display(),
        |canvas| {
            canvas.draw_bar(bar_rect, 161, Theme::DARK.bar_fg, Theme::DARK.bar_bg);
        },
    )
    .unwrap();

    if delta_stats.bytes != 64 || delta_stats.flushes != 1 {
        uart_puts("[QEMU-RISCV32] FAIL: ST7789 +1px delta != 64 B\n");
        qemu_exit(false);
    }

    // Idle frame -> 0 flushes, 0 bytes!
    damage.clear();
    let idle_stats = render_strips(
        &damage,
        Theme::DARK.bg,
        &mut strip_buf,
        pal.display(),
        |_canvas| {},
    )
    .unwrap();
    if idle_stats.bytes != 0 || idle_stats.flushes != 0 {
        uart_puts("[QEMU-RISCV32] FAIL: ST7789 idle != 0 B\n");
        qemu_exit(false);
    }

    // 2. Verify SH1106 128x64 I2C OLED with 128-byte stack page buffer & InputTracker
    let mut oled = Ssd1306I2c::new(
        CountingI2c {
            writes: 0,
            bytes: 0,
        },
        OledConfig::sh1106_128x64(),
    );
    oled.init().unwrap();
    let oled_bounds = oled.bounds();
    let mut page_buf = [0u8; 128];
    let mut oled_dmg = DamageList::<4>::with_bounds(oled_bounds);
    oled_dmg.push(oled_bounds);

    let mut tracker = InputTracker::new();
    let mut frame_in = mio_embedded::FrameInput::default();
    tracker.apply_event(PalEvent::Confirm, &mut frame_in);
    let mut btn_clicked = false;

    let oled_stats = render_mono_pages(
        &oled_dmg,
        64,
        Color::BLACK,
        &mut page_buf,
        &mut oled,
        |c| {
            let mut ui = Ui::new(c, oled_bounds, Theme::MONO, frame_in.ui).with_focus(0);
            btn_clicked |= ui.button("OK", Style::new().w(40).h(12)).clicked();
        },
    )
    .unwrap();

    if oled_stats.bytes != 1024 || oled_stats.flushes != 8 || !btn_clicked {
        uart_puts("[QEMU-RISCV32] FAIL: OLED flush or button confirm mismatch\n");
        qemu_exit(false);
    }

    // 3. Verify Zero-Heap Animator + Vector Icons + Collapsible + Spring Gauge + Toast settle-to-idle!
    let mut anim = Animator::<24, 8>::new();
    let mut drawer = false;
    anim.begin_frame(0);
    let _ = render_mono_pages(
        &oled_dmg,
        64,
        Color::BLACK,
        &mut page_buf,
        &mut oled,
        |c| {
            let mut ui = Ui::new(c, oled_bounds, Theme::MONO, Input::default()).with_animator(&mut anim);
            ui.icon(IconName::Cpu, 10, Theme::MONO.text);
            ui.collapsible("SYS", &mut drawer, 14, |ui| {
                ui.label("OPEN");
            });
            ui.gauge(32, 50, "50%");
            ui.toast(false, Tone::Success, "OK", oled_bounds);
        },
    )
    .unwrap();
    if anim.is_animating() {
        uart_puts("[QEMU-RISCV32] FAIL: initial Animator mount must be settled\n");
        qemu_exit(false);
    }

    drawer = true;
    anim.begin_frame(20);
    let _ = render_mono_pages(
        &oled_dmg,
        64,
        Color::BLACK,
        &mut page_buf,
        &mut oled,
        |c| {
            let mut ui = Ui::new(c, oled_bounds, Theme::MONO, Input::default()).with_animator(&mut anim);
            ui.icon(IconName::Cpu, 10, Theme::MONO.text);
            ui.collapsible("SYS", &mut drawer, 14, |ui| {
                ui.label("OPEN");
            });
            ui.gauge(32, 90, "90%");
            ui.toast(true, Tone::Success, "OK", oled_bounds);
        },
    )
    .unwrap();
    if !anim.is_animating() {
        uart_puts("[QEMU-RISCV32] FAIL: Animator did not start transition\n");
        qemu_exit(false);
    }

    for ms in [100u32, 200, 300, 400] {
        anim.begin_frame(ms);
        let _ = render_mono_pages(
            &oled_dmg,
            64,
            Color::BLACK,
            &mut page_buf,
            &mut oled,
            |c| {
                let mut ui =
                    Ui::new(c, oled_bounds, Theme::MONO, Input::default()).with_animator(&mut anim);
                ui.icon(IconName::Cpu, 10, Theme::MONO.text);
                ui.collapsible("SYS", &mut drawer, 14, |ui| {
                    ui.label("OPEN");
                });
                ui.gauge(32, 90, "90%");
                ui.toast(true, Tone::Success, "OK", oled_bounds);
            },
        )
        .unwrap();
    }
    if anim.is_animating() {
        uart_puts("[QEMU-RISCV32] FAIL: Animator did not settle back to 0B idle\n");
        qemu_exit(false);
    }

    // 4. CJK 4-bpp AA text + DMA2D-style 2D blitter + async ST7789 DMA ping-pong pipeline
    let mut dma_drv = St7789Dma::new(
        QemuSpiDma {
            busy: false,
            dma_pixels: 0,
            bursts: 0,
        },
        NoPin,
        NoPin,
        St7789Config::catcat_284x240(),
    );
    dma_drv.init(&mut DummyDelay).unwrap();
    let dma_bounds = dma_drv.bounds();
    let mut dma_dmg = DamageList::<2>::with_bounds(dma_bounds);
    dma_dmg.push(dma_bounds);
    let mut ping = [Rgb565::BLACK; 284 * 4];
    let mut pong = [Rgb565::BLACK; 284 * 4];
    let mut dma2d = ChromArt2dSim::new(64);
    let frame = mio_embedded::frame::Frame::<48, 4096>::record(dma_bounds, |c| {
        let mut ui = Ui::new(c, dma_bounds, Theme::DARK, Input::default())
            .with_font(&FONT_CJK_15_4BPP);
        ui.col(Style::column().p(8).gap(6).bg(Theme::DARK.bg), |ui| {
            ui.text_sized("嵌入式系统", &FONT_CJK_20_4BPP, Theme::DARK.text);
            ui.badge("零堆内存", Tone::Success);
            ui.paragraph("硬件加速与双缓冲乒乓传输，动画丝滑。", Some(200));
            ui.with_scoped_font(&FONT_CJK_12_1BPP, |ui| {
                ui.label("波特律动");
            });
        });
    })
    .unwrap();
    let dma_stats = render_strips_accelerated_dma(
        &dma_dmg,
        Theme::DARK.bg,
        &mut ping,
        &mut pong,
        &mut dma2d,
        &mut dma_drv,
        |c| frame.replay(c),
    )
    .unwrap();
    let spi = dma_drv.bus_mut();
    if dma_stats.frame.flushes != 60
        || dma_stats.dma_overlapped_strips != 59
        || spi.dma_pixels != 284 * 240
        || spi.bursts != 60
        || spi.busy
        || dma_stats.accel.hw_fills == 0
        || dma_stats.accel.hw_alpha_blends == 0
    {
        uart_puts("[QEMU-RISCV32] FAIL: CJK + DMA2D + DMA ping-pong pipeline mismatch\n");
        qemu_exit(false);
    }

    // QEMU virt, single hart: read the low word before formatting the report.
    let instructions: u32;
    unsafe { core::arch::asm!("rdinstret {}", out(reg) instructions, options(nostack)) };
    let mut report = FixedText::<192>::new();
    report.push_str("instret=");
    report.push_u32(instructions);
    report.push_str(" ");
    report.push_str("[QEMU-RISCV32] PASS: ST7789 full=");
    report.push_u32(full_stats.bytes);
    report.push_str("B delta=");
    report.push_u32(delta_stats.bytes);
    report.push_str("B idle=0B | SH1106+Anim+Icons=");
    report.push_u32(oled_stats.bytes);
    report.push_str("B | CJK+DMA2D fills=");
    report.push_u32(dma_stats.accel.hw_fills);
    report.push_str(" blends=");
    report.push_u32(dma_stats.accel.hw_alpha_blends);
    report.push_str(" pingpong=");
    report.push_u32(dma_stats.dma_overlapped_strips);
    report.push_str("/");
    report.push_u32(dma_stats.frame.flushes);
    report.push_str("\n");
    uart_puts(report.as_str());

    qemu_exit(true)
}
