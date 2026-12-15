//! Real bare-metal `#![no_std]` firmware driving **波特律动 STM32C532CCT6** (`F 00001`,
//! ARM Cortex-M33 @ 48 MHz / 144 MHz HSI) + **1.3" I2C OLED** (`OLED_1.3 F 00003`, CH1116/SH1106
//! 128×64 + 3-way thumbwheel `UP`/`DN`/`OK`) using `cpui-embedded` (`128 B` stack page buffer).
//!
//! Capabilities:
//! 1. Full CPUI immediate-mode UI (`col`, `row`, `label`, `bar_framed`, `button`, `list`).
//! 2. On-device hardware FPS benchmark (`[BNCH]` button or `'b'` over `/dev/ttyACM0`) measuring
//!    400 kHz Fast-Mode vs max zero-NACK Turbo I2C across Full-Screen (1024 B), Label (120 B),
//!    and ±1px Progress Bar Delta (2 B).
//! 3. Live Hot-Reload & Desktop Simulator Hardware-in-the-Loop sync over `/dev/ttyACM0`
//!    (`!T:<title>`, `!P:<0..120>`, `!I:<0|1>`, `!A:<0|1>`, `!F:<0..3>`).

#![no_std]
#![no_main]

use core::convert::Infallible;
use core::panic::PanicInfo;
use core::ptr::{read_volatile, write_volatile};

use cpui_embedded::hal::{BitBangI2c, GpioKeypad, OledConfig, Ssd1306I2c};
use cpui_embedded::pal::{AtomicClock, EmbeddedPal, InputTracker, Pal, PalEvent, elapsed_ms};
use cpui_embedded::{
    AnimContext, Animator, ButtonVariant, Canvas, Color, DamageList, DialogAction, FONT_5X7,
    FONT_CJK_12_1BPP, FixedText, FrameStats, IRect, IconName, Input, MonoPageBuffer, MonoPageSink,
    StatusState, Style, Theme, Tone, Ui, render_mono_pages,
};
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType, InputPin, OutputPin};
use embedded_hal::i2c::I2c;

// --- STM32C532CCT6 Register Map (from ST CMSIS stm32c532xx.h) ---
const FLASH_ACR: *mut u32 = 0x4002_2000 as *mut u32;
const ICACHE_CR: *mut u32 = 0x4003_0400 as *mut u32;

const RCC_BASE: usize = 0x4402_0C00;
const RCC_CR1: *mut u32 = RCC_BASE as *mut u32;
const RCC_CFGR1: *mut u32 = (RCC_BASE + 0x01C) as *mut u32;
const RCC_AHB2ENR: *mut u32 = (RCC_BASE + 0x08C) as *mut u32;
const RCC_APB1LENR: *mut u32 = (RCC_BASE + 0x09C) as *mut u32;

const GPIOA_BASE: usize = 0x4202_0000;
const GPIOB_BASE: usize = 0x4202_0400;
const GPIOE_BASE: usize = 0x4202_1000;

const USART2_BASE: usize = 0x4000_4400;
const USART2_CR1: *mut u32 = USART2_BASE as *mut u32;
const USART2_BRR: *mut u32 = (USART2_BASE + 0x0C) as *mut u32;
const USART2_ISR: *const u32 = (USART2_BASE + 0x1C) as *const u32;
const USART2_ICR: *mut u32 = (USART2_BASE + 0x20) as *mut u32;
const USART2_RDR: *const u32 = (USART2_BASE + 0x24) as *const u32;
const USART2_TDR: *mut u32 = (USART2_BASE + 0x28) as *mut u32;

const SYST_CSR: *mut u32 = 0xE000_E010 as *mut u32;
const SYST_RVR: *mut u32 = 0xE000_E014 as *mut u32;
const SYST_CVR: *mut u32 = 0xE000_E018 as *mut u32;
const SCB_VTOR: *mut u32 = 0xE000_ED08 as *mut u32;

const SYSCLK_HZ: u32 = 144_000_000;
const TICKS_PER_US: u32 = SYSCLK_HZ / 1_000_000; // 144 ticks/us @ 144 MHz HSIS
const SYSTICK_RELOAD: u32 = (SYSCLK_HZ / 1_000) - 1; // 143_999 (1 ms @ 144 MHz)

static CLOCK: AtomicClock = AtomicClock::new(0);

#[repr(C)]
union Vector {
    ptr: *const u8,
    reset: unsafe extern "C" fn() -> !,
    handler: unsafe extern "C" fn(),
}

unsafe impl Sync for Vector {}

unsafe extern "C" {
    static _estack: u8;
    static _sidata: u32;
    static mut _sdata: u32;
    static mut _edata: u32;
    static mut _sbss: u32;
    static mut _ebss: u32;
}

#[unsafe(link_section = ".vectors")]
#[used]
static VECTOR_TABLE: [Vector; 16] = [
    Vector {
        ptr: &raw const _estack,
    },
    Vector {
        reset: Reset_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: HardFault_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: Default_Handler,
    },
    Vector {
        handler: SysTick_Handler,
    },
];

/// # Safety
/// Only the Cortex-M33 core may invoke this through the vector table; never call it from Rust.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Reset_Handler() -> ! {
    unsafe {
        let mut src = &raw const _sidata;
        let mut dst = &raw mut _sdata;
        let end = &raw mut _edata;
        while dst < end {
            write_volatile(dst, read_volatile(src));
            src = src.add(1);
            dst = dst.add(1);
        }

        let mut bss = &raw mut _sbss;
        let bss_end = &raw mut _ebss;
        while bss < bss_end {
            write_volatile(bss, 0);
            bss = bss.add(1);
        }

        write_volatile(SCB_VTOR, 0x0800_0000);
        core::arch::asm!("cpsie i", options(nomem, nostack));
    }

    firmware_main()
}

/// # Safety
/// Only the Cortex-M33 core may invoke this through the vector table; never call it from Rust.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn SysTick_Handler() {
    CLOCK.tick(1);
}

/// # Safety
/// Only the Cortex-M33 core may invoke this through the vector table; never call it from Rust.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn HardFault_Handler() {
    uart_write_str("\r\n[FAULT] HardFault!\r\n");
    loop {
        core::hint::spin_loop();
    }
}

/// # Safety
/// Only the Cortex-M33 core may invoke this through the vector table; never call it from Rust.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn Default_Handler() {
    loop {
        core::hint::spin_loop();
    }
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    uart_write_str("\r\n[PANIC] firmware halted\r\n");
    loop {
        core::hint::spin_loop();
    }
}

#[derive(Clone, Copy)]
struct Stm32Pin {
    port_base: usize,
    pin: u8,
}

impl Stm32Pin {
    const fn new(port_base: usize, pin: u8) -> Self {
        Self { port_base, pin }
    }

    fn moder(&self) -> *mut u32 {
        self.port_base as *mut u32
    }
    fn otyper(&self) -> *mut u32 {
        (self.port_base + 0x04) as *mut u32
    }
    fn ospeedr(&self) -> *mut u32 {
        (self.port_base + 0x08) as *mut u32
    }
    fn pupdr(&self) -> *mut u32 {
        (self.port_base + 0x0C) as *mut u32
    }
    fn idr(&self) -> *const u32 {
        (self.port_base + 0x10) as *const u32
    }
    fn bsrr(&self) -> *mut u32 {
        (self.port_base + 0x18) as *mut u32
    }
    fn afr(&self, idx: usize) -> *mut u32 {
        (self.port_base + 0x20 + idx * 4) as *mut u32
    }

    fn into_fast_push_pull_high(self) -> Self {
        let shift = (self.pin as u32) * 2;
        unsafe {
            write_volatile(self.bsrr(), 1u32 << self.pin);
            let otyper = read_volatile(self.otyper()) & !(1u32 << self.pin);
            write_volatile(self.otyper(), otyper);
            let ospeedr = read_volatile(self.ospeedr()) | (0b11 << shift);
            write_volatile(self.ospeedr(), ospeedr);
            let pupdr = (read_volatile(self.pupdr()) & !(0b11 << shift)) | (0b01 << shift);
            write_volatile(self.pupdr(), pupdr);
            let moder = (read_volatile(self.moder()) & !(0b11 << shift)) | (0b01 << shift);
            write_volatile(self.moder(), moder);
        }
        self
    }

    fn into_push_pull_output(self) -> Self {
        let shift = (self.pin as u32) * 2;
        unsafe {
            write_volatile(self.bsrr(), 1u32 << (self.pin + 16));
            let otyper = read_volatile(self.otyper()) & !(1u32 << self.pin);
            write_volatile(self.otyper(), otyper);
            let pupdr = read_volatile(self.pupdr()) & !(0b11 << shift);
            write_volatile(self.pupdr(), pupdr);
            let moder = (read_volatile(self.moder()) & !(0b11 << shift)) | (0b01 << shift);
            write_volatile(self.moder(), moder);
        }
        self
    }

    fn into_open_drain_pullup(self) -> Self {
        let shift = (self.pin as u32) * 2;
        unsafe {
            write_volatile(self.bsrr(), 1u32 << self.pin);
            let otyper = read_volatile(self.otyper()) | (1u32 << self.pin);
            write_volatile(self.otyper(), otyper);

            // Very High Speed (0b11) for crisp I2C Fm+ edges
            let ospeedr = read_volatile(self.ospeedr()) | (0b11 << shift);
            write_volatile(self.ospeedr(), ospeedr);

            let pupdr = (read_volatile(self.pupdr()) & !(0b11 << shift)) | (0b01 << shift);
            write_volatile(self.pupdr(), pupdr);

            let moder = (read_volatile(self.moder()) & !(0b11 << shift)) | (0b01 << shift);
            write_volatile(self.moder(), moder);
        }
        self
    }

    fn into_floating_input(self) -> Self {
        let shift = (self.pin as u32) * 2;
        unsafe {
            let moder = read_volatile(self.moder()) & !(0b11 << shift);
            write_volatile(self.moder(), moder);
            let pupdr = read_volatile(self.pupdr()) & !(0b11 << shift);
            write_volatile(self.pupdr(), pupdr);
        }
        self
    }

    fn into_input_pull(self, pull: u32) -> Self {
        let shift = (self.pin as u32) * 2;
        unsafe {
            let moder = read_volatile(self.moder()) & !(0b11 << shift);
            write_volatile(self.moder(), moder);
            let pupdr = (read_volatile(self.pupdr()) & !(0b11 << shift)) | ((pull & 0b11) << shift);
            write_volatile(self.pupdr(), pupdr);
        }
        self
    }

    fn into_af_push_pull(self, af: u32) -> Self {
        let shift = (self.pin as u32) * 2;
        let afr_idx = (self.pin / 8) as usize;
        let afr_shift = ((self.pin % 8) as u32) * 4;
        unsafe {
            let otyper = read_volatile(self.otyper()) & !(1u32 << self.pin);
            write_volatile(self.otyper(), otyper);

            let ospeedr = (read_volatile(self.ospeedr()) & !(0b11 << shift)) | (0b10 << shift);
            write_volatile(self.ospeedr(), ospeedr);

            let pupdr = (read_volatile(self.pupdr()) & !(0b11 << shift)) | (0b01 << shift);
            write_volatile(self.pupdr(), pupdr);

            let afr_val =
                (read_volatile(self.afr(afr_idx)) & !(0xF << afr_shift)) | ((af & 0xF) << afr_shift);
            write_volatile(self.afr(afr_idx), afr_val);

            let moder = (read_volatile(self.moder()) & !(0b11 << shift)) | (0b10 << shift);
            write_volatile(self.moder(), moder);
        }
        self
    }

    #[inline]
    fn read_level(&self) -> bool {
        unsafe { (read_volatile(self.idr()) & (1u32 << self.pin)) != 0 }
    }
}

impl ErrorType for Stm32Pin {
    type Error = Infallible;
}

impl OutputPin for Stm32Pin {
    #[inline]
    fn set_low(&mut self) -> Result<(), Self::Error> {
        unsafe {
            write_volatile(self.bsrr(), 1u32 << (self.pin + 16));
        }
        Ok(())
    }

    #[inline]
    fn set_high(&mut self) -> Result<(), Self::Error> {
        unsafe {
            write_volatile(self.bsrr(), 1u32 << self.pin);
        }
        Ok(())
    }
}

impl InputPin for Stm32Pin {
    #[inline]
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        Ok(self.read_level())
    }

    #[inline]
    fn is_low(&mut self) -> Result<bool, Self::Error> {
        Ok(!self.read_level())
    }
}

#[derive(Clone, Copy, Default)]
struct SysTickDelay;

impl DelayNs for SysTickDelay {
    #[inline(always)]
    fn delay_ns(&mut self, ns: u32) {
        if ns == 0 {
            return;
        }
        // Pure 32-bit arithmetic (no software u64 division!):
        // At 144 MHz, 144 / 1000 ~= 147 / 1024 (`(ns * 147) >> 10`) for sub-millisecond waits.
        if ns <= 20_000 {
            let target_ticks = ((ns * 147) >> 10).max(1);
            let reload = SYSTICK_RELOAD + 1;
            let mut elapsed = 0u32;
            let mut last = unsafe { read_volatile(SYST_CVR) & 0x00FF_FFFF };
            while elapsed < target_ticks {
                let now = unsafe { read_volatile(SYST_CVR) & 0x00FF_FFFF };
                let delta = if last >= now {
                    last - now
                } else {
                    last + reload - now
                };
                elapsed += delta;
                last = now;
            }
        } else {
            let mut rem_us = ns / 1_000;
            while rem_us > 0 {
                let chunk = rem_us.min(10);
                self.delay_ns(chunk * 1_000);
                rem_us -= chunk;
            }
        }
    }
}

/// High-resolution microsecond timestamp combining 1 ms `CLOCK` + 144 MHz `SYST_CVR`.
fn now_us() -> u64 {
    loop {
        let ms1 = cpui_embedded::Clock::now_ms(&CLOCK) as u64;
        let cvr = unsafe { read_volatile(SYST_CVR) & 0x00FF_FFFF } as u64;
        let ms2 = cpui_embedded::Clock::now_ms(&CLOCK) as u64;
        if ms1 == ms2 {
            let sub_us = ((SYSTICK_RELOAD as u64).saturating_sub(cvr)) / (TICKS_PER_US as u64);
            return ms1 * 1_000 + sub_us;
        }
    }
}

fn init_clocks_uart_systick() {
    unsafe {
        // 1. Set Flash read latency to 4 wait states before switching to 144 MHz HSIS
        let acr = (read_volatile(FLASH_ACR) & !0xF) | 4;
        write_volatile(FLASH_ACR, acr);
        while (read_volatile(FLASH_ACR) & 0xF) != 4 {}

        // 2. Enable Cortex-M33 Instruction Cache (ICACHE) for zero-wait-state loop execution
        write_volatile(ICACHE_CR, read_volatile(ICACHE_CR) | 1);

        // 3. Enable 144 MHz HSIS oscillator and switch SYSCLK to HSIS
        write_volatile(RCC_CR1, read_volatile(RCC_CR1) | 1); // HSISON
        while (read_volatile(RCC_CR1) & (1 << 4)) == 0 {} // wait HSISRDY
        let cfgr1 = (read_volatile(RCC_CFGR1) & !0x3) | 0x1; // SW = HSIS
        write_volatile(RCC_CFGR1, cfgr1);
        while ((read_volatile(RCC_CFGR1) >> 3) & 0x3) != 0x1 {} // wait SWS == HSIS

        // 4. Enable GPIOA, GPIOB, GPIOE clocks
        let ahb2 = read_volatile(RCC_AHB2ENR) | (1 << 0) | (1 << 1) | (1 << 4);
        write_volatile(RCC_AHB2ENR, ahb2);
        let _ = read_volatile(RCC_AHB2ENR);

        let apb1 = read_volatile(RCC_APB1LENR) | (1 << 17);
        write_volatile(RCC_APB1LENR, apb1);
        let _ = read_volatile(RCC_APB1LENR);

        Stm32Pin::new(GPIOA_BASE, 2).into_af_push_pull(7);
        Stm32Pin::new(GPIOA_BASE, 3).into_af_push_pull(7);

        // 144_000_000 / 115_200 = 1250 (exact 0.00% baud error!)
        write_volatile(USART2_CR1, 0);
        write_volatile(USART2_BRR, SYSCLK_HZ / 115_200);
        write_volatile(USART2_CR1, (1 << 3) | (1 << 2) | (1 << 0));

        write_volatile(SYST_CSR, 0);
        write_volatile(SYST_RVR, SYSTICK_RELOAD);
        write_volatile(SYST_CVR, 0);
        write_volatile(SYST_CSR, 0x07);
    }
}

fn uart_write_byte(b: u8) {
    unsafe {
        while (read_volatile(USART2_ISR) & (1 << 7)) == 0 {}
        write_volatile(USART2_TDR, b as u32);
    }
}

fn uart_write_str(s: &str) {
    for &b in s.as_bytes() {
        uart_write_byte(b);
    }
}

fn uart_try_read_byte() -> Option<u8> {
    unsafe {
        let isr = read_volatile(USART2_ISR);
        if (isr & (1 << 3)) != 0 {
            write_volatile(USART2_ICR, 1 << 3);
        }
        if (isr & (1 << 5)) != 0 {
            Some((read_volatile(USART2_RDR) & 0xFF) as u8)
        } else {
            None
        }
    }
}

fn i2c_bus_recover(scl: &mut Stm32Pin, sda: &mut Stm32Pin, delay: &mut SysTickDelay) {
    let _ = sda.set_high();
    let _ = scl.set_high();
    delay.delay_us(10);
    for _ in 0..9 {
        let _ = scl.set_low();
        delay.delay_us(5);
        let _ = scl.set_high();
        delay.delay_us(5);
    }
    let _ = sda.set_low();
    delay.delay_us(5);
    let _ = scl.set_high();
    delay.delay_us(5);
    let _ = sda.set_high();
    delay.delay_us(10);
}

#[derive(Clone, Copy)]
struct PinLayout {
    name: &'static str,
    sda: Stm32Pin,
    scl: Stm32Pin,
    up: Stm32Pin,
    dn: Stm32Pin,
    ok: Stm32Pin,
}

const CANDIDATE_LAYOUTS: [PinLayout; 4] = [
    PinLayout {
        name: "SDA=PB2, SCL=PA7, UP=PB10, DN=PB1, OK=PB0",
        sda: Stm32Pin::new(GPIOB_BASE, 2),
        scl: Stm32Pin::new(GPIOA_BASE, 7),
        up: Stm32Pin::new(GPIOB_BASE, 10),
        dn: Stm32Pin::new(GPIOB_BASE, 1),
        ok: Stm32Pin::new(GPIOB_BASE, 0),
    },
    PinLayout {
        name: "SDA=PB2, SCL=PA6, UP=PB10, DN=PB1, OK=PB0",
        sda: Stm32Pin::new(GPIOB_BASE, 2),
        scl: Stm32Pin::new(GPIOA_BASE, 6),
        up: Stm32Pin::new(GPIOB_BASE, 10),
        dn: Stm32Pin::new(GPIOB_BASE, 1),
        ok: Stm32Pin::new(GPIOB_BASE, 0),
    },
    PinLayout {
        name: "SDA=PB10, SCL=PB1, UP=PB0, DN=PA7, OK=PA6",
        sda: Stm32Pin::new(GPIOB_BASE, 10),
        scl: Stm32Pin::new(GPIOB_BASE, 1),
        up: Stm32Pin::new(GPIOB_BASE, 0),
        dn: Stm32Pin::new(GPIOA_BASE, 7),
        ok: Stm32Pin::new(GPIOA_BASE, 6),
    },
    PinLayout {
        name: "SDA=PB9, SCL=PB8, UP=PB7, DN=PB6, OK=PB5",
        sda: Stm32Pin::new(GPIOB_BASE, 9),
        scl: Stm32Pin::new(GPIOB_BASE, 8),
        up: Stm32Pin::new(GPIOB_BASE, 7),
        dn: Stm32Pin::new(GPIOB_BASE, 6),
        ok: Stm32Pin::new(GPIOB_BASE, 5),
    },
];

fn probe_oled_layout(delay: &mut SysTickDelay) -> Option<(PinLayout, u8)> {
    for layout in CANDIDATE_LAYOUTS {
        let mut scl = layout.scl.into_open_drain_pullup();
        let mut sda = layout.sda.into_open_drain_pullup();
        delay.delay_us(50);
        if scl.read_level() && sda.read_level() {
            i2c_bus_recover(&mut scl, &mut sda, delay);
            let mut i2c = BitBangI2c::fast_mode_400khz(scl, sda, *delay);
            for addr in [0x3Cu8, 0x3Du8] {
                // Verify both address and command byte ACK (`0x00, 0xA4` = Display Resume)
                if i2c.write(addr, &[0x00, 0xA4]).is_ok() {
                    return Some((layout, addr));
                }
            }
            let (scl_back, sda_back, _) = i2c.into_parts();
            let _ = scl_back.into_floating_input();
            let _ = sda_back.into_floating_input();
        } else {
            let _ = scl.into_floating_input();
            let _ = sda.into_floating_input();
        }
    }
    None
}

const OLED_LIST_ITEMS_EN: [&str; 6] = [
    "1.STM32C532 144MHz",
    "2.SH1106 0x3D 94FPS",
    "3.CPUI v0.3 Animator",
    "4.298 Vector Icons",
    "5.128B Stack / 0Heap",
    "6.Smooth Glide List",
];

const OLED_LIST_ITEMS_ZH: [&str; 6] = [
    "1.波特律动 144MHz",
    "2.零堆内存 丝滑动画",
    "3.多字号抗锯齿中文",
    "4.双缓冲乒乓加速",
    "5.可视化拖拽设计器",
    "6.矢量图标库已就绪",
];

#[derive(Clone, Copy)]
struct AppState {
    custom_title: FixedText<20>,
    tab: usize,
    seg_mode: usize,
    bus_sel: usize,
    page_idx: usize,
    progress_px: u32,
    slider_val: i32,
    gauge_pct: u8,
    radio_mode: u8,
    zh_mode: bool,
    anim_on: bool,
    auto_run: bool,
    turbo_fps: bool,
    inverted: bool,
    drawer_open: bool,
    tree_open: bool,
    toast_open: bool,
    dialog_open: bool,
    selected_row: usize,
    scroll_row: usize,
    button_hits: u32,
    last_flush_bytes: u32,
    live_fps: u32,
    full_max_fps: u32,
    bar_max_fps: u32,
    wave_phase: u32,
    i2c_addr: u8,
}

#[derive(Clone, Copy)]
struct SceneOut {
    hdr_rect: IRect,
    bar_rect: IRect,
    focusable_count: usize,
    next: AppState,
    ran_bench: bool,
    mutated: bool,
}

fn draw_c532_oled<C: Canvas + ?Sized>(
    canvas: &mut C,
    screen: IRect,
    state: &AppState,
    anim: Option<&mut (dyn AnimContext + 'static)>,
    input: Input,
    focus_idx: usize,
    adjust_delta: i32,
) -> SceneOut {
    let theme = if state.inverted {
        Theme::MONO_LIGHT
    } else {
        Theme::MONO
    };

    let mut out = SceneOut {
        hdr_rect: IRect::EMPTY,
        bar_rect: IRect::EMPTY,
        focusable_count: 0,
        next: *state,
        ran_bench: false,
        mutated: false,
    };

    let mut ui = Ui::new(canvas, screen, theme, input)
        .with_focus(focus_idx)
        .with_adjust(adjust_delta);
    if state.zh_mode {
        ui = ui.with_font(&FONT_CJK_12_1BPP);
    }
    if let Some(a) = anim {
        ui = ui.with_animator(a);
    }

    let zh = state.zh_mode;

    // Zero outer border padding on 128x64 OLED so every single row fits inside y = 0..64 unclipped!
    ui.col(Style::new().gap(1).bg(theme.bg), |ui| {
        // y = 0..13 (zh) or 0..11 (en): Top CPUI 4-Tab Bar with gliding 2px underline!
        let tab_titles: [&str; 4] = if zh {
            ["主页", "控制", "树形", "表盘"]
        } else {
            ["DASH", "CTRL", "TREE", "DIAL"]
        };
        let tab_h = if zh { 13 } else { 11 };
        if ui
            .tabs(&tab_titles, &mut out.next.tab, 128, tab_h)
            .changed()
        {
            out.mutated = true;
        }

        match state.tab {
            0 => {
                // Row 1: Vector Icons + Live Telemetry Header (`y = 14..26` in zh = 12px)
                let hdr_h = if zh { 12 } else { 10 };
                out.hdr_rect = ui.row(Style::row().gap(2).h(hdr_h), |ui| {
                    ui.icon(IconName::Cpu, 10, theme.text);
                    if zh && state.custom_title.is_empty() {
                        ui.label("波特律动");
                        ui.with_scoped_font(&FONT_5X7, |ui| {
                            let mut fps_t = FixedText::<16>::new();
                            fps_t.push_u32(state.live_fps);
                            fps_t.push_str("FPS");
                            ui.label(fps_t.as_str());
                        });
                    } else {
                        ui.with_scoped_font(&FONT_5X7, |ui| {
                            let mut hdr = FixedText::<22>::new();
                            if !state.custom_title.is_empty() {
                                hdr.push_str(state.custom_title.as_str());
                            } else {
                                hdr.push_str("FPS:");
                                hdr.push_u32(state.live_fps);
                                hdr.push_str(" ");
                                hdr.push_u32(state.last_flush_bytes);
                                hdr.push_str("B 0x");
                                hdr.push_hex_u32(state.i2c_addr as u32, 2);
                            }
                            ui.label(hdr.as_str());
                        });
                    }
                    ui.icon(IconName::Wifi, 10, theme.text);
                });

                // Row 2 (`y = 27..39` in zh = 12px): Gliding Segmented + Bench + [中/EN] or [NXT]!
                // EN mode needs 14px so the 12px `中文` toggle label clears the 1px button border.
                let seg_h = if zh { 12 } else { 14 };
                ui.row(Style::row().gap(1).h(seg_h), |ui| {
                    let seg_labels: [&str; 3] = if zh {
                        ["自动", "极速", "通知"]
                    } else {
                        ["AUTO", "MAX", "TST"]
                    };
                    if ui
                        .segmented(&seg_labels, &mut out.next.seg_mode, 84, seg_h)
                        .changed()
                    {
                        out.next.auto_run = out.next.seg_mode == 0 || out.next.seg_mode == 1;
                        out.next.turbo_fps = out.next.seg_mode >= 1;
                        out.next.toast_open = out.next.seg_mode == 2;
                        out.mutated = true;
                    }
                    if ui
                        .icon_button(
                            IconName::Rocket,
                            "",
                            ButtonVariant::Primary,
                            Style::new().w(15).h(seg_h),
                        )
                        .clicked()
                    {
                        out.ran_bench = true;
                    }
                    let lang_lbl = if zh { "EN" } else { "中文" };
                    if !zh {
                        ui.set_font(&FONT_CJK_12_1BPP);
                    } else {
                        ui.set_font(&FONT_5X7);
                    }
                    if ui.button(lang_lbl, Style::new().w(27).h(seg_h)).clicked() {
                        out.next.zh_mode = !state.zh_mode;
                        out.mutated = true;
                    }
                    if zh {
                        ui.set_font(&FONT_CJK_12_1BPP);
                    } else {
                        ui.set_font(&FONT_5X7);
                    }
                });

                // Row 3 (`y = 40..47` in zh = 7px, 100% INSIDE OLED PAGE 5 `40..47` -> 1-Byte 6,500+ FPS delta!):
                out.bar_rect = ui.bar_framed(128, 7, state.progress_px, theme.border).rect;

                // Row 4 (`y = 48..63` in zh = 15px): Smooth pixel-gliding virtualized List!
                if zh {
                    let (_, hit) = ui.list(
                        &OLED_LIST_ITEMS_ZH,
                        state.selected_row % OLED_LIST_ITEMS_ZH.len(),
                        state.selected_row % OLED_LIST_ITEMS_ZH.len(),
                        1,
                        15,
                        Some(128),
                    );
                    if hit.is_some() {
                        out.next.selected_row = (state.selected_row + 1) % OLED_LIST_ITEMS_ZH.len();
                        out.mutated = true;
                    }
                } else {
                    let (_, hit) = ui.list(
                        &OLED_LIST_ITEMS_EN,
                        state.scroll_row,
                        state.selected_row,
                        2,
                        8,
                        Some(128),
                    );
                    if let Some(idx) = hit {
                        out.next.selected_row = idx;
                        out.mutated = true;
                    }
                }
            }
            1 => {
                ui.row(Style::row().gap(3).h(if zh { 14 } else { 11 }), |ui| {
                    if ui
                        .switch(if zh { "动画" } else { "ANIM" }, &mut out.next.anim_on)
                        .changed()
                    {
                        out.mutated = true;
                    }
                    if ui
                        .checkbox(if zh { "反色" } else { "INV" }, &mut out.next.inverted)
                        .changed()
                    {
                        out.mutated = true;
                    }
                    ui.with_scoped_font(&FONT_5X7, |ui| {
                        ui.avatar(
                            "QT",
                            if state.anim_on {
                                StatusState::Online
                            } else {
                                StatusState::Offline
                            },
                        );
                    });
                });

                ui.row(Style::row().gap(3).h(11), |ui| {
                    ui.icon(IconName::Settings, 10, theme.text);
                    if ui.slider(115, &mut out.next.slider_val, 0..=126).changed() {
                        out.next.progress_px = out.next.slider_val as u32;
                        out.next.gauge_pct = ((out.next.slider_val * 100) / 126) as u8;
                        out.mutated = true;
                    }
                });

                let bus_opts: [&str; 3] = if zh {
                    ["标准", "高速", "极速"]
                } else {
                    ["I2C 400K", "FM+ 1.5M", "TURBO MAX"]
                };
                if ui
                    .select(
                        if zh { "总线" } else { "BUS" },
                        &bus_opts,
                        &mut out.next.bus_sel,
                        128,
                    )
                    .changed()
                {
                    out.next.turbo_fps = out.next.bus_sel >= 1;
                    out.mutated = true;
                }

                ui.with_scoped_font(&FONT_5X7, |ui| {
                    if ui.pagination(&mut out.next.page_idx, 5, 128).changed() {
                        out.mutated = true;
                    }
                });
            }
            2 => {
                let drw_title = if zh { "系统设置抽屉" } else { "SYS DRAWER" };
                if ui
                    .collapsible(drw_title, &mut out.next.drawer_open, 15, |ui| {
                        ui.row(Style::row().gap(4).h(13), |ui| {
                            if ui
                                .radio(
                                    if zh { "标准" } else { "400K" },
                                    &mut out.next.radio_mode,
                                    0,
                                )
                                .changed()
                            {
                                out.next.turbo_fps = false;
                                out.mutated = true;
                            }
                            if ui
                                .radio(
                                    if zh { "极速" } else { "MAX" },
                                    &mut out.next.radio_mode,
                                    1,
                                )
                                .changed()
                            {
                                out.next.turbo_fps = true;
                                out.mutated = true;
                            }
                        });
                    })
                    .changed()
                {
                    out.mutated = true;
                }

                ui.row(Style::row().gap(2).h(14), |ui| {
                    ui.col(Style::new().w(78).h(14), |ui| {
                        if ui
                            .tree_item(
                                0,
                                if zh { "渲染核" } else { "cpui" },
                                true,
                                &mut out.next.tree_open,
                                false,
                            )
                            .changed()
                        {
                            out.mutated = true;
                        }
                    });
                    if ui
                        .icon_button(
                            IconName::FloatingWindow,
                            if zh { "弹窗" } else { "DLG" },
                            ButtonVariant::Primary,
                            Style::new().w(48).h(14),
                        )
                        .clicked()
                    {
                        out.next.dialog_open = true;
                        out.mutated = true;
                    }
                });
            }
            _ => {
                ui.row(Style::row().gap(4).h(36), |ui| {
                    let mut pct_txt = FixedText::<8>::new();
                    pct_txt.push_u32(state.gauge_pct as u32);
                    pct_txt.push_str("%");
                    ui.with_scoped_font(&FONT_5X7, |ui| {
                        ui.gauge(36, state.gauge_pct, pct_txt.as_str());
                    });

                    ui.col(Style::new().w(88).h(36).gap(2), |ui| {
                        ui.row(Style::row().gap(2).h(13), |ui| {
                            let angle = ((state.wave_phase * 24) % 360) as f32;
                            ui.icon_rotated(IconName::Loader, 10, angle, theme.text);
                            ui.with_scoped_font(&FONT_5X7, |ui| {
                                if ui
                                    .button_variant(
                                        "+25%",
                                        ButtonVariant::Primary,
                                        Style::new().w(34).h(12),
                                    )
                                    .clicked()
                                {
                                    out.next.gauge_pct = match state.gauge_pct {
                                        0..=24 => 35,
                                        25..=49 => 65,
                                        50..=79 => 95,
                                        _ => 15,
                                    };
                                    out.mutated = true;
                                }
                            });
                            if ui
                                .button(
                                    if zh { "通知" } else { "TST" },
                                    Style::new().w(36).h(13),
                                )
                                .clicked()
                            {
                                out.next.toast_open = !state.toast_open;
                                out.mutated = true;
                            }
                        });
                        ui.skeleton(88, 8, state.wave_phase);
                        let phase = state.wave_phase as i32;
                        ui.canvas_area(88, 11, |c, r, th| {
                            c.stroke_rect(r, 1, th.border);
                            let mid_y = r.y0 + r.height() / 2;
                            for dx in 1..(r.width() - 1) {
                                let t = (dx * 2 + phase * 3).rem_euclid(18);
                                let tri = if t < 9 { t - 4 } else { 13 - t };
                                let py = (mid_y + tri).clamp(r.y0 + 1, r.y1 - 2);
                                c.set_pixel(r.x0 + dx, py, th.accent);
                            }
                        });
                    });
                });

                ui.row(Style::row().gap(3).h(13), |ui| {
                    ui.badge(if zh { "零堆" } else { "0HEAP" }, Tone::Success);
                    ui.with_scoped_font(&FONT_5X7, |ui| {
                        let mut f_txt = FixedText::<18>::new();
                        f_txt.push_u32(state.full_max_fps);
                        f_txt.push_str("/");
                        f_txt.push_u32(state.bar_max_fps);
                        f_txt.push_str("FPS");
                        ui.label(f_txt.as_str());
                    });
                });
            }
        }
    });

    // Floating spring-animated Chinese/English Toast & Modal Dialog overlays!
    ui.toast(
        state.toast_open,
        Tone::Success,
        if zh {
            "中文动画同步成功！"
        } else {
            "CPUI 0.3 ANIM OK"
        },
        screen,
    );
    let dlg_act = ui.dialog(
        &mut out.next.dialog_open,
        if zh { "确认保存配置？" } else { "CPUI 0.3 MODAL" },
        if zh { "零堆内存渲染引擎" } else { "144MHz Zero-Heap" },
        screen,
    );
    if dlg_act != DialogAction::None {
        out.next.toast_open = dlg_act == DialogAction::Confirmed;
        out.mutated = true;
    }

    out.focusable_count = ui.focusable_count();
    out
}

type OledDriver = Ssd1306I2c<BitBangI2c<Stm32Pin, Stm32Pin, SysTickDelay>>;

/// Calibrates the fastest zero-NACK I2C half-period and measures real end-to-end silicon FPS!
fn run_hardware_fps_benchmark(
    oled: &mut OledDriver,
    screen: IRect,
    state: &mut AppState,
    focus_idx: usize,
) -> u32 {
    uart_write_str("\r\n================ REAL SILICON FPS BENCHMARK ================\r\n");
    let mut page_buf = [0u8; 128];

    // Raise OLED internal oscillator to max (~200+ Hz glass scan) for tear-free high-FPS test
    let _ = oled.set_display_clock(0xF0);

    // 1. Auto-calibrate fastest 100%-ACK open-drain half-period on the physical DuPont wiring
    let mut best_half_ns = 1250u32;
    for candidate_ns in [1250u32, 500, 250, 100, 0] {
        oled.bus_mut().set_half_period_ns(candidate_ns);
        let mut dmg = DamageList::<2>::with_bounds(screen);
        dmg.push(screen);
        let ok = render_mono_pages(&dmg, 64, Color::BLACK, &mut page_buf, oled, |c| {
            let _ = draw_c532_oled(c, screen, state, None, Input::default(), focus_idx, 0);
        })
        .is_ok();
        if ok {
            best_half_ns = candidate_ns;
        } else {
            let mut d = SysTickDelay;
            oled.bus_mut().set_half_period_ns(1250);
            d.delay_ms(2);
            break;
        }
    }

    // 2. Measure at 400 kHz Standard Fast-Mode (`half_period_ns = 1250`) AND Max ACKed Turbo Mode
    for &(label, half_ns) in &[
        ("400kHz Fast-Mode", 1250u32),
        ("Max Zero-NACK Turbo", best_half_ns),
    ] {
        oled.bus_mut().set_half_period_ns(half_ns);

        // Workload A: Full 128x64 UI redraw (1024 B/frame, 8 pages)
        let mut full_dmg = DamageList::<2>::with_bounds(screen);
        full_dmg.push(screen);
        let mut bar_rect = IRect::EMPTY;
        let mut hdr_rect = IRect::EMPTY;
        let full_frames = 40u32;
        let t0 = now_us();
        for i in 0..full_frames {
            state.progress_px = (i * 3) % 122;
            let _ = render_mono_pages(&full_dmg, 64, Color::BLACK, &mut page_buf, oled, |c| {
                let s = draw_c532_oled(c, screen, state, None, Input::default(), focus_idx, 0);
                bar_rect = s.bar_rect;
                hdr_rect = s.hdr_rect;
            });
        }
        let full_us = (now_us() - t0).max(1);
        let full_fps = ((full_frames as u64) * 1_000_000 / full_us) as u32;

        // Workload B: Header label counter update (1-2 pages, ~96 B/frame)
        let mut lbl_dmg = DamageList::<2>::with_bounds(screen);
        lbl_dmg.push(IRect::new(hdr_rect.x0, hdr_rect.y0, 96, hdr_rect.height()));
        let lbl_frames = 120u32;
        let t1 = now_us();
        for i in 0..lbl_frames {
            state.live_fps = 100 + i;
            let _ = render_mono_pages(&lbl_dmg, 64, Color::BLACK, &mut page_buf, oled, |c| {
                let _ = draw_c532_oled(c, screen, state, None, Input::default(), focus_idx, 0);
            });
        }
        let lbl_us = (now_us() - t1).max(1);
        let lbl_fps = ((lbl_frames as u64) * 1_000_000 / lbl_us) as u32;

        // Workload C: Progress bar +-1px delta (`IRect::bar_damage`, 1-2 pages x 1 byte!)
        let bar_frames = 240u32;
        let mut prev = 0u32;
        let mut dir = 1i32;
        let mut last_bar_bytes = 0u32;
        let t2 = now_us();
        for _ in 0..bar_frames {
            let next_i = prev as i32 + dir;
            let next = if next_i >= 120 {
                dir = -1;
                120
            } else if next_i <= 0 {
                dir = 1;
                0
            } else {
                next_i as u32
            };
            state.progress_px = next;
            let mut bd = DamageList::<2>::with_bounds(screen);
            if let Some(r) = bar_rect.bar_damage(prev, next) {
                bd.push(r);
            }
            if let Ok(st) = render_mono_pages(&bd, 64, Color::BLACK, &mut page_buf, oled, |c| {
                let _ = draw_c532_oled(c, screen, state, None, Input::default(), focus_idx, 0);
            }) {
                last_bar_bytes = st.bytes;
            }
            prev = next;
        }
        let bar_us = (now_us() - t2).max(1);
        let bar_fps = ((bar_frames as u64) * 1_000_000 / bar_us) as u32;

        if half_ns == best_half_ns {
            state.full_max_fps = full_fps;
            state.bar_max_fps = bar_fps;
            state.live_fps = full_fps;
        }

        let mut line = FixedText::<128>::new();
        line.push_str("[BENCH ");
        line.push_str(label);
        line.push_str(" half=");
        line.push_u32(half_ns);
        line.push_str("ns] Full(1024B)=");
        line.push_u32(full_fps);
        line.push_str(" FPS (");
        line.push_u32((full_us / full_frames as u64) as u32);
        line.push_str("us) | Label=");
        line.push_u32(lbl_fps);
        line.push_str(" FPS | +1px Bar(");
        line.push_u32(last_bar_bytes);
        line.push_str("B)=");
        line.push_u32(bar_fps);
        line.push_str(" FPS (");
        line.push_u32((bar_us / bar_frames as u64) as u32);
        line.push_str("us)\r\n");
        uart_write_str(line.as_str());
    }
    uart_write_str("============================================================\r\n");
    best_half_ns
}

fn dump_ascii_preview(
    screen: IRect,
    state: &AppState,
    anim: &mut Animator<40, 12>,
    focus_idx: usize,
    raw_hex: bool,
) {
    struct AsciiDumpSink {
        page_buf_copy: [u8; 128],
    }
    impl MonoPageSink for AsciiDumpSink {
        type Error = Infallible;
        fn flush_page(&mut self, _page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
            let start = x0 as usize;
            self.page_buf_copy[start..start + bytes.len()].copy_from_slice(bytes);
            Ok(())
        }
    }

    if raw_hex {
        // Lossless dump: one `RAW <page> <256 hex chars>` line per SH1106 page (LSB = top row).
        uart_write_str("\r\n+--- OLED 128x64 RAW PAGES ---+\r\n");
    } else {
        uart_write_str("\r\n+--- OLED 128x64 LIVE MIRROR (64x32 2x2 blocks) ---+\r\n");
    }
    let mut page_buf = [0u8; 128];
    let mut sink = AsciiDumpSink {
        page_buf_copy: [0u8; 128],
    };
    let clear = if state.inverted {
        Color::WHITE
    } else {
        Color::BLACK
    };

    for page in 0..8u8 {
        let page_rect = IRect::new(0, (page as i32) * 8, 128, 8);
        let mut dmg = DamageList::<1>::new();
        dmg.push(page_rect);
        let _ = render_mono_pages(
            &dmg,
            64,
            clear,
            &mut page_buf,
            &mut sink,
            |c: &mut MonoPageBuffer<'_>| {
                let _ = draw_c532_oled(
                    c,
                    screen,
                    state,
                    Some(anim),
                    Input::default(),
                    focus_idx,
                    0,
                );
            },
        );
        if raw_hex {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            uart_write_str("RAW ");
            uart_write_byte(b'0' + page);
            uart_write_byte(b' ');
            for &b in &sink.page_buf_copy {
                uart_write_byte(HEX[(b >> 4) as usize]);
                uart_write_byte(HEX[(b & 0xF) as usize]);
            }
            uart_write_str("\r\n");
            continue;
        }
        for pair in 0..4usize {
            uart_write_byte(b'|');
            let y_top = pair * 2;
            let y_bot = y_top + 1;
            for bx in 0..64usize {
                let c0 = sink.page_buf_copy[bx * 2];
                let c1 = sink.page_buf_copy[bx * 2 + 1];
                let top_on = ((c0 >> y_top) & 1) != 0 || ((c1 >> y_top) & 1) != 0;
                let bot_on = ((c0 >> y_bot) & 1) != 0 || ((c1 >> y_bot) & 1) != 0;
                let ch = match (top_on, bot_on) {
                    (true, true) => b'#',
                    (true, false) => b'^',
                    (false, true) => b'_',
                    (false, false) => b' ',
                };
                uart_write_byte(ch);
            }
            uart_write_str("|\r\n");
        }
    }
    uart_write_str("+----------------------------------------------------------------+\r\n");
}

fn parse_u32_ascii(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    let mut val = 0u32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        val = val.saturating_mul(10).saturating_add((b - b'0') as u32);
    }
    Some(val)
}

/// Parses Desktop Simulator Hot-Reload packets (`!T:HELLO`, `!P:80`, `!I:1`, `!A:0`, `!M:0..3`).
fn apply_hot_sync_command(cmd: &[u8], state: &mut AppState) -> bool {
    if cmd.len() < 3 || cmd[0] != b'!' || cmd[2] != b':' {
        return false;
    }
    let arg = &cmd[3..];
    match cmd[1] {
        b'T' => {
            state.custom_title.clear();
            if let Ok(s) = core::str::from_utf8(arg) {
                state.custom_title.push_str(s);
            }
            true
        }
        b'P' => {
            if let Some(v) = parse_u32_ascii(arg) {
                state.progress_px = v.min(126);
                return true;
            }
            false
        }
        b'I' => {
            if let Some(v) = parse_u32_ascii(arg) {
                state.inverted = v != 0;
                return true;
            }
            false
        }
        b'A' => {
            if let Some(v) = parse_u32_ascii(arg) {
                state.auto_run = v != 0;
                return true;
            }
            false
        }
        b'M' => {
            if let Some(v) = parse_u32_ascii(arg) {
                state.tab = (v as usize).min(3);
                return true;
            }
            false
        }
        _ => false
    }
}

fn log_stats(prefix: &str, stats: FrameStats, i2c_ok: bool) {
    let mut line = FixedText::<96>::new();
    line.push_str(prefix);
    line.push_str(" flushes=");
    line.push_u32(stats.flushes);
    line.push_str(" bytes=");
    line.push_u32(stats.bytes);
    line.push_str(if i2c_ok { " i2c=ACK\r\n" } else { " i2c=ERR\r\n" });
    uart_write_str(line.as_str());
}

fn firmware_main() -> ! {
    init_clocks_uart_systick();
    let mut delay = SysTickDelay;
    let mut led_blue = Stm32Pin::new(GPIOE_BASE, 2).into_push_pull_output();
    let _ = led_blue.set_high();
    delay.delay_ms(40);

    uart_write_str("\r\n========================================================\r\n");
    uart_write_str(" cpui-embedded v0.3 // STM32C532 + CPUI ANIMATED WIDGETS\r\n");
    uart_write_str("========================================================\r\n");

    let mut wait_ticks = 0u32;
    let (layout, detected_addr) = loop {
        if let Some(found) = probe_oled_layout(&mut delay) {
            break found;
        }
        let phase = wait_ticks % 8;
        if phase == 0 || phase == 2 {
            let _ = led_blue.set_high();
        } else {
            let _ = led_blue.set_low();
        }
        wait_ticks = wait_ticks.wrapping_add(1);
        if wait_ticks.is_multiple_of(16) {
            uart_write_str("[WAIT] Probing OLED I2C on (SDA=PB2, SCL=PA7) or J2...\r\n");
        }
        delay.delay_ms(125);
    };

    let _ = led_blue.set_high();
    {
        let mut msg = FixedText::<96>::new();
        msg.push_str("[I2C] OLED ACK at 0x");
        msg.push_hex_u32(detected_addr as u32, 2);
        msg.push_str(" on ");
        msg.push_str(layout.name);
        msg.push_str("\r\n");
        uart_write_str(msg.as_str());
    }

    let scl = layout.scl.into_fast_push_pull_high();
    let sda = layout.sda.into_open_drain_pullup();
    let i2c = BitBangI2c::fast_mode_400khz(scl, sda, delay).with_clock_stretch(false);

    let mut pin_up = layout.up.into_input_pull(0b01);
    let mut pin_dn = layout.dn.into_input_pull(0b01);
    let mut pin_ok = layout.ok.into_input_pull(0b01);
    delay.delay_ms(2);

    let up_hi = pin_up.read_level();
    let dn_hi = pin_dn.read_level();
    let ok_hi = pin_ok.read_level();
    let active_low = up_hi && dn_hi && ok_hi;
    if !active_low {
        pin_up = pin_up.into_input_pull(0b10);
        pin_dn = pin_dn.into_input_pull(0b10);
        pin_ok = pin_ok.into_input_pull(0b10);
        delay.delay_ms(1);
    }

    let mut oled_cfg = OledConfig::sh1106_128x64();
    oled_cfg.i2c_addr = detected_addr;
    let mut oled = Ssd1306I2c::new(i2c, oled_cfg);
    let _ = oled.init();

    let keypad = if active_low {
        GpioKeypad::new_active_low(pin_dn, pin_up, pin_ok)
    } else {
        GpioKeypad::new_active_high(pin_dn, pin_up, pin_ok)
    };

    let screen = oled.bounds();
    let mut state = AppState {
        custom_title: FixedText::new(),
        tab: 0,
        seg_mode: 1,
        bus_sel: 2,
        page_idx: 0,
        progress_px: 64,
        slider_val: 72,
        gauge_pct: 76,
        radio_mode: 1,
        zh_mode: true,
        anim_on: true,
        auto_run: true,
        turbo_fps: true,
        inverted: false,
        drawer_open: false,
        tree_open: true,
        toast_open: false,
        dialog_open: false,
        selected_row: 0,
        scroll_row: 0,
        button_hits: 0,
        last_flush_bytes: 1024,
        live_fps: 0,
        full_max_fps: 0,
        bar_max_fps: 0,
        wave_phase: 0,
        i2c_addr: detected_addr,
    };

    // Run real-silicon FPS benchmark right on boot and lock onto max zero-NACK speed!
    let turbo_half_ns = run_hardware_fps_benchmark(&mut oled, screen, &mut state, 0);
    oled.bus_mut().set_half_period_ns(turbo_half_ns);

    let mut pal = EmbeddedPal::new(screen, oled, keypad, &CLOCK);
    let mut tracker = InputTracker::new();
    let mut animator = Animator::<40, 12>::new();

    let mut page_buf = [0u8; 128];
    let mut damage = DamageList::<12>::with_bounds(screen);

    animator.begin_frame(pal.now_ms());
    damage.push(screen);
    let mut last_scene = SceneOut {
        hdr_rect: IRect::EMPTY,
        bar_rect: IRect::EMPTY,
        focusable_count: 8,
        next: state,
        ran_bench: false,
        mutated: false,
    };
    if let Ok(stats) = render_mono_pages(
        &damage,
        64,
        Color::BLACK,
        &mut page_buf,
        pal.display(),
        |canvas| {
            last_scene = draw_c532_oled(
                canvas,
                screen,
                &state,
                Some(&mut animator),
                Input::default(),
                0,
                0,
            );
        },
    ) {
        state.last_flush_bytes = stats.bytes;
        log_stats("[FRAME:INIT]", stats, true);
    }
    tracker.sync_focusable_count(last_scene.focusable_count);
    damage.clear();

    uart_write_str(
        "[READY] Keys: 1/2/3/4 tabs | u/d/o/+/- | n=list | t=toast | c=drawer | m=dialog | g=gauge | b=bench | p=mirror\r\n",
    );

    let mut last_keypad_ms = pal.now_ms();
    let mut last_anim_ms = last_keypad_ms;
    let mut last_led_ms = last_keypad_ms;
    let mut fps_window_ms = last_keypad_ms;
    let mut fps_frames = 0u32;
    let mut led_on = true;
    let mut sweep_dir: i32 = 1;
    let mut prev_was_animating = false;

    let mut cmd_buf = [0u8; 40];
    let mut cmd_len = 0usize;
    let mut in_cmd_line = false;

    loop {
        let now = pal.now_ms();
        if elapsed_ms(now, last_led_ms) >= 500 {
            last_led_ms = now;
            led_on = !led_on;
            if led_on {
                let _ = led_blue.set_high();
            } else {
                let _ = led_blue.set_low();
            }
        }

        if !state.turbo_fps && elapsed_ms(now, last_anim_ms) < 15 {
            continue;
        }

        let mut frame = cpui_embedded::FrameInput::default();
        if elapsed_ms(now, last_keypad_ms) >= 15 {
            last_keypad_ms = now;
            if let Ok(polled) = tracker.poll_frame(&mut pal) {
                frame = polled;
            }
        } else {
            frame.focus_index = tracker.focus_index();
        }

        let mut hot_synced = false;
        let mut trigger_bench = false;

        while let Some(b) = uart_try_read_byte() {
            if in_cmd_line {
                if b == b'\n' || b == b'\r' {
                    if apply_hot_sync_command(&cmd_buf[..cmd_len], &mut state) {
                        hot_synced = true;
                    }
                    cmd_len = 0;
                    in_cmd_line = false;
                } else if cmd_len < cmd_buf.len() {
                    cmd_buf[cmd_len] = b;
                    cmd_len += 1;
                }
            } else if b == b'!' {
                in_cmd_line = true;
                cmd_buf[0] = b'!';
                cmd_len = 1;
            } else {
                match b {
                    b'd' | b's' => tracker.apply_event(PalEvent::FocusNext, &mut frame),
                    b'u' | b'w' => tracker.apply_event(PalEvent::FocusPrev, &mut frame),
                    b'o' | b'\r' | b' ' => tracker.apply_event(PalEvent::Confirm, &mut frame),
                    b'+' => tracker.apply_event(PalEvent::Adjust(4), &mut frame),
                    b'-' => tracker.apply_event(PalEvent::Adjust(-4), &mut frame),
                    b'1' => {
                        state.tab = 0;
                        hot_synced = true;
                    }
                    b'2' => {
                        state.tab = 1;
                        hot_synced = true;
                    }
                    b'3' => {
                        state.tab = 2;
                        hot_synced = true;
                    }
                    b'4' => {
                        state.tab = 3;
                        hot_synced = true;
                    }
                    b'n' => {
                        let next_sel = (state.selected_row + 1) % OLED_LIST_ITEMS_EN.len();
                        state.selected_row = next_sel;
                        state.scroll_row =
                            next_sel.saturating_sub(1).min(OLED_LIST_ITEMS_EN.len() - 2);
                        hot_synced = true;
                    }
                    b'z' => {
                        state.zh_mode = !state.zh_mode;
                        hot_synced = true;
                    }
                    b't' => {
                        state.toast_open = !state.toast_open;
                        hot_synced = true;
                    }
                    b'c' => {
                        state.drawer_open = !state.drawer_open;
                        hot_synced = true;
                    }
                    b'm' => {
                        state.dialog_open = !state.dialog_open;
                        hot_synced = true;
                    }
                    b'g' => {
                        state.gauge_pct = match state.gauge_pct {
                            0..=24 => 40,
                            25..=54 => 75,
                            55..=84 => 98,
                            _ => 18,
                        };
                        hot_synced = true;
                    }
                    b'b' => trigger_bench = true,
                    b'p' => dump_ascii_preview(
                        screen,
                        &state,
                        &mut animator,
                        tracker.focus_index(),
                        false,
                    ),
                    b'P' => dump_ascii_preview(
                        screen,
                        &state,
                        &mut animator,
                        tracker.focus_index(),
                        true,
                    ),
                    _ => {}
                }
            }
        }

        let mut full_dirty = hot_synced;
        let mut hdr_dirty = false;
        let old_progress = state.progress_px;

        if frame.interacted {
            state.button_hits = state.button_hits.wrapping_add(1);
            full_dirty = true;
        }

        if state.tab == 3 && elapsed_ms(now, last_anim_ms) >= 32 {
            last_anim_ms = now;
            state.wave_phase = state.wave_phase.wrapping_add(1);
            full_dirty = true;
        } else if state.tab == 0 {
            if frame.adjust_delta != 0 {
                let next = (state.progress_px as i32 + frame.adjust_delta).clamp(0, 126) as u32;
                state.progress_px = next;
            } else if state.auto_run && (state.turbo_fps || elapsed_ms(now, last_anim_ms) >= 16) {
                last_anim_ms = now;
                let mut next = state.progress_px as i32 + sweep_dir;
                if next >= 126 {
                    next = 126;
                    sweep_dir = -1;
                } else if next <= 0 {
                    next = 0;
                    sweep_dir = 1;
                }
                state.progress_px = next as u32;
            }
        }

        if elapsed_ms(now, fps_window_ms) >= 500 {
            let dt = elapsed_ms(now, fps_window_ms).max(1);
            state.live_fps = fps_frames.saturating_mul(1_000) / dt;
            fps_frames = 0;
            fps_window_ms = now;
            if state.tab == 0 && state.custom_title.is_empty() {
                hdr_dirty = true;
            }
        }

        damage.clear();
        // Collect dirty rects from widgets still mid-transition BEFORE `begin_frame` clears them!
        if animator.is_animating() && elapsed_ms(now, last_anim_ms) >= 12 {
            last_anim_ms = now;
            if state.tab == 2 {
                // Collapsible pushes siblings below it vertically, so refresh full 128x64 column cleanly
                damage.push(screen);
            } else {
                animator.collect_damage(&mut damage);
            }
        }

        if full_dirty || frame.redraw_requested {
            damage.push(screen);
        } else if state.tab == 0 {
            if hdr_dirty && !last_scene.hdr_rect.is_empty() {
                damage.push(last_scene.hdr_rect);
            }
            if state.progress_px != old_progress
                && let Some(bar_dmg) = last_scene
                    .bar_rect
                    .bar_damage(old_progress, state.progress_px)
            {
                damage.push(bar_dmg);
            }
        }

        if damage.is_empty() && !trigger_bench {
            if prev_was_animating && !animator.is_animating() {
                prev_was_animating = false;
                uart_write_str("[ANIM:SETTLED] transition complete -> 0 B/frame idle\r\n");
            }
            continue;
        }

        animator.set_motion_scale(if state.anim_on { 1.0 } else { 0.0 });
        animator.begin_frame(now);

        let clear = if state.inverted {
            Color::WHITE
        } else {
            Color::BLACK
        };

        let mut actions = last_scene;
        actions.next = state;
        actions.ran_bench = false;
        actions.mutated = false;
        let mut first_page = true;

        if !damage.is_empty() {
            // Note: on Tab 0 auto-sweep, feed `None` for bar-only delta frames so 3,358 FPS 1-px bar
            // sweep stays direct, and feed `Some(&mut animator)` on all interactive / multi-widget frames!
            let bar_only_fast = state.tab == 0
                && !full_dirty
                && !animator.is_animating()
                && !state.toast_open
                && !state.dialog_open;
            let res = render_mono_pages(
                &damage,
                64,
                clear,
                &mut page_buf,
                pal.display(),
                |canvas| {
                    let ui_in = if first_page {
                        frame.ui
                    } else {
                        Input::default()
                    };
                    let adj = if first_page { frame.adjust_delta } else { 0 };
                    first_page = false;
                    let anim_opt: Option<&mut (dyn AnimContext + 'static)> = if bar_only_fast {
                        None
                    } else {
                        Some(&mut animator)
                    };
                    let scene =
                        draw_c532_oled(canvas, screen, &state, anim_opt, ui_in, frame.focus_index, adj);
                    actions.hdr_rect = scene.hdr_rect;
                    actions.bar_rect = scene.bar_rect;
                    actions.focusable_count = scene.focusable_count;
                    if scene.mutated {
                        actions.next = scene.next;
                        actions.mutated = true;
                    }
                    actions.ran_bench |= scene.ran_bench;
                },
            );
            last_scene = actions;
            tracker.sync_focusable_count(last_scene.focusable_count);

            if let Ok(stats) = res {
                fps_frames = fps_frames.saturating_add(1);
                state.last_flush_bytes = stats.bytes;
                if hot_synced {
                    uart_write_str("[HOT-SYNC] OLED updated live\r\n");
                }
            }
        }

        let mut state_mutated = false;
        if last_scene.mutated {
            let old_turbo = state.turbo_fps;
            state = last_scene.next;
            if state.turbo_fps != old_turbo {
                pal.display()
                    .bus_mut()
                    .set_half_period_ns(if state.turbo_fps { turbo_half_ns } else { 1250 });
            }
            state_mutated = true;
        }
        if last_scene.ran_bench || trigger_bench {
            let saved_tab = state.tab;
            state.tab = 0;
            let best_ns =
                run_hardware_fps_benchmark(pal.display(), screen, &mut state, frame.focus_index);
            state.tab = saved_tab;
            pal.display().bus_mut().set_half_period_ns(if state.turbo_fps {
                best_ns
            } else {
                1250
            });
            state_mutated = true;
        }

        if state_mutated {
            let clear2 = if state.inverted {
                Color::WHITE
            } else {
                Color::BLACK
            };
            animator.set_motion_scale(if state.anim_on { 1.0 } else { 0.0 });
            animator.begin_frame(pal.now_ms());
            damage.clear();
            damage.push(screen);
            if let Ok(stats) = render_mono_pages(
                &damage,
                64,
                clear2,
                &mut page_buf,
                pal.display(),
                |canvas| {
                    last_scene = draw_c532_oled(
                        canvas,
                        screen,
                        &state,
                        Some(&mut animator),
                        Input::default(),
                        frame.focus_index,
                        0,
                    );
                },
            ) {
                state.last_flush_bytes = stats.bytes;
                tracker.sync_focusable_count(last_scene.focusable_count);
            }
        }
        prev_was_animating = prev_was_animating || animator.is_animating();
    }
}
