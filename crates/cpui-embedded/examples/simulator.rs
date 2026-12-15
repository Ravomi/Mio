//! Linux / Desktop interactive multi-tier hardware simulator + Animator + Hot-Reload + Serial HIL Sync!
//!
//! Run on Linux desktop:
//!   cargo run --release -p cpui-embedded --features os --example simulator
//!
//! Live-sync desktop interactions & `examples/live_ui.cfg` edits directly to the physical
//! STM32C532CCT6 + 1.3" OLED over `/dev/ttyACM0`:
//!   cargo run --release -p cpui-embedded --features os --example simulator -- --sync-serial /dev/ttyACM0
//!
//! Shortcuts inside simulator window:
//! - `1`: 128×64 1.3" SH1106/SSD1306 OLED (128 B stack page buffer)
//! - `2`: 284×240 CATCAT ST7789 RGB565 SPI TFT (2,272 B 4-line strip buffer)
//! - `3`: 480×320 Linux MPU / Desktop XRGB8888 surface
//! - `D`: Toggle dirty-rectangle wireframe inspector overlay
//! - `T`: Toggle spring-animated Toast notification overlay
//! - `M`: Toggle animated Modal Dialog popup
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
    AnimContext, Animator, ButtonVariant, Canvas, Color, DamageList, DialogAction, FixedText,
    FrameStats, IRect, IconName, Input, Rgb565, StatusState, Style, Theme, Tone, Ui, Xrgb8888,
    render_mono_pages, render_strips,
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
    "02. OLED 1.3 SH1106 94FPS",
    "03. CPUI v0.3 Animator",
    "04. 298 Vector Icons",
    "05. 128B Stack / 0 Heap",
    "06. Smooth Glide List",
];

struct SimState {
    tier: Tier,
    tab: usize,
    title: String,
    progress_px: u32,
    slider_val: i32,
    stepper_val: i32,
    gauge_pct: u8,
    seg_mode: usize,
    bus_sel: usize,
    page_idx: usize,
    radio_bus: u8,
    anim_on: bool,
    auto_sweep: bool,
    invert_oled: bool,
    show_grid_check: bool,
    drawer_open: bool,
    accordion_active: Option<usize>,
    tree_open: bool,
    toast_open: bool,
    dialog_open: bool,
    selected_row: usize,
    scroll_row: usize,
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
            gauge_pct: 76,
            seg_mode: 1,
            bus_sel: 1,
            page_idx: 1,
            radio_bus: 1,
            anim_on: true,
            auto_sweep: true,
            invert_oled: false,
            show_grid_check: true,
            drawer_open: true,
            accordion_active: Some(0),
            tree_open: true,
            toast_open: false,
            dialog_open: false,
            selected_row: 0,
            scroll_row: 0,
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

#[allow(clippy::too_many_arguments)]
fn draw_shared_ui<C: Canvas + ?Sized>(
    canvas: &mut C,
    screen: IRect,
    state: &mut SimState,
    anim: Option<&mut (dyn AnimContext + 'static)>,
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

    let pad = if compact { 0 } else { 8 };
    let gap = if compact { 1 } else { 5 };
    let inner_w = screen.width() - pad * 2;
    let mut actions = DrawActions::default();

    let mut hdr = FixedText::<48>::new();
    if !state.title.is_empty() {
        hdr.push_str(&state.title);
    } else if compact {
        hdr.push_str("CPUI 0.3 ");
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
    if let Some(a) = anim {
        ui = ui.with_animator(a);
    }

    let root_style = if compact {
        Style::new().gap(gap).bg(theme.bg)
    } else {
        Style::new()
            .p(pad)
            .gap(gap)
            .bg(theme.bg)
            .border(theme.border)
    };

    ui.col(root_style, |ui| {
        let tab_h = if compact { 11 } else { 18 };
        if ui
            .tabs(
                &["DASH", "CTRL", "TREE", "DIAL"],
                &mut state.tab,
                inner_w,
                tab_h,
            )
            .changed()
        {
            actions.mutated = true;
        }

        if compact {
            actions.max_bar_px = (inner_w - 2).max(1) as u32;
            match state.tab {
                0 => {
                    ui.row(Style::row().gap(3).h(10), |ui| {
                        ui.icon(IconName::Cpu, 9, theme.text);
                        ui.label(hdr.as_str());
                        ui.icon(IconName::Wifi, 9, theme.text);
                    });
                    let clamped = state.progress_px.min(actions.max_bar_px);
                    actions.bar_rect = ui.bar_framed(inner_w, 7, clamped, theme.border).rect;
                    ui.row(Style::row().gap(1).h(11), |ui| {
                        if ui
                            .segmented(
                                &["AUTO", "MAX", "TST"],
                                &mut state.seg_mode,
                                88,
                                11,
                            )
                            .changed()
                        {
                            state.auto_sweep = state.seg_mode <= 1;
                            state.toast_open = state.seg_mode == 2;
                            actions.mutated = true;
                        }
                        if ui
                            .icon_button(
                                IconName::Rocket,
                                "",
                                ButtonVariant::Primary,
                                Style::new().w(15).h(11),
                            )
                            .clicked()
                        {
                            state.progress_px = (state.progress_px + 28) % (actions.max_bar_px + 1);
                            actions.mutated = true;
                        }
                        if ui.button("NXT", Style::new().w(23).h(11)).clicked() {
                            state.selected_row = (state.selected_row + 1) % MENU_ITEMS.len();
                            state.scroll_row = state
                                .selected_row
                                .saturating_sub(1)
                                .min(MENU_ITEMS.len() - 2);
                            actions.mutated = true;
                        }
                    });
                    let (_, hit) = ui.list(
                        MENU_ITEMS,
                        state.scroll_row,
                        state.selected_row,
                        2,
                        9,
                        Some(inner_w),
                    );
                    if let Some(r) = hit {
                        state.selected_row = r;
                        actions.mutated = true;
                    }
                }
                1 => {
                    ui.row(Style::row().gap(3).h(11), |ui| {
                        if ui.switch("ANIM", &mut state.anim_on).changed() {
                            actions.mutated = true;
                        }
                        if ui.checkbox("INV", &mut state.invert_oled).changed() {
                            actions.mutated = true;
                        }
                        ui.avatar(
                            "QT",
                            if state.anim_on {
                                StatusState::Online
                            } else {
                                StatusState::Offline
                            },
                        );
                    });
                    ui.row(Style::row().gap(3).h(11), |ui| {
                        ui.icon(IconName::Settings, 10, theme.text);
                        if ui.slider(115, &mut state.slider_val, 0..=126).changed() {
                            state.progress_px = state.slider_val as u32;
                            state.gauge_pct = ((state.slider_val * 100) / 126) as u8;
                            actions.mutated = true;
                        }
                    });
                    if ui
                        .select(
                            "BUS",
                            &["I2C 400K", "FM+ 1.5M", "TURBO MAX"],
                            &mut state.bus_sel,
                            inner_w,
                        )
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    if ui.pagination(&mut state.page_idx, 5, inner_w).changed() {
                        actions.mutated = true;
                    }
                }
                2 => {
                    if ui
                        .collapsible("SYS DRAWER", &mut state.drawer_open, 14, |ui| {
                            ui.row(Style::row().gap(4).h(11), |ui| {
                                if ui.radio("400K", &mut state.radio_bus, 0).changed() {
                                    actions.mutated = true;
                                }
                                if ui.radio("MAX", &mut state.radio_bus, 1).changed() {
                                    actions.mutated = true;
                                }
                                ui.badge("OK", Tone::Success);
                            });
                        })
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    if ui
                        .tree_item(0, "crates/cpui", true, &mut state.tree_open, false)
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    if !state.drawer_open && state.tree_open {
                        let mut leaf = false;
                        ui.tree_item(1, "motion.rs", false, &mut leaf, true);
                    }
                    ui.row(Style::row().gap(2).h(11), |ui| {
                        ui.steps(&["PAL", "ANIM"], usize::from(state.anim_on), 82);
                        if ui
                            .icon_button(
                                IconName::FloatingWindow,
                                "DLG",
                                ButtonVariant::Primary,
                                Style::new().w(44).h(11),
                            )
                            .clicked()
                        {
                            state.dialog_open = true;
                            actions.mutated = true;
                        }
                    });
                }
                _ => {
                    ui.row(Style::row().gap(4).h(38), |ui| {
                        let mut pct_txt = FixedText::<8>::new();
                        pct_txt.push_u32(state.gauge_pct as u32);
                        pct_txt.push_str("%");
                        ui.gauge(38, state.gauge_pct, pct_txt.as_str());

                        ui.col(Style::new().w(86).h(38).gap(2), |ui| {
                            ui.row(Style::row().gap(3).h(11), |ui| {
                                let angle = ((state.wave_phase * 24) % 360) as f32;
                                ui.icon_rotated(IconName::Loader, 10, angle, theme.text);
                                if ui
                                    .button_variant(
                                        "+25%",
                                        ButtonVariant::Primary,
                                        Style::new().w(34).h(11),
                                    )
                                    .clicked()
                                {
                                    state.gauge_pct = (state.gauge_pct + 25) % 105;
                                    actions.mutated = true;
                                }
                                if ui.button("TST", Style::new().w(26).h(11)).clicked() {
                                    state.toast_open = !state.toast_open;
                                    actions.mutated = true;
                                }
                            });
                            ui.skeleton(86, 9, state.wave_phase);
                            let phase = state.wave_phase as i32;
                            ui.canvas_area(86, 13, |c, r, th| {
                                c.stroke_rect(r, 1, th.border);
                                let mid_y = r.y0 + r.height() / 2;
                                for dx in 1..(r.width() - 1) {
                                    let t = (dx * 2 + phase * 3).rem_euclid(20);
                                    let tri = if t < 10 { t - 5 } else { 15 - t };
                                    let py = (mid_y + tri).clamp(r.y0 + 1, r.y1 - 2);
                                    c.set_pixel(r.x0 + dx, py, th.accent);
                                }
                            });
                        });
                    });
                    ui.row(Style::row().gap(3).h(11), |ui| {
                        ui.badge("0HEAP", Tone::Success);
                        ui.label("94/3358 FPS");
                    });
                }
            }
        } else {
            // Rich wide layout for 284x240 ST7789 & 480x320 MPU/Desktop!
            let bar_w = inner_w.min(252);
            actions.max_bar_px = bar_w.max(1) as u32;
            ui.row(Style::row().gap(6).h(14), |ui| {
                ui.icon(IconName::Cpu, 13, theme.accent);
                ui.heading(hdr.as_str());
                ui.badge("NO_STD", Tone::Info);
                ui.badge("0 HEAP", Tone::Success);
                ui.avatar(
                    "QT",
                    if state.anim_on {
                        StatusState::Online
                    } else {
                        StatusState::Warning
                    },
                );
            });

            match state.tab {
                0 => {
                    let clamped = state.progress_px.min(actions.max_bar_px);
                    actions.bar_rect = ui.bar(bar_w, 18, clamped).rect;

                    ui.row(Style::row().gap(5).h(18), |ui| {
                        let auto_lbl = if state.auto_sweep { "PAUSE" } else { "AUTO" };
                        if ui
                            .icon_button(
                                if state.auto_sweep {
                                    IconName::Pause
                                } else {
                                    IconName::Play
                                },
                                auto_lbl,
                                ButtonVariant::Primary,
                                Style::new().w(66).h(18).rounded(1),
                            )
                            .clicked()
                        {
                            state.auto_sweep = !state.auto_sweep;
                            actions.mutated = true;
                        }
                        if ui
                            .icon_button(
                                IconName::Bell,
                                "TOAST",
                                ButtonVariant::Secondary,
                                Style::new().w(68).h(18).rounded(1),
                            )
                            .clicked()
                        {
                            state.toast_open = !state.toast_open;
                            actions.mutated = true;
                        }
                        if ui
                            .icon_button(
                                IconName::ArrowDown,
                                "GLIDE",
                                ButtonVariant::Outline,
                                Style::new().w(68).h(18).rounded(1),
                            )
                            .clicked()
                        {
                            state.selected_row = (state.selected_row + 1) % MENU_ITEMS.len();
                            state.scroll_row = state
                                .selected_row
                                .saturating_sub(2)
                                .min(MENU_ITEMS.len() - 4);
                            actions.mutated = true;
                        }
                        ui.kbd("1-3");
                        ui.kbd("D");
                    });

                    ui.row(Style::row().gap(10).h(13), |ui| {
                        if ui.switch("Animations", &mut state.anim_on).changed() {
                            actions.mutated = true;
                        }
                        if ui
                            .checkbox("Dirty Partial", &mut state.show_grid_check)
                            .changed()
                        {
                            actions.mutated = true;
                        }
                    });

                    let rows = if screen.height() >= 300 { 6 } else { 4 };
                    let (_, hit) = ui.list(
                        MENU_ITEMS,
                        state.scroll_row,
                        state.selected_row,
                        rows,
                        17,
                        Some(inner_w),
                    );
                    if let Some(r) = hit {
                        state.selected_row = r;
                        actions.mutated = true;
                    }
                }
                1 => {
                    if ui
                        .segmented(
                            &["ECO 60Hz", "FAST 400K", "TURBO MAX"],
                            &mut state.seg_mode,
                            inner_w,
                            18,
                        )
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    ui.row(Style::row().gap(8).h(13), |ui| {
                        ui.icon(IconName::Settings, 12, theme.accent);
                        if ui.slider(130, &mut state.slider_val, 0..=252).changed() {
                            state.progress_px = state.slider_val as u32;
                            state.gauge_pct = ((state.slider_val * 100) / 252) as u8;
                            actions.mutated = true;
                        }
                        if ui
                            .number_input(&mut state.stepper_val, 0..=200, 5)
                            .changed()
                        {
                            actions.mutated = true;
                        }
                    });
                    if ui
                        .select(
                            "BUS DRIVER",
                            &["I2C SH1106 0x3D", "SPI ST7789 40M", "LINUX /dev/fb0"],
                            &mut state.bus_sel,
                            inner_w,
                        )
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    ui.row(Style::row().gap(10).h(13), |ui| {
                        if ui.radio("EaseOut", &mut state.radio_bus, 0).changed() {
                            actions.mutated = true;
                        }
                        if ui.radio("CubicBezier", &mut state.radio_bus, 1).changed() {
                            actions.mutated = true;
                        }
                        if ui.radio("Spring", &mut state.radio_bus, 2).changed() {
                            actions.mutated = true;
                        }
                    });
                    if ui.pagination(&mut state.page_idx, 6, inner_w).changed() {
                        actions.mutated = true;
                    }
                    ui.alert(
                        Tone::Success,
                        "CPUI v0.3 Embedded Qt Ready",
                        "Zero-heap Animator + 298 Vector Icons + PAL",
                    );
                }
                2 => {
                    if ui
                        .collapsible("Power & Clock Drawer", &mut state.drawer_open, 32, |ui| {
                            ui.row(Style::row().gap(8).h(12), |ui| {
                                ui.icon(IconName::Zap, 11, theme.warning);
                                ui.label("STM32C532 144MHz HSIS + ICACHE");
                            });
                            ui.progress(inner_w - 16, 10, state.gauge_pct);
                        })
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    if ui
                        .accordion_item(
                            0,
                            &mut state.accordion_active,
                            "Accordion: Memory Budget",
                            20,
                            |ui| {
                                ui.label("OLED: 128B | ST7789: 2272B | 0B Heap");
                            },
                        )
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    if ui
                        .tree_item(0, "crates/cpui-embedded", true, &mut state.tree_open, false)
                        .changed()
                    {
                        actions.mutated = true;
                    }
                    if state.tree_open {
                        let mut leaf = false;
                        ui.tree_item(1, "src/motion.rs (CubicBezier)", false, &mut leaf, true);
                        ui.tree_item(1, "src/icon.rs (cpui-icons)", false, &mut leaf, false);
                    }
                    ui.row(Style::row().gap(8).h(16), |ui| {
                        ui.steps(
                            &["1.PAL", "2.ANIM", "3.ICON", "4.MCU"],
                            3,
                            (inner_w - 86).max(100),
                        );
                        if ui
                            .icon_button(
                                IconName::FloatingWindow,
                                "MODAL",
                                ButtonVariant::Primary,
                                Style::new().w(76).h(16).rounded(1),
                            )
                            .clicked()
                        {
                            state.dialog_open = true;
                            actions.mutated = true;
                        }
                    });
                }
                _ => {
                    let dial_sz = if screen.height() >= 300 { 86 } else { 64 };
                    ui.row(Style::row().gap(10).h(dial_sz), |ui| {
                        let mut pct_txt = FixedText::<8>::new();
                        pct_txt.push_u32(state.gauge_pct as u32);
                        pct_txt.push_str("%");
                        ui.gauge(dial_sz, state.gauge_pct, pct_txt.as_str());

                        let right_w = (inner_w - dial_sz - 12).max(100);
                        ui.col(Style::new().w(right_w).h(dial_sz).gap(5), |ui| {
                            ui.row(Style::row().gap(6).h(16), |ui| {
                                let angle = ((state.wave_phase * 18) % 360) as f32;
                                ui.icon_rotated(IconName::Refresh, 14, angle, theme.accent);
                                ui.spinner(state.wave_phase);
                                if ui
                                    .button_variant(
                                        "SPRING +25%",
                                        ButtonVariant::Primary,
                                        Style::new().w(84).h(16).rounded(1),
                                    )
                                    .clicked()
                                {
                                    state.gauge_pct = match state.gauge_pct {
                                        0..=29 => 45,
                                        30..=59 => 78,
                                        60..=89 => 98,
                                        _ => 18,
                                    };
                                    actions.mutated = true;
                                }
                            });
                            ui.skeleton(right_w, 12, state.wave_phase);
                            let phase = state.wave_phase as i32;
                            let ch = (dial_sz - 38).max(20);
                            ui.canvas_area(right_w, ch, |c, r, th| {
                                c.fill_rect(r, th.surface);
                                c.stroke_rect(r, 1, th.border);
                                let mid_y = r.y0 + r.height() / 2;
                                c.draw_hline(r.x0 + 1, mid_y, r.width() - 2, th.border);
                                let amp = (r.height() / 2 - 3).max(3);
                                for dx in 2..(r.width() - 2) {
                                    let t = (dx + phase * 3).rem_euclid(36);
                                    let tri = if t < 18 { t - 9 } else { 27 - t };
                                    let py = mid_y + (tri * amp) / 9;
                                    c.fill_rect(
                                        IRect::new(
                                            r.x0 + dx,
                                            py.clamp(r.y0 + 2, r.y1 - 4),
                                            2,
                                            2,
                                        ),
                                        th.bar_fg,
                                    );
                                }
                            });
                        });
                    });
                    ui.table(
                        &["TARGET", "BUFFER", "SILICON FPS"],
                        &[
                            ["C532 + OLED", "128 B stack", "94 / 3358 FPS"],
                            ["ESP32 + TFT", "2272 B (4L)", "64 B / +1px"],
                            ["Linux fb0", "Dirty Strip", "0 B idle"],
                        ],
                        inner_w,
                        16,
                    );
                }
            }
        }
    });

    ui.toast(
        state.toast_open,
        Tone::Success,
        "CPUI v0.3 Spring Toast Synced!",
        screen,
    );
    let dlg = ui.dialog(
        &mut state.dialog_open,
        "APPLY EMBEDDED CFG?",
        "144MHz + Zero-Heap Animator",
        screen,
    );
    if dlg != DialogAction::None {
        state.toast_open = dlg == DialogAction::Confirmed;
        actions.mutated = true;
    }

    actions.focusable_count = ui.focusable_count();
    actions
}

fn render_current_tier<const N: usize>(
    pal: &mut OsPal,
    damage: &DamageList<N>,
    state: &mut SimState,
    animator: Option<&mut Animator<64, 16>>,
    input: Input,
    focus_idx: usize,
    adjust_delta: i32,
) -> (FrameStats, DrawActions) {
    let screen = pal.screen_bounds();
    let mut merged = DrawActions::default();
    let mut first = true;
    let mut anim_ref = animator;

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
                let anim_dyn: Option<&mut (dyn AnimContext + 'static)> = match anim_ref.as_deref_mut()
                {
                    Some(a) => Some(a),
                    None => None,
                };
                let a = draw_shared_ui(c, screen, state, anim_dyn, frame_in, focus_idx, adj);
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
                let anim_dyn: Option<&mut (dyn AnimContext + 'static)> = match anim_ref.as_deref_mut()
                {
                    Some(a) => Some(a),
                    None => None,
                };
                let a = draw_shared_ui(c, screen, state, anim_dyn, frame_in, focus_idx, adj);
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
                let anim_dyn: Option<&mut (dyn AnimContext + 'static)> = match anim_ref.as_deref_mut()
                {
                    Some(a) => Some(a),
                    None => None,
                };
                let a = draw_shared_ui(c, screen, state, anim_dyn, frame_in, focus_idx, adj);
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
                        state.tab = n.min(3);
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
            .args(["-F", dev, "115200", "raw", "-echo", "-hupcl"])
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
            state.progress_px.min(126),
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
    let mut animator = Animator::<64, 16>::new();
    let mut sim_clock_ms: u32 = 0;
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
        title: format!("cpui-embedded v0.3 // {}", state.tier.label()),
        window_width: 780,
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
            // Automated real-window multi-tier render, widget & mid-animation screenshot pipeline
            if let Some(ref out_dir) = verify_dir {
                sim_clock_ms = sim_clock_ms.wrapping_add(45);
                match verify_stage {
                    0 => {
                        state.tier = Tier::Oled128x64;
                        state.tab = 0;
                        state.title.clear();
                        state.progress_px = 82;
                        state.toast_open = false;
                        pal.set_panel_size(128, 64);
                    }
                    1 => {
                        let _ = pal
                            .framebuffer()
                            .save_png(Path::new(out_dir).join("oled_tab0_dash.png"), 4, false);
                        // Trigger mid-flight gliding tab underline (0 -> 1) + spring Toast slide-in!
                        state.tab = 1;
                        state.toast_open = true;
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    2 => {
                        // Captured at t = +45ms (mid-animation: tab indicator & toast halfway in!)
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("oled_tab1_ctrl_mid_anim.png"),
                            4,
                            false,
                        );
                        state.toast_open = false;
                        sim_clock_ms = sim_clock_ms.wrapping_add(250);
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    3 => {
                        // Settled Tab 1 (`CTRL`: Switch, Checkbox, Avatar, Slider, Select, Pagination)
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("oled_tab1_ctrl_settled.png"),
                            4,
                            false,
                        );
                        state.tab = 2;
                        state.drawer_open = true;
                        sim_clock_ms = sim_clock_ms.wrapping_add(250);
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    4 => {
                        // Tab 2 (`TREE`: Collapsible open + Tree + Steps + DLG button)
                        let _ = pal
                            .framebuffer()
                            .save_png(Path::new(out_dir).join("oled_tab2_tree.png"), 4, false);
                        state.tab = 3;
                        state.gauge_pct = 78;
                        sim_clock_ms = sim_clock_ms.wrapping_add(250);
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    5 => {
                        // Tab 3 (`DIAL`: 240° Spring Gauge + Rotating Loader + Skeleton + Waveform)
                        let _ = pal
                            .framebuffer()
                            .save_png(Path::new(out_dir).join("oled_tab3_dial.png"), 4, false);
                        state.tier = Tier::St7789Rgb565;
                        state.tab = 2;
                        state.drawer_open = true;
                        animator = Animator::new();
                        pal.set_panel_size(284, 240);
                    }
                    6 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("st7789_tab2_tree_drawer.png"),
                            2,
                            false,
                        );
                        state.tab = 3;
                        state.toast_open = true;
                        sim_clock_ms = sim_clock_ms.wrapping_add(250);
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    7 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("st7789_tab3_gauge_toast.png"),
                            2,
                            false,
                        );
                        state.toast_open = false;
                        state.tier = Tier::Desktop480x320;
                        state.tab = 1;
                        animator = Animator::new();
                        pal.set_panel_size(480, 320);
                    }
                    8 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("desktop_tab1_controls.png"),
                            1,
                            false,
                        );
                        state.tab = 2;
                        state.dialog_open = true;
                        sim_clock_ms = sim_clock_ms.wrapping_add(250);
                        pal.push_event(PalEvent::RedrawRequested);
                    }
                    9 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("desktop_tab2_modal_dialog.png"),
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
                animator = Animator::new();
                full_dirty = true;
            }

            if verify_dir.is_none() && watcher.poll(&mut state) {
                full_dirty = true;
                hil.push_state(&state);
            }

            let frame = tracker.poll_frame(pal).unwrap();
            let old_progress = state.progress_px;

            let non_adjust_interaction = frame.interacted && frame.adjust_delta == 0;
            if non_adjust_interaction
                || frame.redraw_requested
                || (frame.adjust_delta != 0 && state.tab != 0)
            {
                full_dirty = true;
            }

            let max_px = last_actions.max_bar_px.max(1);
            if state.tab == 0 && frame.adjust_delta != 0 {
                state.progress_px =
                    (state.progress_px as i32 + frame.adjust_delta).clamp(0, max_px as i32) as u32;
                hil.push_state(&state);
            } else if verify_dir.is_none() && last_step.elapsed() >= Duration::from_millis(32) {
                last_step = Instant::now();
                if state.tab == 3 {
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

            let mut damage = DamageList::<16>::with_bounds(bounds);
            if animator.is_animating() {
                if state.tab == 2 {
                    damage.push(bounds);
                } else {
                    animator.collect_damage(&mut damage);
                }
            }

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

            let now_ms = if verify_dir.is_some() {
                sim_clock_ms
            } else {
                pal.now_ms()
            };
            animator.set_motion_scale(if state.anim_on { 1.0 } else { 0.0 });
            animator.begin_frame(now_ms);

            let bar_only_fast = verify_dir.is_none()
                && state.tab == 0
                && !full_dirty
                && !animator.is_animating()
                && !state.toast_open
                && !state.dialog_open;

            pal.display().clear_dirty_overlay();
            let (stats, actions) = render_current_tier(
                pal,
                &damage,
                &mut state,
                if bar_only_fast {
                    None
                } else {
                    Some(&mut animator)
                },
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
                animator.set_motion_scale(if state.anim_on { 1.0 } else { 0.0 });
                animator.begin_frame(now_ms);
                let mut full = DamageList::<2>::with_bounds(bounds);
                full.push(bounds);
                pal.display().clear_dirty_overlay();
                let (st2, act2) = render_current_tier(
                    pal,
                    &full,
                    &mut state,
                    Some(&mut animator),
                    Input::default(),
                    frame.focus_index,
                    0,
                );
                state.last_stats = st2;
                last_actions = act2;
                tracker.sync_focusable_count(act2.focusable_count);
            }

            ctx.set_title(&format!(
                "cpui-embedded v0.3 // {} | flush: {} B ({} rects) | anim: {} [1/2/3 tier, D dirty]",
                state.tier.label(),
                state.last_stats.bytes,
                state.last_stats.flushes,
                if animator.is_animating() { "RUN" } else { "IDLE" }
            ));
        },
    )
}
