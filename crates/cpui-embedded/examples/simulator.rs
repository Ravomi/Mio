//! Linux / Desktop interactive multi-tier hardware simulator + Hot-Reload + Serial HIL Sync!
//!
//! Run on Linux desktop:
//!   cargo run --release --features os --example simulator
//!
//! Live-sync desktop interactions & `examples/live_ui.cfg` edits directly to the physical
//! STM32C532CCT6 + 1.3" OLED over `/dev/ttyACM0`:
//!   cargo run --release --features os --example simulator -- --sync-serial /dev/ttyACM0
//!
//! Shortcuts inside simulator window:
//! - `1`: 128×64 1.3" SH1106/SSD1306 OLED (128 B stack page buffer)
//! - `2`: 284×240 CATCAT ST7789 RGB565 SPI TFT (2,272 B 4-line strip buffer)
//! - `3`: 480×320 Linux MPU / Desktop XRGB8888 surface
//! - `D`: Toggle dirty-rectangle wireframe inspector overlay
//! - `Tab` / `Up` / `Down` / `Enter` / `Left` / `Right` or Mouse Click: interact with widgets

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

use cpui_embedded::os::{OsPal, OsWindowConfig, run_window};
use cpui_embedded::pal::{InputTracker, Pal, PalEvent};
use cpui_embedded::{
    ButtonVariant, Canvas, Color, DamageList, FixedText, FrameStats, IRect, Input, Rgb565, Style,
    Theme, Tone, Ui, Xrgb8888, render_mono_pages, render_strips,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tier {
    Oled128x64,
    St7789Rgb565,
    Desktop480x320,
}

impl Tier {
    const fn size(self) -> (i32, i32) {
        match self {
            Self::Oled128x64 => (128, 64),
            Self::St7789Rgb565 => (284, 240),
            Self::Desktop480x320 => (480, 320),
        }
    }

    const fn label(self) -> &'static str {
        match self {
            Self::Oled128x64 => "Tier 1: 128x64 OLED (128B Page Buf)",
            Self::St7789Rgb565 => "Tier 2: 284x240 ST7789 RGB565 (2272B 4L Strip)",
            Self::Desktop480x320 => "Tier 3: 480x320 MPU/Desktop XRGB8888",
        }
    }
}

const MENU_ITEMS: &[&str] = &[
    "01. STM32C532 144MHz",
    "02. OLED 1.3 SH1106 I2C",
    "03. Page Buf: 128 Bytes",
    "04. Heap Alloc: 0 Bytes",
    "05. Hot-Reload: ACTIVE",
];

struct SimState {
    tier: Tier,
    tab: usize,
    title: String,
    progress_px: u32,
    slider_val: i32,
    stepper_val: i32,
    seg_mode: usize,
    radio_bus: u8,
    auto_sweep: bool,
    invert_oled: bool,
    show_grid_check: bool,
    selected_row: usize,
    wave_phase: u32,
    accent: Color,
    bar_fg: Color,
    last_stats: FrameStats,
    clicks: u32,
}

impl Default for SimState {
    fn default() -> Self {
        Self {
            tier: Tier::Oled128x64,
            tab: 0,
            title: String::new(),
            progress_px: 76,
            slider_val: 76,
            stepper_val: 48,
            seg_mode: 1,
            radio_bus: 1,
            auto_sweep: true,
            invert_oled: false,
            show_grid_check: true,
            selected_row: 0,
            wave_phase: 5,
            accent: Theme::DARK.accent,
            bar_fg: Theme::DARK.bar_fg,
            last_stats: FrameStats::default(),
            clicks: 0,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct DrawActions {
    bar_rect: IRect,
    focusable_count: usize,
    max_bar_px: u32,
    mutated: bool,
}

fn draw_shared_ui<C: Canvas + ?Sized>(
    canvas: &mut C,
    screen: IRect,
    state: &mut SimState,
    input: Input,
    focus_idx: usize,
    adjust_delta: i32,
) -> DrawActions {
    let compact = screen.width() <= 160;
    let theme = if compact {
        if state.invert_oled {
            Theme::MONO_LIGHT
        } else {
            Theme::MONO
        }
    } else {
        Theme {
            accent: state.accent,
            bar_fg: state.bar_fg,
            ..Theme::DARK
        }
    };

    let pad = if compact { 0 } else { 10 };
    let gap = if compact { 2 } else { 6 };
    let inner_w = screen.width() - pad * 2;
    let mut actions = DrawActions::default();

    let mut hdr = FixedText::<48>::new();
    if !state.title.is_empty() {
        hdr.push_str(&state.title);
    } else if compact {
        hdr.push_str("CPUI C532 ");
        hdr.push_u32(state.last_stats.bytes);
        hdr.push_str("B");
    } else {
        hdr.push_str("CPUI // ");
        hdr.push_u32(state.last_stats.bytes);
        hdr.push_str(" B flush");
    }

    let mut ui = Ui::new(canvas, screen, theme, input)
        .with_focus(focus_idx)
        .with_adjust(adjust_delta);
    let root_style = if compact {
        Style::new().gap(gap).bg(theme.bg)
    } else {
        Style::new().p(pad).gap(gap).bg(theme.bg).border(theme.border)
    };
    ui.col(
        root_style,
        |ui| {
            let tab_h = if compact { 11 } else { 20 };
            if ui
                .tabs(&["DASH", "COMP", "WAVE"], &mut state.tab, inner_w, tab_h)
                .changed()
            {
                actions.mutated = true;
            }

            if compact {
                actions.max_bar_px = (inner_w - 2).max(1) as u32;
                match state.tab {
                    0 => {
                        ui.label(hdr.as_str());
                        let clamped = state.progress_px.min(actions.max_bar_px);
                        actions.bar_rect = ui.bar_framed(inner_w, 8, clamped, theme.border).rect;
                        ui.row(Style::row().gap(2).h(11), |ui| {
                            let auto_lbl = if state.auto_sweep { "PAUS" } else { "AUTO" };
                            if ui.button(auto_lbl, Style::new().w(33).h(11)).clicked() {
                                state.auto_sweep = !state.auto_sweep;
                                actions.mutated = true;
                            }
                            if ui
                                .button_variant(
                                    "+12",
                                    ButtonVariant::Primary,
                                    Style::new().w(31).h(11),
                                )
                                .clicked()
                            {
                                state.progress_px =
                                    (state.progress_px + 12) % (actions.max_bar_px + 1);
                                actions.mutated = true;
                            }
                            if ui.button("INV", Style::new().w(30).h(11)).clicked() {
                                state.invert_oled = !state.invert_oled;
                                actions.mutated = true;
                            }
                            if ui.button("RST", Style::new().w(28).h(11)).clicked() {
                                state.progress_px = 0;
                                state.invert_oled = false;
                                actions.mutated = true;
                            }
                        });
                        let (_, hit) =
                            ui.list(MENU_ITEMS, 0, state.selected_row, 2, 9, Some(inner_w));
                        if let Some(r) = hit {
                            state.selected_row = r;
                            actions.mutated = true;
                        }
                    }
                    1 => {
                        ui.row(Style::row().gap(4).h(11), |ui| {
                            if ui.switch("AUTO", &mut state.auto_sweep).changed() {
                                actions.mutated = true;
                            }
                            if ui.checkbox("INV", &mut state.invert_oled).changed() {
                                actions.mutated = true;
                            }
                            ui.badge("OK", Tone::Success);
                        });
                        ui.row(Style::row().gap(4).h(11), |ui| {
                            ui.label("SLD");
                            if ui.slider(102, &mut state.slider_val, 0..=126).changed() {
                                state.progress_px = state.slider_val as u32;
                                actions.mutated = true;
                            }
                        });
                        ui.row(Style::row().gap(4).h(11), |ui| {
                            if ui.radio("400K", &mut state.radio_bus, 0).changed() {
                                actions.mutated = true;
                            }
                            if ui.radio("TURBO", &mut state.radio_bus, 1).changed() {
                                actions.mutated = true;
                            }
                        });
                        ui.steps(&["PAL", "UI", "SYNC"], 2, inner_w);
                    }
                    _ => {
                        ui.row(Style::row().gap(4).h(11), |ui| {
                            ui.spinner(state.wave_phase);
                            ui.label("CPUI CANVAS WAVE");
                        });
                        let phase = state.wave_phase as i32;
                        ui.canvas_area(inner_w, 17, |c, r, th| {
                            c.stroke_rect(r, 1, th.border);
                            let mid_y = r.y0 + r.height() / 2;
                            c.draw_hline(r.x0 + 1, mid_y, r.width() - 2, th.border);
                            for dx in 1..(r.width() - 1) {
                                let t = (dx * 2 + phase * 3).rem_euclid(28);
                                let tri = if t < 14 { t - 7 } else { 21 - t };
                                let py = (mid_y + tri).clamp(r.y0 + 1, r.y1 - 2);
                                c.fill_rect(IRect::new(r.x0 + dx, py, 1, 2), th.accent);
                            }
                        });
                        ui.table(
                            &["TIER", "RAM BUF"],
                            &[["OLED 128x64", "128 B"]],
                            inner_w,
                            9,
                        );
                    }
                }
            } else {
                // Rich wide layout for 284x240 ST7789 & 480x320 MPU/Desktop!
                let bar_w = inner_w.min(252);
                actions.max_bar_px = bar_w.max(1) as u32;
                ui.row(Style::row().gap(8).h(14), |ui| {
                    ui.heading(hdr.as_str());
                    ui.badge("NO_STD", Tone::Info);
                    ui.badge("0 HEAP", Tone::Success);
                });

                match state.tab {
                    0 => {
                        let clamped = state.progress_px.min(actions.max_bar_px);
                        actions.bar_rect = ui.bar(bar_w, 24, clamped).rect;

                        ui.row(Style::row().gap(6).h(20), |ui| {
                            let auto_lbl = if state.auto_sweep { "PAUSE" } else { "AUTO" };
                            if ui
                                .button_variant(
                                    auto_lbl,
                                    ButtonVariant::Primary,
                                    Style::new().w(62).h(20).rounded(1),
                                )
                                .clicked()
                            {
                                state.auto_sweep = !state.auto_sweep;
                                actions.mutated = true;
                            }
                            if ui
                                .button("+16 PX", Style::new().w(62).h(20).rounded(1))
                                .clicked()
                            {
                                state.progress_px =
                                    (state.progress_px + 16) % (actions.max_bar_px + 1);
                                actions.mutated = true;
                            }
                            if ui
                                .button_variant(
                                    "RESET",
                                    ButtonVariant::Outline,
                                    Style::new().w(60).h(20).rounded(1),
                                )
                                .clicked()
                            {
                                state.progress_px = 0;
                                actions.mutated = true;
                            }
                            ui.kbd("1-3");
                            ui.kbd("D");
                        });

                        ui.row(Style::row().gap(10).h(13), |ui| {
                            if ui.switch("Auto Sweep", &mut state.auto_sweep).changed() {
                                actions.mutated = true;
                            }
                            if ui
                                .checkbox("Dirty Partial", &mut state.show_grid_check)
                                .changed()
                            {
                                actions.mutated = true;
                            }
                        });

                        ui.divider();
                        let rows = if screen.height() >= 300 { 6 } else { 4 };
                        let (_, hit) =
                            ui.list(MENU_ITEMS, 0, state.selected_row, rows, 18, Some(inner_w));
                        if let Some(r) = hit {
                            state.selected_row = r;
                            actions.mutated = true;
                        }
                    }
                    1 => {
                        if ui
                            .segmented(&["ECO 60Hz", "FAST 400K", "TURBO MAX"], &mut state.seg_mode, inner_w, 18)
                            .changed()
                        {
                            actions.mutated = true;
                        }
                        ui.row(Style::row().gap(8).h(13), |ui| {
                            ui.label("Slider:");
                            if ui.slider(140, &mut state.slider_val, 0..=252).changed() {
                                state.progress_px = state.slider_val as u32;
                                actions.mutated = true;
                            }
                            if ui.number_input(&mut state.stepper_val, 0..=200, 5).changed() {
                                actions.mutated = true;
                            }
                        });
                        ui.row(Style::row().gap(10).h(13), |ui| {
                            if ui.radio("I2C SH1106", &mut state.radio_bus, 0).changed() {
                                actions.mutated = true;
                            }
                            if ui.radio("SPI ST7789", &mut state.radio_bus, 1).changed() {
                                actions.mutated = true;
                            }
                            if ui.radio("FB0 XRGB", &mut state.radio_bus, 2).changed() {
                                actions.mutated = true;
                            }
                        });
                        ui.alert(
                            Tone::Success,
                            "CPUI Components Ready",
                            "Same no_std widgets across MCU + Linux MPU + Desktop",
                        );
                        ui.steps(&["1.PAL", "2.LAYOUT", "3.STRIP", "4.FLUSH"], 3, inner_w);
                    }
                    _ => {
                        ui.row(Style::row().gap(6).h(13), |ui| {
                            ui.spinner(state.wave_phase);
                            ui.label("Real-Time CPU Strip Canvas + Metrics Table");
                        });
                        let phase = state.wave_phase as i32;
                        let ch = if screen.height() >= 300 { 96 } else { 54 };
                        ui.canvas_area(inner_w, ch, |c, r, th| {
                            c.fill_rect(r, th.surface);
                            c.stroke_rect(r, 1, th.border);
                            let mid_y = r.y0 + r.height() / 2;
                            c.draw_hline(r.x0 + 1, mid_y, r.width() - 2, th.border);
                            let amp = (r.height() / 2 - 4).max(4);
                            for dx in 2..(r.width() - 2) {
                                let t = (dx + phase * 3).rem_euclid(40);
                                let tri = if t < 20 { t - 10 } else { 30 - t };
                                let py = mid_y + (tri * amp) / 10;
                                c.fill_rect(
                                    IRect::new(r.x0 + dx, py.clamp(r.y0 + 2, r.y1 - 4), 2, 2),
                                    th.bar_fg,
                                );
                            }
                        });
                        ui.table(
                            &["TARGET", "BUFFER", "DELTA FLUSH"],
                            &[
                                ["STM32C532 + OLED", "128 B stack", "2-16 B / step"],
                                ["ESP32-C3 + ST7789", "2272 B (4L)", "64 B / +1px"],
                                ["Linux /dev/fb0", "Dirty Strip", "Exact rect"],
                            ],
                            inner_w,
                            16,
                        );
                    }
                }
            }
        },
    );
    actions.focusable_count = ui.focusable_count();
    actions
}

fn render_current_tier<const N: usize>(
    pal: &mut OsPal,
    damage: &DamageList<N>,
    state: &mut SimState,
    input: Input,
    focus_idx: usize,
    adjust_delta: i32,
) -> (FrameStats, DrawActions) {
    let screen = pal.screen_bounds();
    let mut merged = DrawActions::default();
    let mut first = true;

    let stats = match state.tier {
        Tier::Oled128x64 => {
            let mut page_buf = [0u8; 128];
            let clear = if state.invert_oled {
                Color::WHITE
            } else {
                Color::BLACK
            };
            render_mono_pages(damage, 64, clear, &mut page_buf, pal.display(), |c| {
                let frame_in = if first { input } else { Input::default() };
                let adj = if first { adjust_delta } else { 0 };
                first = false;
                let a = draw_shared_ui(c, screen, state, frame_in, focus_idx, adj);
                merged.bar_rect = a.bar_rect;
                merged.focusable_count = a.focusable_count;
                merged.max_bar_px = a.max_bar_px;
                merged.mutated |= a.mutated;
            })
            .unwrap()
        }
        Tier::St7789Rgb565 => {
            let mut strip_buf = [Rgb565::BLACK; 284 * 4];
            render_strips(damage, Theme::DARK.bg, &mut strip_buf, pal.display(), |c| {
                let frame_in = if first { input } else { Input::default() };
                let adj = if first { adjust_delta } else { 0 };
                first = false;
                let a = draw_shared_ui(c, screen, state, frame_in, focus_idx, adj);
                merged.bar_rect = a.bar_rect;
                merged.focusable_count = a.focusable_count;
                merged.max_bar_px = a.max_bar_px;
                merged.mutated |= a.mutated;
            })
            .unwrap()
        }
        Tier::Desktop480x320 => {
            let mut strip_buf = vec![Xrgb8888::BLACK; 480 * 32];
            render_strips(damage, Theme::DARK.bg, &mut strip_buf, pal.display(), |c| {
                let frame_in = if first { input } else { Input::default() };
                let adj = if first { adjust_delta } else { 0 };
                first = false;
                let a = draw_shared_ui(c, screen, state, frame_in, focus_idx, adj);
                merged.bar_rect = a.bar_rect;
                merged.focusable_count = a.focusable_count;
                merged.max_bar_px = a.max_bar_px;
                merged.mutated |= a.mutated;
            })
            .unwrap()
        }
    };

    (stats, merged)
}

struct HotReloadWatcher {
    path: PathBuf,
    last_mtime: Option<SystemTime>,
    last_check: Instant,
}

impl HotReloadWatcher {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            last_mtime: None,
            last_check: Instant::now() - Duration::from_secs(1),
        }
    }

    fn poll(&mut self, state: &mut SimState) -> bool {
        if self.last_check.elapsed() < Duration::from_millis(100) {
            return false;
        }
        self.last_check = Instant::now();
        let Ok(meta) = fs::metadata(&self.path) else {
            return false;
        };
        let Ok(mtime) = meta.modified() else {
            return false;
        };
        if self.last_mtime == Some(mtime) {
            return false;
        }
        self.last_mtime = Some(mtime);
        let Ok(text) = fs::read_to_string(&self.path) else {
            return false;
        };
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "title" => state.title = val.to_string(),
                "progress" => {
                    if let Ok(n) = val.parse::<u32>() {
                        state.progress_px = n;
                    }
                }
                "auto_sweep" => state.auto_sweep = matches!(val, "true" | "1" | "yes"),
                "invert_oled" => state.invert_oled = matches!(val, "true" | "1" | "yes"),
                "accent_hex" => {
                    if let Ok(hex) = u32::from_str_radix(val.trim_start_matches("0x"), 16) {
                        state.accent = Color::from_hex(hex);
                    }
                }
                "bar_fg_hex" => {
                    if let Ok(hex) = u32::from_str_radix(val.trim_start_matches("0x"), 16) {
                        state.bar_fg = Color::from_hex(hex);
                    }
                }
                "tab" => {
                    if let Ok(n) = val.parse::<usize>() {
                        state.tab = n.min(2);
                    }
                }
                _ => {}
            }
        }
        eprintln!("[HOT-RELOAD] Applied {}", self.path.display());
        true
    }
}

struct SerialHilSync {
    port: Option<File>,
}

impl SerialHilSync {
    fn open(path: Option<&str>) -> Self {
        let Some(dev) = path else {
            return Self { port: None };
        };
        let _ = Command::new("stty")
            .args(["-F", dev, "115200", "raw", "-echo"])
            .status();
        match OpenOptions::new().write(true).open(dev) {
            Ok(f) => {
                eprintln!("[HIL-SYNC] Connected live to physical MCU over {dev}");
                Self { port: Some(f) }
            }
            Err(e) => {
                eprintln!("[HIL-SYNC] Could not open {dev}: {e}");
                Self { port: None }
            }
        }
    }

    fn push_state(&mut self, state: &SimState) {
        let Some(f) = self.port.as_mut() else {
            return;
        };
        let title = if state.title.is_empty() {
            "CPUI DESKTOP SYNC"
        } else {
            state.title.as_str()
        };
        let clipped_title: String = title.chars().take(18).collect();
        let pkt = format!(
            "!M:{}\n!A:{}\n!I:{}\n!P:{}\n!T:{}\n",
            state.tab,
            state.auto_sweep as u8,
            state.invert_oled as u8,
            state.progress_px.min(122),
            clipped_title
        );
        let _ = f.write_all(pkt.as_bytes());
        let _ = f.flush();
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let mut verify_dir: Option<PathBuf> = None;
    let mut serial_dev: Option<String> = None;
    let mut watch_path = if Path::new("examples/live_ui.cfg").exists() {
        PathBuf::from("examples/live_ui.cfg")
    } else {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/live_ui.cfg"))
    };

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--verify-screenshots" if i + 1 < args.len() => {
                verify_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--sync-serial" if i + 1 < args.len() => {
                serial_dev = Some(args[i + 1].clone());
                i += 2;
            }
            "--watch" if i + 1 < args.len() => {
                watch_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            _ => {
                i += 1;
            }
        }
    }

    if let Some(ref dir) = verify_dir {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }

    let mut state = SimState::default();
    let mut watcher = HotReloadWatcher::new(watch_path);
    if verify_dir.is_none() {
        let _ = watcher.poll(&mut state);
    }
    let mut hil = SerialHilSync::open(serial_dev.as_deref());
    if serial_dev.is_some() {
        hil.push_state(&state);
    }

    let (init_w, init_h) = state.tier.size();
    let pal = OsPal::new(init_w, init_h);
    let mut tracker = InputTracker::new();
    let mut last_actions = DrawActions {
        max_bar_px: 120,
        ..DrawActions::default()
    };
    let mut sweep_dir: i32 = 1;
    let mut last_step = Instant::now();
    let mut verify_stage = 0u32;

    let cfg = OsWindowConfig {
        title: format!("cpui-embedded // {}", state.tier.label()),
        window_width: 760,
        window_height: 540,
        frame_interval: Duration::from_millis(16),
        show_dirty_overlay: false,
    };

    run_window(
        cfg,
        pal,
        |ch, pal, show_dirty| match ch {
            "1" => pal.set_panel_size(128, 64),
            "2" => pal.set_panel_size(284, 240),
            "3" => pal.set_panel_size(480, 320),
            "d" | "D" => {
                *show_dirty = !*show_dirty;
                pal.push_event(PalEvent::RedrawRequested);
            }
            _ => {}
        },
        |pal, ctx| {
            // Automated real-window multi-tier render & interaction verification pipeline
            if let Some(ref out_dir) = verify_dir {
                match verify_stage {
                    0 => {
                        state.tier = Tier::Oled128x64;
                        state.tab = 0;
                        state.title.clear();
                        state.progress_px = 78;
                        pal.set_panel_size(128, 64);
                    }
                    1 => {
                        let _ = pal
                            .framebuffer()
                            .save_png(Path::new(out_dir).join("sim_tier1_oled_128x64.png"), 4, false);
                        state.tab = 1;
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    2 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("sim_tier1_oled_components.png"),
                            4,
                            false,
                        );
                        state.tier = Tier::St7789Rgb565;
                        state.tab = 0;
                        state.progress_px = 160;
                        pal.set_panel_size(284, 240);
                    }
                    3 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("sim_tier2_st7789_284x240.png"),
                            2,
                            false,
                        );
                        *ctx.show_dirty_overlay = true;
                        pal.push_event(PalEvent::Adjust(1));
                    }
                    4 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("sim_tier2_st7789_dirty_64b.png"),
                            2,
                            true,
                        );
                        *ctx.show_dirty_overlay = false;
                        state.tier = Tier::Desktop480x320;
                        state.tab = 1;
                        state.progress_px = 196;
                        pal.set_panel_size(480, 320);
                    }
                    5 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("sim_tier3_desktop_components.png"),
                            1,
                            false,
                        );
                        state.tab = 2;
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    6 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("sim_tier3_desktop_wave_table.png"),
                            1,
                            false,
                        );
                        ctx.request_exit();
                    }
                    _ => {}
                }
                verify_stage += 1;
            }

            let bounds = pal.screen_bounds();
            let expected_tier = match (bounds.width(), bounds.height()) {
                (128, 64) => Tier::Oled128x64,
                (284, 240) => Tier::St7789Rgb565,
                _ => Tier::Desktop480x320,
            };
            let mut full_dirty = false;
            if expected_tier != state.tier {
                state.tier = expected_tier;
                full_dirty = true;
            }

            if verify_dir.is_none() && watcher.poll(&mut state) {
                full_dirty = true;
                hil.push_state(&state);
            }

            let frame = tracker.poll_frame(pal).unwrap();
            let old_progress = state.progress_px;

            let non_adjust_interaction = frame.interacted && frame.adjust_delta == 0;
            if non_adjust_interaction || frame.redraw_requested || (frame.adjust_delta != 0 && state.tab != 0) {
                full_dirty = true;
            }

            let max_px = last_actions.max_bar_px.max(1);
            if state.tab == 0 && frame.adjust_delta != 0 {
                state.progress_px =
                    (state.progress_px as i32 + frame.adjust_delta).clamp(0, max_px as i32) as u32;
                hil.push_state(&state);
            } else if verify_dir.is_none() && last_step.elapsed() >= Duration::from_millis(32) {
                last_step = Instant::now();
                if state.tab == 2 {
                    state.wave_phase = state.wave_phase.wrapping_add(1);
                    full_dirty = true;
                } else if state.tab == 0 && state.auto_sweep {
                    let mut next = state.progress_px as i32 + sweep_dir * 2;
                    if next >= max_px as i32 {
                        next = max_px as i32;
                        sweep_dir = -1;
                    } else if next <= 0 {
                        next = 0;
                        sweep_dir = 1;
                    }
                    state.progress_px = next as u32;
                }
            }

            let mut damage = DamageList::<8>::with_bounds(bounds);
            if full_dirty {
                damage.push(bounds);
            } else if state.tab == 0
                && state.progress_px != old_progress
                && let Some(d) = last_actions
                    .bar_rect
                    .bar_damage(old_progress, state.progress_px)
            {
                damage.push(d);
            }

            if damage.is_empty() {
                return;
            }

            pal.display().clear_dirty_overlay();
            let (stats, actions) = render_current_tier(
                pal,
                &damage,
                &mut state,
                frame.ui,
                frame.focus_index,
                frame.adjust_delta,
            );
            state.last_stats = stats;
            last_actions = actions;
            tracker.sync_focusable_count(actions.focusable_count);

            if actions.mutated {
                state.clicks += 1;
                hil.push_state(&state);
                let mut full = DamageList::<2>::with_bounds(bounds);
                full.push(bounds);
                pal.display().clear_dirty_overlay();
                let (st2, act2) = render_current_tier(
                    pal,
                    &full,
                    &mut state,
                    Input::default(),
                    frame.focus_index,
                    0,
                );
                state.last_stats = st2;
                last_actions = act2;
                tracker.sync_focusable_count(act2.focusable_count);
            }

            ctx.set_title(&format!(
                "cpui-embedded // {} | last flush: {} B ({} rects) [1/2/3 tier, D dirty]",
                state.tier.label(),
                state.last_stats.bytes,
                state.last_stats.flushes
            ));
        },
    )
}
