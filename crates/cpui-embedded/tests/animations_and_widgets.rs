use cpui_embedded::{
    Animator, ButtonVariant, DialogAction, Easing, Glide, IRect, IconCategory, IconName, Input,
    MonoPageBuffer, Motion, Rgb565, StatusState, StripBuffer, Style, Theme, Tone, Transition, Ui,
    draw_icon, draw_icon_rotated,
};

#[test]
fn motion_easing_and_cubic_bezier_match_cpui_curves() {
    assert_eq!(Easing::Linear.at(0.25), 0.25);
    assert!((Easing::EaseIn.at(0.5) - 0.25).abs() < 1e-6);
    assert!((Easing::EaseOut.at(0.5) - 0.75).abs() < 1e-6);
    assert!((Easing::EaseInOut.at(0.5) - 0.5).abs() < 1e-6);

    let std_curve = Easing::CubicBezier(0.4, 0.0, 0.2, 1.0);
    assert_eq!(std_curve.at(0.0), 0.0);
    assert!(std_curve.at(0.5) > 0.5);
    assert!((std_curve.at(1.0) - 1.0).abs() < 1e-5);

    // Overshoot spring bezier exceeds 1.0 mid-flight then settles to 1.0
    let spring = Motion::SPRING.easing;
    assert!(spring.at(0.65) > 1.0);
    assert!((spring.at(1.0) - 1.0).abs() < 1e-5);
}

#[test]
fn transition_retargets_mid_flight_without_jump() {
    let mut tr = Transition::at(0.0);
    let m = Motion::new(0.20).linear();
    let mid = tr.step_range(1.0, 0.10, m);
    assert!((mid - 0.5).abs() < 1e-4);
    assert!(tr.is_active());

    // Reverse halfway back to 0.0: starts immediately from 0.5, not jumping to 1.0!
    let rev = tr.step_range(0.0, 0.02, m);
    assert!(rev < 0.5 && rev > 0.35, "expected smooth reversal, got {rev}");

    // Finish remaining 0.08s
    let done = tr.step_range(0.0, 0.10, m);
    assert_eq!(done, 0.0);
    assert!(!tr.is_active());
}

#[test]
fn glide_quintic_scroll_retargets_and_settles() {
    let mut g = Glide::at(0.0);
    g.set_target(40.0, 0.16);
    assert!(g.is_moving());
    let p1 = g.step(0.04);
    assert!(p1 > 10.0 && p1 < 40.0);
    g.set_target(80.0, 0.16);
    let p2 = g.step(0.20);
    assert!((p2 - 80.0).abs() < 1e-4);
    assert!(!g.is_moving());
}

#[test]
fn animator_is_multipass_strip_safe_and_settles_to_zero_dirty_idle() {
    let mut anim = Animator::<16, 8>::new();
    let screen = IRect::new(0, 0, 128, 64);
    let mut page_bytes = [0u8; 128];
    let mut on = false;

    // Frame 0 at t=0ms: initial mount rests immediately at target (0 bytes animated)
    anim.begin_frame(0);
    for (p, page_y) in (0..64).step_by(8).enumerate() {
        let mut buf = MonoPageBuffer::new(p as u8, IRect::new(0, page_y, 128, 8), &mut page_bytes).unwrap();
        let mut ui = Ui::new(&mut buf, screen, Theme::MONO, Input::default()).with_animator(&mut anim);
        ui.switch("Turbo", &mut on);
    }
    assert!(!anim.is_animating(), "initial mount must start settled");

    // Frame 1 at t=16ms: user toggles switch -> animation starts and stays identical across all 8 page passes!
    on = true;
    anim.begin_frame(16);
    let mut observed = [0.0f32; 8];
    for (idx, page_y) in (0..64).step_by(8).enumerate() {
        let mut buf = MonoPageBuffer::new(idx as u8, IRect::new(0, page_y, 128, 8), &mut page_bytes).unwrap();
        let mut ui = Ui::new(&mut buf, screen, Theme::MONO, Input::default()).with_animator(&mut anim);
        ui.switch("Turbo", &mut on);
        observed[idx] = ui.animate("custom", 1.0);
    }
    // Frame 1 first saw "custom" so "custom" settled at 1.0, while "switch" stepped once across all 8 passes
    for v in observed {
        assert_eq!(v, observed[0]);
    }
    assert!(anim.is_animating(), "switch knob should be in flight");

    let mut dmg = cpui_embedded::DamageList::<8>::with_bounds(screen);
    anim.collect_damage(&mut dmg);
    assert!(!dmg.is_empty(), "moving switch must push its dirty rect");
    assert!(dmg.as_slice()[0].height() <= 16, "only the switch row is marked dirty");

    // Advance past 120ms duration (4 steps of 50ms) -> animation settles back to 0-byte idle!
    for t in [66, 116, 166, 216] {
        anim.begin_frame(t);
        let mut buf = MonoPageBuffer::new(0, IRect::new(0, 0, 128, 8), &mut page_bytes).unwrap();
        let mut ui = Ui::new(&mut buf, screen, Theme::MONO, Input::default()).with_animator(&mut anim);
        ui.switch("Turbo", &mut on);
    }
    assert!(
        !anim.is_animating(),
        "once transition completes, animator must report idle (0 bus bytes)"
    );
}

#[test]
fn vector_icons_render_on_mono_oled_and_rgb565_surfaces() {
    assert!(IconName::ALL.len() >= 250);
    assert_eq!(IconName::Cpu.category(), IconCategory::Devices);

    let mut pixels = [Rgb565::BLACK; 24 * 24];
    let mut strip = StripBuffer::new(IRect::new(0, 0, 24, 24), &mut pixels).unwrap();
    draw_icon(&mut strip, IconName::Cpu, 2, 2, 20, Theme::DARK.accent);
    let lit = strip.pixels().iter().filter(|&&p| p != Rgb565::BLACK).count();
    assert!(lit > 20, "expected IconName::Cpu strokes to light pixels, got {lit}");

    // Rotated chevron (45 deg)
    let mut page = [0u8; 16];
    let mut mono = MonoPageBuffer::new(0, IRect::new(0, 0, 16, 8), &mut page).unwrap();
    draw_icon_rotated(
        &mut mono,
        IconName::ChevronRight,
        0,
        0,
        8,
        45.0,
        Theme::MONO.text,
    );
    assert!(mono.bytes().iter().any(|&b| b != 0));
}

#[test]
fn full_embedded_widget_catalog_renders_and_interacts_with_animations() {
    let screen = IRect::new(0, 0, 240, 220);
    let mut fb = [Rgb565::BLACK; 240 * 220];
    let mut anim = Animator::<48, 24>::new();

    let mut tab = 0usize;
    let mut seg = 1usize;
    let mut sel_opt = 0usize;
    let mut page = 0usize;
    let mut drawer_open = false;
    let mut acc_active = Some(0usize);
    let mut tree_open = true;
    let mut dlg_open = true;

    // Frame 0: mount all new widgets
    anim.begin_frame(0);
    {
        let mut canvas = StripBuffer::new(screen, &mut fb).unwrap();
        let mut ui = Ui::new(&mut canvas, screen, Theme::DARK, Input::default())
            .with_animator(&mut anim);
        ui.tabs(&["A", "B", "C"], &mut tab, 220, 14);
        ui.segmented(&["S1", "S2", "S3"], &mut seg, 220, 13);
        ui.row(Style::row().gap(4).h(15), |ui| {
            ui.avatar("STM", StatusState::Online);
            ui.icon_button(IconName::Gear, "CFG", ButtonVariant::Primary, Style::new());
            ui.skeleton(60, 11, 3);
        });
        ui.select("BUS", &["I2C 400K", "TURBO 1.5M", "SPI 40M"], &mut sel_opt, 180);
        ui.pagination(&mut page, 5, 160);
        ui.collapsible("Advanced", &mut drawer_open, 24, |ui| {
            ui.label("Hidden while closed");
        });
        ui.accordion_item(0, &mut acc_active, "Section 1", 16, |ui| {
            ui.label("Body 1");
        });
        ui.tree_item(0, "firmware", true, &mut tree_open, false);
        ui.gauge(36, 72, "72%");
        ui.toast(true, Tone::Success, "Synced OK", screen);
        let act = ui.dialog(&mut dlg_open, "Reboot?", "Apply clock config", screen);
        assert_eq!(act, DialogAction::None);
    }

    // Trigger transitions on Frame 1 (t=20ms): switch tab, open collapsible, click dialog OK!
    tab = 2;
    drawer_open = true;
    anim.begin_frame(20);
    {
        let mut canvas = StripBuffer::new(screen, &mut fb).unwrap();
        // Focus index 9 corresponds to Dialog "OK" button in this tree (tabs=3 + seg=3 + icon_btn=1 + select=1 + pagination=2 + collapsible=1 + accordion=1 + tree=1 + dialog_no=1 -> ok=14)
        // Let's click Dialog OK by pointer coordinates!
        let dlg_w = (screen.width() - 12).clamp(80, 210);
        let dlg_h = 62;
        let dlg_x0 = (screen.width() - dlg_w) / 2;
        let dlg_y0 = (screen.height() - dlg_h) / 2;
        let ok_click = Input {
            pointer: Some((dlg_x0 + dlg_w - 16, dlg_y0 + dlg_h - 8)),
            pointer_down: false,
            pointer_clicked: true,
            confirm: false,
        };
        let mut ui = Ui::new(&mut canvas, screen, Theme::DARK, ok_click).with_animator(&mut anim);
        ui.tabs(&["A", "B", "C"], &mut tab, 220, 14);
        ui.segmented(&["S1", "S2", "S3"], &mut seg, 220, 13);
        ui.row(Style::row().gap(4).h(15), |ui| {
            ui.avatar("STM", StatusState::Online);
            ui.icon_button(IconName::Gear, "CFG", ButtonVariant::Primary, Style::new());
            ui.skeleton(60, 11, 4);
        });
        ui.select("BUS", &["I2C 400K", "TURBO 1.5M", "SPI 40M"], &mut sel_opt, 180);
        ui.pagination(&mut page, 5, 160);
        ui.collapsible("Advanced", &mut drawer_open, 24, |ui| {
            ui.label("Revealing smoothly!");
        });
        ui.accordion_item(0, &mut acc_active, "Section 1", 16, |ui| {
            ui.label("Body 1");
        });
        ui.tree_item(0, "firmware", true, &mut tree_open, false);
        ui.gauge(36, 95, "95%");
        ui.toast(true, Tone::Success, "Synced OK", screen);
        let act = ui.dialog(&mut dlg_open, "Reboot?", "Apply clock config", screen);
        assert_eq!(act, DialogAction::Confirmed);
        assert!(!dlg_open);
    }
    assert!(anim.is_animating(), "tab underline, collapsible reveal, gauge spring, and dialog close should be animating");
}
