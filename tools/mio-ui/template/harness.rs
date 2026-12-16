//! Deterministic headless UI replay harness driving `mio_embedded` strip/page rasterizers.

use super::{model::PanelModel, view};
use mio_embedded::{
    DamageList, DisplaySink, FrameStats, IRect, MonoPageSink, Pixel, Rgb565, Theme, Xrgb8888,
    render_mono_pages, render_strips,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayFrame {
    pub frame: usize,
    pub step: &'static str,
    pub battery_pct: u8,
    pub connected: bool,
    pub alert_open: bool,
    pub focus_id: &'static str,
    pub saved_brightness: u8,
    pub draft_brightness: u8,
    pub commit_count: u32,
    pub flushes: u32,
    pub bytes: u32,
    pub mismatched_pixels: u32,
    pub pixel_hash: u64,
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

struct MonoFb {
    w: usize,
    pages: Vec<u8>,
}

impl MonoFb {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            pages: vec![0; (h / 8) * w],
        }
    }

    fn hash(&self) -> u64 {
        fnv1a64(&self.pages)
    }

    fn diff_bits(&self, other: &Self) -> u32 {
        self.pages
            .iter()
            .zip(&other.pages)
            .map(|(a, b)| (a ^ b).count_ones())
            .sum()
    }
}

impl MonoPageSink for MonoFb {
    type Error = ();
    fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), ()> {
        let start = (page as usize) * self.w + (x0 as usize);
        self.pages[start..start + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

struct StripFb<P> {
    w: usize,
    pixels: Vec<P>,
}

impl<P: Copy + Default> StripFb<P> {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            pixels: vec![P::default(); w * h],
        }
    }
}

impl<P: Pixel> DisplaySink<P> for StripFb<P> {
    type Error = ();
    fn flush(&mut self, rect: IRect, src: &[P]) -> Result<(), ()> {
        let rw = rect.width() as usize;
        let rh = rect.height() as usize;
        for row in 0..rh {
            let dst_off = ((rect.y0 as usize) + row) * self.w + (rect.x0 as usize);
            let src_off = row * rw;
            self.pixels[dst_off..dst_off + rw].copy_from_slice(&src[src_off..src_off + rw]);
        }
        Ok(())
    }
}

fn hash_rgb565(pixels: &[Rgb565]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in pixels {
        for b in p.0.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

fn hash_xrgb(pixels: &[Xrgb8888]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in pixels {
        for b in p.0.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

enum SurfaceSim {
    Oled {
        screen: IRect,
        fb: MonoFb,
    },
    Rgb565 {
        screen: IRect,
        fb: StripFb<Rgb565>,
    },
    Desktop {
        screen: IRect,
        fb: StripFb<Xrgb8888>,
    },
}

impl SurfaceSim {
    fn new(display: &str) -> Result<Self, String> {
        match display {
            "oled" => Ok(Self::Oled {
                screen: IRect::new(0, 0, 128, 64),
                fb: MonoFb::new(128, 64),
            }),
            "rgb565" => Ok(Self::Rgb565 {
                screen: IRect::new(0, 0, 284, 240),
                fb: StripFb::new(284, 240),
            }),
            "desktop" => Ok(Self::Desktop {
                screen: IRect::new(0, 0, 480, 320),
                fb: StripFb::new(480, 320),
            }),
            other => Err(format!("未知显示档位 `{other}`")),
        }
    }

    fn screen(&self) -> IRect {
        match self {
            Self::Oled { screen, .. }
            | Self::Rgb565 { screen, .. }
            | Self::Desktop { screen, .. } => *screen,
        }
    }

    fn render_damage(&mut self, damage: &DamageList<8>, model: &PanelModel) -> (FrameStats, u64) {
        let clear = Theme::DARK.bg;
        match self {
            Self::Oled { screen, fb } => {
                let mut page_buf = [0u8; 128];
                let stats = render_mono_pages(
                    damage,
                    screen.height(),
                    clear,
                    &mut page_buf,
                    fb,
                    |c| view::draw(model, c, *screen),
                )
                .unwrap();
                (stats, fb.hash())
            }
            Self::Rgb565 { screen, fb } => {
                let mut strip_buf = [Rgb565::default(); 284 * 4];
                let stats = render_strips(damage, clear, &mut strip_buf, fb, |c| {
                    view::draw(model, c, *screen);
                })
                .unwrap();
                (stats, hash_rgb565(&fb.pixels))
            }
            Self::Desktop { screen, fb } => {
                let mut strip_buf = vec![Xrgb8888::default(); 480 * 8];
                let stats = render_strips(damage, clear, &mut strip_buf, fb, |c| {
                    view::draw(model, c, *screen);
                })
                .unwrap();
                (stats, hash_xrgb(&fb.pixels))
            }
        }
    }

    fn render_partial_and_compare(&mut self, dirty: IRect, model: &PanelModel) -> (FrameStats, u32, u64) {
        let screen = self.screen();
        let mut dmg = DamageList::<8>::with_bounds(screen);
        dmg.push(dirty);
        let (stats, hash) = self.render_damage(&dmg, model);

        // Fresh full-screen reference render to verify zero ghost pixels (RT-03 / B02).
        let mut ref_sim = Self::new(match self {
            Self::Oled { .. } => "oled",
            Self::Rgb565 { .. } => "rgb565",
            Self::Desktop { .. } => "desktop",
        })
        .unwrap();
        let mut full_dmg = DamageList::<8>::with_bounds(screen);
        full_dmg.push(screen);
        let _ = ref_sim.render_damage(&full_dmg, model);

        let mismatched = match (&*self, &ref_sim) {
            (Self::Oled { fb: a, .. }, Self::Oled { fb: b, .. }) => a.diff_bits(b),
            (Self::Rgb565 { fb: a, .. }, Self::Rgb565 { fb: b, .. }) => a
                .pixels
                .iter()
                .zip(&b.pixels)
                .filter(|(x, y)| x != y)
                .count() as u32,
            (Self::Desktop { fb: a, .. }, Self::Desktop { fb: b, .. }) => a
                .pixels
                .iter()
                .zip(&b.pixels)
                .filter(|(x, y)| x != y)
                .count() as u32,
            _ => unreachable!(),
        };
        (stats, mismatched, hash)
    }
}

fn snapshot(
    frame: usize,
    step: &'static str,
    model: &PanelModel,
    stats: FrameStats,
    mismatched_pixels: u32,
    pixel_hash: u64,
) -> ReplayFrame {
    ReplayFrame {
        frame,
        step,
        battery_pct: model.battery_pct,
        connected: model.connected,
        alert_open: model.alert_open,
        focus_id: model.focus_id,
        saved_brightness: model.saved_brightness,
        draft_brightness: model.draft_brightness,
        commit_count: model.commit_count,
        flushes: stats.flushes,
        bytes: stats.bytes,
        mismatched_pixels,
        pixel_hash,
    }
}

pub fn run_replay(display: &str, case: &str) -> Result<Vec<ReplayFrame>, String> {
    let mut sim = SurfaceSim::new(display)?;
    let screen = sim.screen();
    let mut full = DamageList::<8>::with_bounds(screen);
    full.push(screen);

    let mut model = PanelModel::new();
    let mut frames = Vec::new();

    match case {
        "dashboard" => {
            // Frame 0: Initial home screen (battery 100%, connected, brightness 70%).
            let (s0, h0) = sim.render_damage(&full, &model);
            frames.push(snapshot(0, "home_100pct", &model, s0, 0, h0));

            // Frame 1: Battery drops 100% -> 9%; partial dirty update must leave 0 ghost pixels.
            model.set_battery(9);
            let dirty = view::status_header_rect(screen);
            let (s1, diff1, h1) = sim.render_partial_and_compare(dirty, &model);
            frames.push(snapshot(1, "battery_9pct_partial", &model, s1, diff1, h1));

            // Frame 2: Enter settings and adjust draft brightness 70% -> 85% (0 commits).
            model.open_settings();
            model.adjust_draft(15);
            let (s2, h2) = sim.render_damage(&full, &model);
            frames.push(snapshot(2, "edit_brightness_85", &model, s2, 0, h2));

            // Frame 3: Disconnect modal alert appears; focus/draft stay intact, blocked save does 0 commits.
            model.trigger_disconnect();
            let _ = model.confirm_save();
            let (s3, h3) = sim.render_damage(&full, &model);
            frames.push(snapshot(3, "disconnect_alert_isolated", &model, s3, 0, h3));

            // Frame 4: Reconnect, dismiss alert, confirm Save ONCE across multi-strip redraw (commit_count == 1).
            model.reconnect();
            model.dismiss_alert();
            let _ = model.confirm_save();
            let (s4, h4) = sim.render_damage(&full, &model);
            frames.push(snapshot(4, "reconnect_and_save_once", &model, s4, 0, h4));

            // Frame 5: 100 consecutive idle ticks produce 0 flushes and 0 bytes (RT-04).
            let idle = DamageList::<8>::with_bounds(screen);
            let mut total_idle = FrameStats::default();
            let mut h5 = h4;
            for _ in 0..100 {
                let (st, hh) = sim.render_damage(&idle, &model);
                total_idle.flushes += st.flushes;
                total_idle.bytes += st.bytes;
                total_idle.pixels += st.pixels;
                h5 = hh;
            }
            frames.push(snapshot(5, "idle_100_ticks_zero_flush", &model, total_idle, 0, h5));
        }
        "blank" => {
            let (s0, h0) = sim.render_damage(&full, &model);
            frames.push(snapshot(0, "blank_initial", &model, s0, 0, h0));

            let idle = DamageList::<8>::with_bounds(screen);
            let (s1, h1) = sim.render_damage(&idle, &model);
            frames.push(snapshot(1, "blank_idle", &model, s1, 0, h1));
        }
        other => {
            return Err(format!(
                "未知回放用例 `{other}`（支持 `dashboard` 或 `blank`）"
            ));
        }
    }

    Ok(frames)
}
