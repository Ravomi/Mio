//! `#![no_std]` `embedded-hal` 1.0 display drivers, open-drain `BitBangI2c`, and GPIO input pollers.
//!
//! Architecture-agnostic: compiles identically on ARM Cortex-M (`thumbv7m-none-eabi`,
//! `thumbv8m.main-none-eabi` such as STM32F103 / STM32C532) and RISC-V
//! (`riscv32imc-unknown-none-elf`, ESP32-C3 / CH32) with zero heap allocation.
//!
//! Included drivers:
//! - [`St7789`]: SPI RGB565 TFT controller implementing [`DisplaySink<Rgb565>`](crate::DisplaySink)
//! - [`Ssd1306I2c`] / [`Ssd1306Spi`]: I2C & SPI 1-bit paged OLED controllers (0.96" SSD1306 and
//!   1.3" SH1106 / CH1116) implementing [`MonoPageSink`](crate::MonoPageSink)
//! - [`BitBangI2c`]: open-drain GPIO `embedded_hal::i2c::I2c` master for boards where OLED `SDA`/`SCL`
//!   plug directly into arbitrary GPIO header pins (e.g. `PB2` / `PH2`)
//! - [`GpioKeypad`] & [`NoPin`]: edge-triggered GPIO button poller implementing [`InputSource`](crate::pal::InputSource)

use core::convert::Infallible;
use core::fmt;

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType as PinErrorType, InputPin, OutputPin};
use embedded_hal::i2c::{
    Error as I2cErrorTrait, ErrorKind as I2cErrorKind, ErrorType as I2cErrorType, I2c,
    NoAcknowledgeSource, Operation as I2cOperation, SevenBitAddress,
};
use embedded_hal::spi::SpiDevice;

use crate::IRect;
use crate::accel::AsyncDisplaySink;
use crate::pal::{InputSource, PalEvent};
use crate::pixel::Rgb565;
use crate::render::{DisplaySink, MonoPageSink};

/// Hardware driver error distinguishing bus (SPI/I2C) and GPIO pin failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum HalError<B, P = Infallible> {
    /// SPI or I2C bus error.
    Bus(B),
    /// DC, RST, or button GPIO pin error.
    Pin(P),
}

impl<B: fmt::Display, P: fmt::Display> fmt::Display for HalError<B, P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bus(e) => write!(f, "bus error: {e}"),
            Self::Pin(e) => write!(f, "pin error: {e}"),
        }
    }
}

#[cfg(feature = "std")]
impl<B, P> std::error::Error for HalError<B, P>
where
    B: fmt::Debug + fmt::Display,
    P: fmt::Debug + fmt::Display,
{
}

/// Dummy GPIO pin when a hardware line (such as `RST` or an unused keypad button) is hardwired.
///
/// When paired with [`GpioKeypad::new_active_low`], `NoPin` reads high (unpressed); when paired
/// with [`GpioKeypad::new_active_high`], use [`NoPinLow`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPin;

impl PinErrorType for NoPin {
    type Error = Infallible;
}

impl OutputPin for NoPin {
    #[inline]
    fn set_low(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    #[inline]
    fn set_high(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

impl InputPin for NoPin {
    #[inline]
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        Ok(true)
    }

    #[inline]
    fn is_low(&mut self) -> Result<bool, Self::Error> {
        Ok(false)
    }
}

/// Dummy active-high input pin that always reads low (unpressed).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoPinLow;

impl PinErrorType for NoPinLow {
    type Error = Infallible;
}

impl InputPin for NoPinLow {
    #[inline]
    fn is_high(&mut self) -> Result<bool, Self::Error> {
        Ok(false)
    }

    #[inline]
    fn is_low(&mut self) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

/// Panel geometry, GRAM offset, and orientation settings for [`St7789`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct St7789Config {
    pub width: i32,
    pub height: i32,
    /// Column offset into ST7789's 240×320 internal GRAM.
    pub x_offset: u16,
    /// Row offset into ST7789's 240×320 internal GRAM.
    pub y_offset: u16,
    /// `MADCTL` (`0x36`) scan direction / RGB order byte.
    pub madctl: u8,
    /// Enable `INVON` (`0x21`), required by most IPS ST7789 panels.
    pub invert_colors: bool,
}

impl St7789Config {
    /// CATCAT-class 284×240 landscape IPS ST7789 (`x_offset = 18`, `MADCTL = 0x60`, `INVON`).
    pub const fn catcat_284x240() -> Self {
        Self {
            width: 284,
            height: 240,
            x_offset: 18,
            y_offset: 0,
            madctl: 0x60,
            invert_colors: true,
        }
    }

    /// Full 320×240 landscape ST7789 (`x_offset = 0`, `y_offset = 0`, `MADCTL = 0x60`).
    pub const fn landscape_320x240() -> Self {
        Self {
            width: 320,
            height: 240,
            x_offset: 0,
            y_offset: 0,
            madctl: 0x60,
            invert_colors: true,
        }
    }

    /// Common 240×240 square IPS ST7789 (`0, 0`).
    pub const fn square_240x240() -> Self {
        Self {
            width: 240,
            height: 240,
            x_offset: 0,
            y_offset: 0,
            madctl: 0x00,
            invert_colors: true,
        }
    }

    /// Physical pixel bounds (`0..width × 0..height`).
    #[inline]
    pub const fn bounds(self) -> IRect {
        IRect::new(0, 0, self.width, self.height)
    }
}

/// Zero-heap ST7789 SPI RGB565 display driver implementing [`DisplaySink<Rgb565>`].
pub struct St7789<SPI, DC, RST = NoPin> {
    spi: SPI,
    dc: DC,
    rst: RST,
    config: St7789Config,
}

impl<SPI, DC> St7789<SPI, DC, NoPin> {
    /// Creates an ST7789 driver without a software-controlled `RST` pin.
    pub const fn without_rst(spi: SPI, dc: DC, config: St7789Config) -> Self {
        Self {
            spi,
            dc,
            rst: NoPin,
            config,
        }
    }
}

impl<SPI, DC, RST> St7789<SPI, DC, RST> {
    /// Creates an ST7789 driver with SPI device, `DC` pin, `RST` pin, and panel config.
    pub const fn new(spi: SPI, dc: DC, rst: RST, config: St7789Config) -> Self {
        Self {
            spi,
            dc,
            rst,
            config,
        }
    }

    /// Panel configuration.
    #[inline]
    pub const fn config(&self) -> St7789Config {
        self.config
    }

    /// Physical screen bounds.
    #[inline]
    pub const fn bounds(&self) -> IRect {
        self.config.bounds()
    }

    /// Releases the underlying `(spi, dc, rst)` peripherals.
    #[inline]
    pub fn into_parts(self) -> (SPI, DC, RST) {
        (self.spi, self.dc, self.rst)
    }
}

impl<SPI, DC, RST, PinErr> St7789<SPI, DC, RST>
where
    SPI: SpiDevice<u8>,
    DC: OutputPin<Error = PinErr>,
    RST: OutputPin<Error = PinErr>,
{
    /// Resets and initializes the ST7789 into 16-bit RGB565 active display mode.
    pub fn init(&mut self, delay: &mut impl DelayNs) -> Result<(), HalError<SPI::Error, PinErr>> {
        self.rst.set_low().map_err(HalError::Pin)?;
        delay.delay_ms(10);
        self.rst.set_high().map_err(HalError::Pin)?;
        delay.delay_ms(120);

        self.write_cmd(0x01, &[])?; // SWRESET
        delay.delay_ms(150);
        self.write_cmd(0x11, &[])?; // SLPOUT
        delay.delay_ms(120);
        self.write_cmd(0x3A, &[0x55])?; // COLMOD: 16bpp RGB565
        self.write_cmd(0x36, &[self.config.madctl])?; // MADCTL
        self.write_cmd(if self.config.invert_colors { 0x21 } else { 0x20 }, &[])?;
        self.write_cmd(0x13, &[])?; // NORON
        delay.delay_ms(10);
        self.write_cmd(0x29, &[])?; // DISPON
        delay.delay_ms(20);
        Ok(())
    }

    fn write_cmd(&mut self, cmd: u8, data: &[u8]) -> Result<(), HalError<SPI::Error, PinErr>> {
        self.dc.set_low().map_err(HalError::Pin)?;
        self.spi.write(&[cmd]).map_err(HalError::Bus)?;
        if !data.is_empty() {
            self.dc.set_high().map_err(HalError::Pin)?;
            self.spi.write(data).map_err(HalError::Bus)?;
        }
        Ok(())
    }

    fn set_address_window(&mut self, rect: IRect) -> Result<(), HalError<SPI::Error, PinErr>> {
        let xs = (rect.x0 as u16).saturating_add(self.config.x_offset);
        let xe = ((rect.x1 - 1) as u16).saturating_add(self.config.x_offset);
        let ys = (rect.y0 as u16).saturating_add(self.config.y_offset);
        let ye = ((rect.y1 - 1) as u16).saturating_add(self.config.y_offset);

        let caset = [
            (xs >> 8) as u8,
            (xs & 0xFF) as u8,
            (xe >> 8) as u8,
            (xe & 0xFF) as u8,
        ];
        let raset = [
            (ys >> 8) as u8,
            (ys & 0xFF) as u8,
            (ye >> 8) as u8,
            (ye & 0xFF) as u8,
        ];
        self.write_cmd(0x2A, &caset)?; // CASET
        self.write_cmd(0x2B, &raset)?; // RASET
        Ok(())
    }
}

impl<SPI, DC, RST, PinErr> DisplaySink<Rgb565> for St7789<SPI, DC, RST>
where
    SPI: SpiDevice<u8>,
    DC: OutputPin<Error = PinErr>,
    RST: OutputPin<Error = PinErr>,
{
    type Error = HalError<SPI::Error, PinErr>;

    fn flush(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), Self::Error> {
        let clipped = rect.intersect(self.config.bounds());
        if clipped.is_empty() {
            return Ok(());
        }
        let src_w = rect.width() as usize;
        let needed = src_w.saturating_mul(rect.height() as usize);
        if pixels.len() < needed {
            return Ok(());
        }

        self.set_address_window(clipped)?;

        // Begin RAMWR (0x2C), then keep DC high while streaming big-endian RGB565 bursts.
        self.dc.set_low().map_err(HalError::Pin)?;
        self.spi.write(&[0x2C]).map_err(HalError::Bus)?;
        self.dc.set_high().map_err(HalError::Pin)?;

        // Five payload writes per 284x4 strip, with a bounded 512-byte stack buffer.
        let mut chunk = [0u8; 512];
        let mut filled = 0usize;

        if clipped == rect {
            for &px in &pixels[..needed] {
                let [hi, lo] = px.to_be_bytes();
                chunk[filled] = hi;
                chunk[filled + 1] = lo;
                filled += 2;
                if filled == chunk.len() {
                    self.spi.write(&chunk).map_err(HalError::Bus)?;
                    filled = 0;
                }
            }
        } else {
            let x_skip = (clipped.x0 - rect.x0) as usize;
            let row_len = clipped.width() as usize;
            for y in clipped.y0..clipped.y1 {
                let row_idx = (y - rect.y0) as usize;
                let start = row_idx * src_w + x_skip;
                for &px in &pixels[start..start + row_len] {
                    let [hi, lo] = px.to_be_bytes();
                    chunk[filled] = hi;
                    chunk[filled + 1] = lo;
                    filled += 2;
                    if filled == chunk.len() {
                        self.spi.write(&chunk).map_err(HalError::Bus)?;
                        filled = 0;
                    }
                }
            }
        }

        if filled > 0 {
            self.spi.write(&chunk[..filled]).map_err(HalError::Bus)?;
        }
        Ok(())
    }
}

/// Non-blocking SPI DMA bus abstraction for ping-pong double-strip streaming ([`St7789Dma`]).
///
/// Maps directly onto MCU peripheral DMA channels (`STM32 GPDMA/DMA1`, `ESP32 GDMA`, `RP2040 DMA`):
/// - [`Self::write_blocking`] transmits short `1..4`-byte command headers (`CASET`, `RASET`, `RAMWR`).
/// - [`Self::start_dma_rgb565_be`] kicks off non-blocking big-endian 16-bit DMA transfer of `pixels`
///   (many SPI peripherals support hardware 16-bit byte-swap `DATASIZE=16bit` with zero copy!).
/// - [`Self::wait_dma_idle`] blocks only if the previous strip's DMA is still shifting out.
pub trait AsyncSpiDma {
    type Error;

    /// Synchronously transmits a short command/parameter slice (typically 1–4 bytes).
    fn write_blocking(&mut self, bytes: &[u8]) -> Result<(), Self::Error>;

    /// Begins an asynchronous DMA transfer of `pixels` (`RGB565` big-endian wire order).
    ///
    /// `pixels` is guaranteed by [`crate::render_strips_dma_ping_pong`] to stay valid and immutable
    /// until [`Self::wait_dma_idle`] returns.
    fn start_dma_rgb565_be(&mut self, pixels: &[Rgb565]) -> Result<(), Self::Error>;

    /// Waits for any in-flight DMA burst started by [`Self::start_dma_rgb565_be`] to finish.
    fn wait_dma_idle(&mut self) -> Result<(), Self::Error>;
}

/// Asynchronous DMA-capable ST7789 driver implementing [`AsyncDisplaySink<Rgb565>`] for
/// [`crate::render_strips_dma_ping_pong`] and [`crate::render_strips_accelerated_dma`].
pub struct St7789Dma<DMA, DC, RST = NoPin> {
    dma_spi: DMA,
    dc: DC,
    rst: RST,
    config: St7789Config,
}

impl<DMA, DC, RST, PinErr> St7789Dma<DMA, DC, RST>
where
    DMA: AsyncSpiDma,
    DC: OutputPin<Error = PinErr>,
    RST: OutputPin<Error = PinErr>,
{
    pub const fn new(dma_spi: DMA, dc: DC, rst: RST, config: St7789Config) -> Self {
        Self {
            dma_spi,
            dc,
            rst,
            config,
        }
    }

    #[inline]
    pub const fn bounds(&self) -> IRect {
        self.config.bounds()
    }

    #[inline]
    pub fn bus_mut(&mut self) -> &mut DMA {
        &mut self.dma_spi
    }

    pub fn init(&mut self, delay: &mut impl DelayNs) -> Result<(), HalError<DMA::Error, PinErr>> {
        self.rst.set_low().map_err(HalError::Pin)?;
        delay.delay_ms(10);
        self.rst.set_high().map_err(HalError::Pin)?;
        delay.delay_ms(120);
        self.write_cmd(0x01, &[])?;
        delay.delay_ms(150);
        self.write_cmd(0x11, &[])?;
        delay.delay_ms(120);
        self.write_cmd(0x3A, &[0x55])?;
        self.write_cmd(0x36, &[self.config.madctl])?;
        self.write_cmd(if self.config.invert_colors { 0x21 } else { 0x20 }, &[])?;
        self.write_cmd(0x13, &[])?;
        delay.delay_ms(10);
        self.write_cmd(0x29, &[])?;
        delay.delay_ms(20);
        Ok(())
    }

    fn write_cmd(&mut self, cmd: u8, data: &[u8]) -> Result<(), HalError<DMA::Error, PinErr>> {
        self.dc.set_low().map_err(HalError::Pin)?;
        self.dma_spi.write_blocking(&[cmd]).map_err(HalError::Bus)?;
        if !data.is_empty() {
            self.dc.set_high().map_err(HalError::Pin)?;
            self.dma_spi.write_blocking(data).map_err(HalError::Bus)?;
        }
        Ok(())
    }

    fn set_address_window(&mut self, rect: IRect) -> Result<(), HalError<DMA::Error, PinErr>> {
        let xs = (rect.x0 as u16).saturating_add(self.config.x_offset);
        let xe = ((rect.x1 - 1) as u16).saturating_add(self.config.x_offset);
        let ys = (rect.y0 as u16).saturating_add(self.config.y_offset);
        let ye = ((rect.y1 - 1) as u16).saturating_add(self.config.y_offset);
        self.write_cmd(0x2A, &[(xs >> 8) as u8, xs as u8, (xe >> 8) as u8, xe as u8])?;
        self.write_cmd(0x2B, &[(ys >> 8) as u8, ys as u8, (ye >> 8) as u8, ye as u8])?;
        Ok(())
    }
}

impl<DMA, DC, RST, PinErr> AsyncDisplaySink<Rgb565> for St7789Dma<DMA, DC, RST>
where
    DMA: AsyncSpiDma,
    DC: OutputPin<Error = PinErr>,
    RST: OutputPin<Error = PinErr>,
{
    type Error = HalError<DMA::Error, PinErr>;

    fn start_dma(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), Self::Error> {
        let clipped = rect.intersect(self.config.bounds());
        if clipped.is_empty() {
            return Ok(());
        }
        let needed = (clipped.width() as usize) * (clipped.height() as usize);
        if pixels.len() < needed {
            return Ok(());
        }
        self.set_address_window(clipped)?;
        self.dc.set_low().map_err(HalError::Pin)?;
        self.dma_spi.write_blocking(&[0x2C]).map_err(HalError::Bus)?;
        self.dc.set_high().map_err(HalError::Pin)?;
        self.dma_spi
            .start_dma_rgb565_be(&pixels[..needed])
            .map_err(HalError::Bus)
    }

    fn wait_dma_idle(&mut self) -> Result<(), Self::Error> {
        self.dma_spi.wait_dma_idle().map_err(HalError::Bus)
    }
}

/// Monochrome OLED controller IC variant (selects the matching internal DC-DC charge pump command).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum OledController {
    /// Solomon SSD1306 (0.91" / 0.96" OLEDs; uses `0x8D, 0x14` charge pump).
    Ssd1306,
    /// Sino Wealth SH1106 / Coreach CH1116 (1.3" OLEDs; 132×64 GRAM, uses `0xAD, 0x8B` DC-DC pump).
    Sh1106,
}

/// Configuration for 1-bit paged monochrome OLED controllers (SSD1306 / SH1106 / CH1116).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct OledConfig {
    /// Controller IC variant.
    pub controller: OledController,
    /// Active pixel width (typically `128`).
    pub width: u8,
    /// Active pixel height (`64` or `32`).
    pub height: u8,
    /// Hardware column offset (`0` for SSD1306, `2` for 1.3" SH1106 / CH1116 132×64 controller).
    pub column_offset: u8,
    /// 7-bit I2C slave address (`0x3C` or `0x3D`, ignored by SPI variant).
    pub i2c_addr: u8,
    /// Rotate panel 180 degrees (`0xA0`/`0xC0` instead of `0xA1`/`0xC8`).
    pub flip_180: bool,
}

impl OledConfig {
    /// Standard 0.96" 128×64 SSD1306 OLED (`column_offset = 0`, `0x3C`).
    pub const fn ssd1306_128x64() -> Self {
        Self {
            controller: OledController::Ssd1306,
            width: 128,
            height: 64,
            column_offset: 0,
            i2c_addr: 0x3C,
            flip_180: false,
        }
    }

    /// Standard 1.3" 128×64 SH1106 / CH1116 OLED (`column_offset = 2`, `0x3C`, `0xAD 0x8B` DC-DC).
    pub const fn sh1106_128x64() -> Self {
        Self {
            controller: OledController::Sh1106,
            width: 128,
            height: 64,
            column_offset: 2,
            i2c_addr: 0x3C,
            flip_180: false,
        }
    }

    /// Compact 0.91" 128×32 SSD1306 OLED (`column_offset = 0`, `0x3C`).
    pub const fn ssd1306_128x32() -> Self {
        Self {
            controller: OledController::Ssd1306,
            width: 128,
            height: 32,
            column_offset: 0,
            i2c_addr: 0x3C,
            flip_180: false,
        }
    }

    /// Returns a copy of this configuration rotated 180 degrees.
    #[inline]
    pub const fn with_flip_180(mut self, flip_180: bool) -> Self {
        self.flip_180 = flip_180;
        self
    }

    /// Physical pixel bounds (`0..width × 0..height`).
    #[inline]
    pub const fn bounds(self) -> IRect {
        IRect::new(0, 0, self.width as i32, self.height as i32)
    }

    fn init_sequence(self) -> [u8; 25] {
        let com_pins = if self.height == 32 { 0x02 } else { 0x12 };
        let (pump_cmd, pump_arg) = match self.controller {
            OledController::Ssd1306 => (0x8D, 0x14),
            OledController::Sh1106 => (0xAD, 0x8B),
        };
        let (seg_remap, com_scan) = if self.flip_180 {
            (0xA0, 0xC0)
        } else {
            (0xA1, 0xC8)
        };
        [
            0xAE, // Display OFF
            0xD5, 0x80, // Clock divide ratio
            0xA8, self.height.saturating_sub(1), // Multiplex ratio
            0xD3, 0x00, // Display offset = 0
            0x40, // Start line = 0
            pump_cmd, pump_arg, // Internal charge pump / DC-DC enable
            0x20, 0x02, // Page addressing mode (SSD1306; benign NOP on SH1106 which defaults to page mode)
            seg_remap, // Segment remap
            com_scan, // COM output scan direction
            0xDA, com_pins, // COM pins hardware config
            0x81, 0xCF, // Contrast
            0xD9, 0xF1, // Pre-charge period
            0xDB, 0x40, // VCOMH deselect level
            0xA4, // Entire display ON from RAM
            0xA6, // Normal (non-inverted) display
            0xAF, // Display ON
        ]
    }
}

/// Clip helper shared by I2C and SPI paged OLED sinks.
fn clip_oled_page(
    config: OledConfig,
    page: u8,
    x0: i32,
    bytes: &[u8],
) -> Option<(u8, &[u8])> {
    let max_pages = config.height / 8;
    if page >= max_pages || bytes.is_empty() {
        return None;
    }
    let width = config.width as i32;
    let x1 = x0.saturating_add(bytes.len().min(i32::MAX as usize) as i32);
    let cx0 = x0.max(0);
    let cx1 = x1.min(width);
    if cx0 >= cx1 {
        return None;
    }
    let start = (cx0 - x0) as usize;
    let len = (cx1 - cx0) as usize;
    let hw_col = (cx0 as u8).saturating_add(config.column_offset);
    Some((hw_col, &bytes[start..start + len]))
}

/// Zero-heap I2C SSD1306 / SH1106 / CH1116 paged OLED driver implementing [`MonoPageSink`].
pub struct Ssd1306I2c<I2C> {
    i2c: I2C,
    config: OledConfig,
}

impl<I2C> Ssd1306I2c<I2C> {
    /// Creates an I2C OLED driver with the given `config`.
    pub const fn new(i2c: I2C, config: OledConfig) -> Self {
        Self { i2c, config }
    }

    /// OLED configuration.
    #[inline]
    pub const fn config(&self) -> OledConfig {
        self.config
    }

    /// Physical screen bounds.
    #[inline]
    pub const fn bounds(&self) -> IRect {
        self.config.bounds()
    }

    /// Borrows the underlying I2C bus.
    #[inline]
    pub fn bus_mut(&mut self) -> &mut I2C {
        &mut self.i2c
    }

    /// Releases the underlying I2C bus peripheral.
    #[inline]
    pub fn into_inner(self) -> I2C {
        self.i2c
    }
}

impl<I2C: I2c> Ssd1306I2c<I2C> {
    /// Sends the full SSD1306 / SH1106 / CH1116 initialization command stream over I2C.
    pub fn init(&mut self) -> Result<(), HalError<I2C::Error>> {
        let cmds = self.config.init_sequence();
        let mut pkt = [0u8; 26];
        pkt[0] = 0x00; // Co=0, D/C#=0 (command stream)
        pkt[1..26].copy_from_slice(&cmds);
        self.i2c
            .write(self.config.i2c_addr, &pkt)
            .map_err(HalError::Bus)
    }

    /// Sets the OLED internal display clock divide ratio / oscillator frequency (`0xD5`).
    ///
    /// `0x80` is power-on default (~100 Hz glass refresh); `0xF0` maximizes internal oscillator
    /// frequency with divide ratio 1 (~200+ Hz glass scan) for high-FPS animations.
    pub fn set_display_clock(&mut self, div_osc: u8) -> Result<(), HalError<I2C::Error>> {
        self.i2c
            .write(self.config.i2c_addr, &[0x00, 0xD5, div_osc])
            .map_err(HalError::Bus)
    }
}

impl<I2C: I2c> MonoPageSink for Ssd1306I2c<I2C> {
    type Error = HalError<I2C::Error>;

    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
        let Some((hw_col, slice)) = clip_oled_page(self.config, page, x0, bytes) else {
            return Ok(());
        };
        let addr_pkt = [
            0x00, // Command stream
            0xB0 | (page & 0x0F),
            hw_col & 0x0F,
            0x10 | ((hw_col >> 4) & 0x0F),
        ];
        self.i2c
            .write(self.config.i2c_addr, &addr_pkt)
            .map_err(HalError::Bus)?;

        // Stream data with 0x40 control prefix in 128-byte chunks (128x64 page = 1 I2C transaction).
        let mut data_pkt = [0u8; 129];
        data_pkt[0] = 0x40;
        for chunk in slice.chunks(128) {
            data_pkt[1..1 + chunk.len()].copy_from_slice(chunk);
            self.i2c
                .write(self.config.i2c_addr, &data_pkt[..1 + chunk.len()])
                .map_err(HalError::Bus)?;
        }
        Ok(())
    }
}

/// Zero-heap 4-wire SPI SSD1306 / SH1106 paged OLED driver implementing [`MonoPageSink`].
pub struct Ssd1306Spi<SPI, DC, RST = NoPin> {
    spi: SPI,
    dc: DC,
    rst: RST,
    config: OledConfig,
}

impl<SPI, DC> Ssd1306Spi<SPI, DC, NoPin> {
    /// Creates a 4-wire SPI OLED driver without a dedicated `RST` pin.
    pub const fn without_rst(spi: SPI, dc: DC, config: OledConfig) -> Self {
        Self {
            spi,
            dc,
            rst: NoPin,
            config,
        }
    }
}

impl<SPI, DC, RST> Ssd1306Spi<SPI, DC, RST> {
    /// Creates a 4-wire SPI OLED driver with `DC` and `RST` pins.
    pub const fn new(spi: SPI, dc: DC, rst: RST, config: OledConfig) -> Self {
        Self {
            spi,
            dc,
            rst,
            config,
        }
    }

    /// Physical screen bounds.
    #[inline]
    pub const fn bounds(&self) -> IRect {
        self.config.bounds()
    }

    /// Releases `(spi, dc, rst)`.
    #[inline]
    pub fn into_parts(self) -> (SPI, DC, RST) {
        (self.spi, self.dc, self.rst)
    }
}

impl<SPI, DC, RST, PinErr> Ssd1306Spi<SPI, DC, RST>
where
    SPI: SpiDevice<u8>,
    DC: OutputPin<Error = PinErr>,
    RST: OutputPin<Error = PinErr>,
{
    /// Resets and initializes the SPI OLED panel.
    pub fn init(&mut self, delay: &mut impl DelayNs) -> Result<(), HalError<SPI::Error, PinErr>> {
        self.rst.set_low().map_err(HalError::Pin)?;
        delay.delay_ms(10);
        self.rst.set_high().map_err(HalError::Pin)?;
        delay.delay_ms(10);

        let cmds = self.config.init_sequence();
        self.dc.set_low().map_err(HalError::Pin)?;
        self.spi.write(&cmds).map_err(HalError::Bus)
    }
}

impl<SPI, DC, RST, PinErr> MonoPageSink for Ssd1306Spi<SPI, DC, RST>
where
    SPI: SpiDevice<u8>,
    DC: OutputPin<Error = PinErr>,
    RST: OutputPin<Error = PinErr>,
{
    type Error = HalError<SPI::Error, PinErr>;

    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
        let Some((hw_col, slice)) = clip_oled_page(self.config, page, x0, bytes) else {
            return Ok(());
        };
        let cmds = [
            0xB0 | (page & 0x0F),
            hw_col & 0x0F,
            0x10 | ((hw_col >> 4) & 0x0F),
        ];
        self.dc.set_low().map_err(HalError::Pin)?;
        self.spi.write(&cmds).map_err(HalError::Bus)?;
        self.dc.set_high().map_err(HalError::Pin)?;
        self.spi.write(slice).map_err(HalError::Bus)
    }
}

/// Error returned by [`BitBangI2c`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum BitBangI2cError {
    /// Target device did not ACK its 7-bit address byte.
    NackAddress,
    /// Target device did not ACK a payload byte.
    NackData,
    /// Open-drain `SCL` or `SDA` GPIO read/write error.
    Pin,
}

impl fmt::Display for BitBangI2cError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NackAddress => f.write_str("I2C address NACK"),
            Self::NackData => f.write_str("I2C data NACK"),
            Self::Pin => f.write_str("I2C open-drain GPIO error"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for BitBangI2cError {}

impl I2cErrorTrait for BitBangI2cError {
    fn kind(&self) -> I2cErrorKind {
        match self {
            Self::NackAddress => I2cErrorKind::NoAcknowledge(NoAcknowledgeSource::Address),
            Self::NackData => I2cErrorKind::NoAcknowledge(NoAcknowledgeSource::Data),
            Self::Pin => I2cErrorKind::Other,
        }
    }
}

/// Open-drain GPIO `embedded_hal::i2c::I2c` master (`400 kHz` Fast-Mode capable).
///
/// Both `SCL` and `SDA` should be configured as open-drain outputs with pull-ups (external on the
/// OLED module and/or internal MCU pull-up). Releasing a line sets it high and reads back via [`InputPin`].
pub struct BitBangI2c<SCL, SDA, D> {
    scl: SCL,
    sda: SDA,
    delay: D,
    half_period_ns: u32,
    clock_stretch: bool,
}

impl<SCL, SDA, D> BitBangI2c<SCL, SDA, D> {
    /// Creates an open-drain software I2C master running at ~400 kHz (`half_period_ns = 1250`).
    pub const fn fast_mode_400khz(scl: SCL, sda: SDA, delay: D) -> Self {
        Self::with_half_period_ns(scl, sda, delay, 1250)
    }

    /// Creates an open-drain software I2C master running at ~100 kHz (`half_period_ns = 5000`).
    pub const fn standard_mode_100khz(scl: SCL, sda: SDA, delay: D) -> Self {
        Self::with_half_period_ns(scl, sda, delay, 5000)
    }

    /// Creates an open-drain software I2C master with an explicit half-clock delay in nanoseconds.
    pub const fn with_half_period_ns(scl: SCL, sda: SDA, delay: D, half_period_ns: u32) -> Self {
        Self {
            scl,
            sda,
            delay,
            half_period_ns,
            clock_stretch: true,
        }
    }

    /// Disables or enables `SCL` clock-stretching readback (disable when driving push-pull `SCL` to
    /// non-stretching slaves such as SSD1306 / SH1106 / CH1116 for maximum Fm+ throughput).
    #[inline]
    pub const fn with_clock_stretch(mut self, enabled: bool) -> Self {
        self.clock_stretch = enabled;
        self
    }

    /// Releases `(scl, sda, delay)`.
    #[inline]
    pub fn into_parts(self) -> (SCL, SDA, D) {
        (self.scl, self.sda, self.delay)
    }

    /// Adjusts the half-clock period in nanoseconds at runtime (e.g. switching 400 kHz <-> 1 MHz Fm+).
    #[inline]
    pub fn set_half_period_ns(&mut self, half_period_ns: u32) {
        self.half_period_ns = half_period_ns;
    }

    /// Current half-clock period in nanoseconds.
    #[inline]
    pub const fn half_period_ns(&self) -> u32 {
        self.half_period_ns
    }
}

impl<SCL, SDA, D> I2cErrorType for BitBangI2c<SCL, SDA, D> {
    type Error = BitBangI2cError;
}

impl<SCL, SDA, D> BitBangI2c<SCL, SDA, D>
where
    SCL: OutputPin + InputPin,
    SDA: OutputPin + InputPin,
    D: DelayNs,
{
    #[inline(always)]
    fn wait_half(&mut self) {
        if self.half_period_ns > 0 {
            self.delay.delay_ns(self.half_period_ns);
        }
    }

    #[inline(always)]
    fn scl_high(&mut self) -> Result<(), BitBangI2cError> {
        self.scl.set_high().map_err(|_| BitBangI2cError::Pin)?;
        if self.clock_stretch {
            for _ in 0..64 {
                if self.scl.is_high().map_err(|_| BitBangI2cError::Pin)? {
                    break;
                }
                self.wait_half();
            }
        }
        Ok(())
    }

    #[inline]
    fn scl_low(&mut self) -> Result<(), BitBangI2cError> {
        self.scl.set_low().map_err(|_| BitBangI2cError::Pin)
    }

    #[inline]
    fn sda_high(&mut self) -> Result<(), BitBangI2cError> {
        self.sda.set_high().map_err(|_| BitBangI2cError::Pin)
    }

    #[inline]
    fn sda_low(&mut self) -> Result<(), BitBangI2cError> {
        self.sda.set_low().map_err(|_| BitBangI2cError::Pin)
    }

    fn start_condition(&mut self) -> Result<(), BitBangI2cError> {
        self.sda_high()?;
        self.scl_high()?;
        self.wait_half();
        self.sda_low()?;
        self.wait_half();
        self.scl_low()?;
        Ok(())
    }

    fn stop_condition(&mut self) -> Result<(), BitBangI2cError> {
        self.scl_low()?;
        self.sda_low()?;
        self.wait_half();
        self.scl_high()?;
        self.wait_half();
        self.sda_high()?;
        self.wait_half();
        Ok(())
    }

    fn write_byte(&mut self, byte: u8) -> Result<bool, BitBangI2cError> {
        for bit in (0..8).rev() {
            if ((byte >> bit) & 1) != 0 {
                self.sda_high()?;
            } else {
                self.sda_low()?;
            }
            self.wait_half();
            self.scl_high()?;
            self.wait_half();
            self.scl_low()?;
        }
        // Release SDA for 9th clock ACK bit (ACK = low).
        self.sda_high()?;
        self.wait_half();
        self.scl_high()?;
        self.wait_half();
        let ack = self.sda.is_low().map_err(|_| BitBangI2cError::Pin)?;
        self.scl_low()?;
        Ok(ack)
    }

    fn read_byte(&mut self, send_ack: bool) -> Result<u8, BitBangI2cError> {
        self.sda_high()?;
        let mut value = 0u8;
        for _ in 0..8 {
            self.wait_half();
            self.scl_high()?;
            self.wait_half();
            if self.sda.is_high().map_err(|_| BitBangI2cError::Pin)? {
                value = (value << 1) | 1;
            } else {
                value <<= 1;
            }
            self.scl_low()?;
        }
        if send_ack {
            self.sda_low()?;
        } else {
            self.sda_high()?;
        }
        self.wait_half();
        self.scl_high()?;
        self.wait_half();
        self.scl_low()?;
        self.sda_high()?;
        Ok(value)
    }
}

impl<SCL, SDA, D> I2c<SevenBitAddress> for BitBangI2c<SCL, SDA, D>
where
    SCL: OutputPin + InputPin,
    SDA: OutputPin + InputPin,
    D: DelayNs,
{
    fn transaction(
        &mut self,
        address: SevenBitAddress,
        operations: &mut [I2cOperation<'_>],
    ) -> Result<(), Self::Error> {
        if operations.is_empty() {
            // Empty probe transaction (e.g. I2C bus scanner).
            self.start_condition()?;
            let ack = self.write_byte((address & 0x7F) << 1);
            let _ = self.stop_condition();
            return match ack {
                Ok(true) => Ok(()),
                Ok(false) => Err(BitBangI2cError::NackAddress),
                Err(e) => Err(e),
            };
        }

        let mut prev_is_read: Option<bool> = None;
        let result = (|| {
            for op in operations.iter_mut() {
                let is_read = matches!(op, I2cOperation::Read(_));
                if prev_is_read != Some(is_read) {
                    self.start_condition()?;
                    let addr_byte = ((address & 0x7F) << 1) | (is_read as u8);
                    if !self.write_byte(addr_byte)? {
                        return Err(BitBangI2cError::NackAddress);
                    }
                    prev_is_read = Some(is_read);
                }

                match op {
                    I2cOperation::Write(bytes) => {
                        for &b in *bytes {
                            if !self.write_byte(b)? {
                                return Err(BitBangI2cError::NackData);
                            }
                        }
                    }
                    I2cOperation::Read(buf) => {
                        let len = buf.len();
                        for (idx, slot) in buf.iter_mut().enumerate() {
                            *slot = self.read_byte(idx + 1 < len)?;
                        }
                    }
                }
            }
            Ok(())
        })();

        let stop_res = self.stop_condition();
        result.and(stop_res)
    }
}

/// Edge-triggered 3-button GPIO keypad (`NEXT`, `PREV`, `CONFIRM`) implementing [`InputSource`].
///
/// Unused pins can be substituted with [`NoPin`] (for active-low wiring) or [`NoPinLow`]
/// (for active-high wiring).
pub struct GpioKeypad<NEXT, PREV = NoPin, CONFIRM = NoPin> {
    next: NEXT,
    prev: PREV,
    confirm: CONFIRM,
    active_low: bool,
    held_mask: u8,
    pending: [Option<PalEvent>; 3],
    pending_head: u8,
    pending_len: u8,
}

impl<NEXT, PREV, CONFIRM> GpioKeypad<NEXT, PREV, CONFIRM> {
    /// Creates an active-low keypad (buttons wired to `GND` with internal pull-ups).
    pub const fn new_active_low(next: NEXT, prev: PREV, confirm: CONFIRM) -> Self {
        Self {
            next,
            prev,
            confirm,
            active_low: true,
            held_mask: 0,
            pending: [None; 3],
            pending_head: 0,
            pending_len: 0,
        }
    }

    /// Creates an active-high keypad (buttons wired to `VCC` with pull-downs).
    pub const fn new_active_high(next: NEXT, prev: PREV, confirm: CONFIRM) -> Self {
        Self {
            next,
            prev,
            confirm,
            active_low: false,
            held_mask: 0,
            pending: [None; 3],
            pending_head: 0,
            pending_len: 0,
        }
    }

    fn push_event(&mut self, ev: PalEvent) {
        if (self.pending_len as usize) < self.pending.len() {
            let slot = ((self.pending_head + self.pending_len) as usize) % self.pending.len();
            self.pending[slot] = Some(ev);
            self.pending_len += 1;
        }
    }

    fn pop_event(&mut self) -> Option<PalEvent> {
        if self.pending_len == 0 {
            return None;
        }
        let idx = self.pending_head as usize;
        let ev = self.pending[idx].take();
        self.pending_head = ((self.pending_head + 1) as usize % self.pending.len()) as u8;
        self.pending_len -= 1;
        ev
    }
}

impl<NEXT, PREV, CONFIRM> InputSource for GpioKeypad<NEXT, PREV, CONFIRM>
where
    NEXT: InputPin,
    PREV: InputPin,
    CONFIRM: InputPin,
{
    type Error = KeypadPinError;

    fn poll_event(&mut self) -> Result<Option<PalEvent>, Self::Error> {
        if let Some(ev) = self.pop_event() {
            return Ok(Some(ev));
        }

        let is_pressed = |high: bool, active_low: bool| if active_low { !high } else { high };
        let n = is_pressed(
            self.next.is_high().map_err(|_| KeypadPinError::NextPin)?,
            self.active_low,
        );
        let p = is_pressed(
            self.prev.is_high().map_err(|_| KeypadPinError::PrevPin)?,
            self.active_low,
        );
        let c = is_pressed(
            self.confirm
                .is_high()
                .map_err(|_| KeypadPinError::ConfirmPin)?,
            self.active_low,
        );

        let new_mask = (n as u8) | ((p as u8) << 1) | ((c as u8) << 2);
        let rising = new_mask & !self.held_mask;
        self.held_mask = new_mask;

        if (rising & 0b001) != 0 {
            self.push_event(PalEvent::FocusNext);
        }
        if (rising & 0b010) != 0 {
            self.push_event(PalEvent::FocusPrev);
        }
        if (rising & 0b100) != 0 {
            self.push_event(PalEvent::Confirm);
        }

        Ok(self.pop_event())
    }
}

/// Identifies which GPIO button failed during [`GpioKeypad::poll_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum KeypadPinError {
    NextPin,
    PrevPin,
    ConfirmPin,
}

impl fmt::Display for KeypadPinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NextPin => f.write_str("next button GPIO read error"),
            Self::PrevPin => f.write_str("prev button GPIO read error"),
            Self::ConfirmPin => f.write_str("confirm button GPIO read error"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for KeypadPinError {}
