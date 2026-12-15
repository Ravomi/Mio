//! Pixel formats and color conversions for MCU (`Mono1`, `Rgb565`) and MPU/Desktop (`Xrgb8888`).

/// Device-independent sRGB color with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);

    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn from_hex(hex: u32) -> Self {
        Self::rgb(
            ((hex >> 16) & 0xFF) as u8,
            ((hex >> 8) & 0xFF) as u8,
            (hex & 0xFF) as u8,
        )
    }

    /// Approximate luma (0..=255) using integer arithmetic (BT.601 weights).
    #[inline]
    pub const fn luma(self) -> u8 {
        ((77u32 * self.r as u32 + 150u32 * self.g as u32 + 29u32 * self.b as u32) >> 8) as u8
    }

    #[inline]
    pub const fn to_mono1(self) -> Mono1 {
        Mono1(self.luma() >= 128)
    }

    #[inline]
    pub const fn to_rgb565(self) -> Rgb565 {
        let r = ((self.r as u16) >> 3) << 11;
        let g = ((self.g as u16) >> 2) << 5;
        let b = (self.b as u16) >> 3;
        Rgb565(r | g | b)
    }

    #[inline]
    pub const fn to_xrgb8888(self) -> Xrgb8888 {
        Xrgb8888(((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32))
    }

    /// Linearly interpolates between `self` and `other` by `t` (`0.0..=1.0`).
    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp_u8 = |a: u8, b: u8| -> u8 {
            let af = a as f32;
            let bf = b as f32;
            (af + (bf - af) * t + 0.5) as u8
        };
        Self {
            r: lerp_u8(self.r, other.r),
            g: lerp_u8(self.g, other.g),
            b: lerp_u8(self.b, other.b),
            a: lerp_u8(self.a, other.a),
        }
    }

    /// Fast integer alpha blend of `fg` (`alpha` in `0..=255`) over `bg` (`0` floating-point ops).
    #[inline]
    pub const fn blend_over(bg: Self, fg: Self, alpha: u8) -> Self {
        if alpha == 0 {
            return bg;
        }
        if alpha == 255 {
            return fg;
        }
        let a = alpha as u32 + 1;
        let inv = 257 - a;
        Self {
            r: ((bg.r as u32 * inv + fg.r as u32 * a) >> 8) as u8,
            g: ((bg.g as u32 * inv + fg.g as u32 * a) >> 8) as u8,
            b: ((bg.b as u32 * inv + fg.b as u32 * a) >> 8) as u8,
            a: 255,
        }
    }
}

/// 1-bit monochrome pixel for u8g2-class OLED/LCD panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct Mono1(pub bool);

impl Mono1 {
    pub const OFF: Self = Self(false);
    pub const ON: Self = Self(true);
}

/// 16-bit RGB565 pixel for SPI TFT MCUs (e.g. ST7789) and low-memory Linux MPUs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct Rgb565(pub u16);

impl Rgb565 {
    pub const BLACK: Self = Self(0x0000);
    pub const WHITE: Self = Self(0xFFFF);

    #[inline]
    pub const fn to_be_bytes(self) -> [u8; 2] {
        self.0.to_be_bytes()
    }

    #[inline]
    pub const fn to_le_bytes(self) -> [u8; 2] {
        self.0.to_le_bytes()
    }
}

/// 32-bit XRGB8888 pixel (`0x00RRGGBB`) for Linux `/dev/fb0`, DRM/KMS, and desktop `softbuffer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[repr(transparent)]
pub struct Xrgb8888(pub u32);

impl Xrgb8888 {
    pub const BLACK: Self = Self(0x0000_0000);
    pub const WHITE: Self = Self(0x00FF_FFFF);
}

/// Target pixel type supported by generic CPU strip buffers.
pub trait Pixel: Copy + Eq + Default {
    fn from_color(color: Color) -> Self;
    fn to_color(self) -> Color;
}

impl Pixel for Mono1 {
    #[inline]
    fn from_color(color: Color) -> Self {
        color.to_mono1()
    }

    #[inline]
    fn to_color(self) -> Color {
        if self.0 { Color::WHITE } else { Color::BLACK }
    }
}

impl Pixel for Rgb565 {
    #[inline]
    fn from_color(color: Color) -> Self {
        color.to_rgb565()
    }

    #[inline]
    fn to_color(self) -> Color {
        let r5 = ((self.0 >> 11) & 0x1F) as u8;
        let g6 = ((self.0 >> 5) & 0x3F) as u8;
        let b5 = (self.0 & 0x1F) as u8;
        Color::rgb(
            (r5 << 3) | (r5 >> 2),
            (g6 << 2) | (g6 >> 4),
            (b5 << 3) | (b5 >> 2),
        )
    }
}

impl Pixel for Xrgb8888 {
    #[inline]
    fn from_color(color: Color) -> Self {
        color.to_xrgb8888()
    }

    #[inline]
    fn to_color(self) -> Color {
        Color::rgb(
            ((self.0 >> 16) & 0xFF) as u8,
            ((self.0 >> 8) & 0xFF) as u8,
            (self.0 & 0xFF) as u8,
        )
    }
}
