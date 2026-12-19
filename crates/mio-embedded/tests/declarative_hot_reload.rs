#![cfg(feature = "os")]

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use mio_embedded::declarative::{ScreenTier, SpecError};
use mio_embedded::os::OsFramebuffer;
use mio_embedded::os::hot_reload::{DeclarativeHotReload, HostRenderTier, HotReloadError};

fn temp_ui_path(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!("mio_hot_reload_{name}_{nanos}.ui"))
}

const INITIAL_UI: &str = "\
version = 1
title = HotReload Demo
theme = auto
accent = 3B82F6
bar_fg = 22C55E
[node root]
kind = container
axis = col
bordered = true
[node title_lbl]
parent = root
kind = label
text = LINK: READY
[node prog]
parent = root
kind = progress
percent = 35
framed = true
[node actions]
parent = root
kind = container
axis = responsive
[node btn_a]
parent = actions
kind = button
label = RUN
variant = primary
[node btn_b]
parent = actions
kind = button
label = SET
variant = secondary
[node status_badge]
parent = root
visibility = medium_up
kind = badge
text = 284x240 OK
tone = success
";

const UPDATED_UI: &str = "\
version = 1
title = HotReload Demo
theme = auto
accent = 3B82F6
bar_fg = 22C55E
[node root]
kind = container
axis = col
bordered = true
[node title_lbl]
parent = root
kind = label
text = LINK: ACTIVE
[node prog]
parent = root
kind = progress
percent = 88
framed = true
[node actions]
parent = root
kind = container
axis = responsive
[node btn_a]
parent = actions
kind = button
label = STOP
variant = danger
[node btn_b]
parent = actions
kind = button
label = SET
variant = secondary
[node status_badge]
parent = root
visibility = medium_up
kind = badge
text = 284x240 OK
tone = success
";

#[test]
fn hot_reload_triggers_comparable_frames_across_128x64_and_284x240() {
    let path = temp_ui_path("multi_tier");
    fs::write(&path, INITIAL_UI).unwrap();

    let mut watcher = DeclarativeHotReload::new(&path);
    assert!(watcher.poll_reload().unwrap());
    assert!(!watcher.poll_reload().unwrap());

    let mut fb = OsFramebuffer::new(128, 64);

    let oled_v1 = watcher
        .render_frame(&mut fb, HostRenderTier::Oled128x64Mono)
        .unwrap();
    assert_eq!(oled_v1.summary.tier, ScreenTier::Compact);
    assert_eq!(oled_v1.summary.rendered_nodes, 6);
    assert_eq!(oled_v1.summary.skipped_nodes, 1);

    let tft_v1 = watcher
        .render_frame(&mut fb, HostRenderTier::Tft284x240Rgb565)
        .unwrap();
    assert_eq!(tft_v1.summary.tier, ScreenTier::Medium);
    assert_eq!(tft_v1.summary.rendered_nodes, 7);
    assert_eq!(tft_v1.summary.skipped_nodes, 0);
    assert!(!tft_v1.summary.overflowed);

    // Deterministic re-render produces identical frame_hash.
    let tft_v1_repeat = watcher
        .render_frame(&mut fb, HostRenderTier::Tft284x240Rgb565)
        .unwrap();
    assert_eq!(tft_v1.frame_hash, tft_v1_repeat.frame_hash);

    // Modify declarative DSL file on disk to trigger hot reload.
    fs::write(&path, UPDATED_UI).unwrap();
    assert!(watcher.poll_reload().unwrap());

    let oled_v2 = watcher
        .render_frame(&mut fb, HostRenderTier::Oled128x64Mono)
        .unwrap();
    let tft_v2 = watcher
        .render_frame(&mut fb, HostRenderTier::Tft284x240Rgb565)
        .unwrap();
    let desktop_v2 = watcher
        .render_frame(&mut fb, HostRenderTier::Desktop480x320Xrgb8888)
        .unwrap();

    assert_ne!(oled_v1.spec_hash, oled_v2.spec_hash);
    assert_ne!(oled_v1.frame_hash, oled_v2.frame_hash);
    assert_ne!(tft_v1.frame_hash, tft_v2.frame_hash);
    assert_eq!(desktop_v2.summary.tier, ScreenTier::Large);
    assert!(!desktop_v2.summary.overflowed);

    // Export PNG screenshot from the hot-reloaded frame and verify PNG signature.
    let png_path = temp_ui_path("frame").with_extension("png");
    fb.save_png(&png_path, 2, false).unwrap();
    let png_bytes = fs::read(&png_path).unwrap();
    assert!(png_bytes.starts_with(&[137, 80, 78, 71, 13, 10, 26, 10]));

    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(&png_path);
}

#[test]
fn hot_reload_preserves_last_known_good_spec_on_invalid_edit() {
    let path = temp_ui_path("invalid_edit");
    fs::write(&path, INITIAL_UI).unwrap();

    let mut watcher = DeclarativeHotReload::new(&path);
    assert!(watcher.poll_reload().unwrap());

    let mut fb = OsFramebuffer::new(284, 240);
    let baseline = watcher
        .render_frame(&mut fb, HostRenderTier::Tft284x240Rgb565)
        .unwrap();

    // Write invalid declarative spec (percent > 100).
    let invalid = INITIAL_UI.replace("percent = 35", "percent = 150");
    fs::write(&path, invalid).unwrap();

    let err = watcher.poll_reload().unwrap_err();
    assert!(matches!(
        err,
        HotReloadError::Spec(SpecError::InvalidPercent(150))
    ));

    // Active spec and rendered frame must remain unchanged.
    let after_err = watcher
        .render_frame(&mut fb, HostRenderTier::Tft284x240Rgb565)
        .unwrap();
    assert_eq!(baseline.frame_hash, after_err.frame_hash);
    assert_eq!(baseline.spec_hash, after_err.spec_hash);

    let _ = fs::remove_file(&path);
}
