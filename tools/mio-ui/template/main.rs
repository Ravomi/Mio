mod harness;
mod model;
mod view;

use std::{env, process::ExitCode};

const DISPLAY_PROFILE: &str = "@display@";
const DEFAULT_CASE: &str = "@template@";

fn print_replay(case: &str) -> Result<(), String> {
    let frames = harness::run_replay(DISPLAY_PROFILE, case)?;
    for f in frames {
        println!(
            "FRAME\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:016x}",
            f.frame,
            f.step,
            f.battery_pct,
            u8::from(f.connected),
            u8::from(f.alert_open),
            f.focus_id,
            f.saved_brightness,
            f.draft_brightness,
            f.commit_count,
            f.flushes,
            f.bytes,
            f.mismatched_pixels,
            f.pixel_hash,
        );
    }
    Ok(())
}

#[cfg(feature = "desktop-window")]
fn launch_window() -> Result<(), String> {
    use mio_embedded::{
        DamageList, IRect, Pal, Theme, Xrgb8888,
        os::{OsPal, OsWindowConfig, run_window},
        render_strips,
    };

    let (w, h) = match DISPLAY_PROFILE {
        "oled" => (128, 64),
        "rgb565" => (284, 240),
        _ => (480, 320),
    };
    let pal = OsPal::new(w, h);
    let cfg = OsWindowConfig {
        title: format!("Mio Preview ({DISPLAY_PROFILE} {w}x{h})"),
        window_width: (w as u32 * 2).clamp(480, 960),
        window_height: (h as u32 * 2).clamp(360, 720),
        ..OsWindowConfig::default()
    };

    let mut state = model::PanelModel::new();
    let mut strip_buf = vec![Xrgb8888::default(); (w as usize) * 8];
    let mut dirty = true;

    run_window(
        cfg,
        pal,
        |key, _pal, exit| match key {
            "q" => *exit = true,
            "s" => {
                if state.in_settings {
                    let _ = state.confirm_save();
                } else {
                    state.open_settings();
                }
                dirty = true;
            }
            "+" | "=" => {
                state.adjust_draft(5);
                dirty = true;
            }
            "-" => {
                state.adjust_draft(-5);
                dirty = true;
            }
            "b" => {
                let next = if state.battery_pct == 100 { 9 } else { 100 };
                state.set_battery(next);
                dirty = true;
            }
            "d" => {
                if state.connected {
                    state.trigger_disconnect();
                } else {
                    state.reconnect();
                    state.dismiss_alert();
                }
                dirty = true;
            }
            _ => {}
        },
        |pal, _ctx| {
            if dirty {
                let screen = IRect::new(0, 0, w, h);
                let mut dmg = DamageList::<8>::with_bounds(screen);
                dmg.push(screen);
                let _ = render_strips(
                    &dmg,
                    Theme::DARK.bg,
                    &mut strip_buf,
                    pal.display(),
                    |canvas| view::draw(&state, canvas, screen),
                );
                dirty = false;
            }
        },
    )
}

#[cfg(not(feature = "desktop-window"))]
fn launch_window() -> Result<(), String> {
    Err("未启用 `desktop-window` 特性；请通过 `mio-ui preview` 启动窗口，或运行 `mio-ui replay` 执行无窗口回放".into())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Some(pos) = args.iter().position(|a| a == "--replay") {
        let case = args
            .get(pos + 1)
            .map(String::as_str)
            .unwrap_or(DEFAULT_CASE);
        return match print_replay(case) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        };
    }

    match launch_window() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
