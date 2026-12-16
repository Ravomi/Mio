//! Pure read-only view rendering `PanelModel` onto Mono1 OLED, RGB565 TFT, or Desktop surfaces.

use super::model::PanelModel;
use mio_embedded::{
    Canvas, FONT_CJK_12_1BPP, FONT_CJK_15_4BPP, FixedText, IRect, Input, Style, Theme, Tone, Ui,
};

/// Header height containing battery & connection status (`100% -> 9%` dirty region).
pub fn status_header_rect(screen: IRect) -> IRect {
    let h = if screen.height() <= 64 { 20 } else { 44 };
    IRect::new(screen.x0, screen.y0, screen.width(), h.min(screen.height()))
}

/// Pure draw function: takes `&PanelModel` so strip/page replay can never mutate business state.
pub fn draw<C: Canvas + ?Sized>(model: &PanelModel, canvas: &mut C, screen: IRect) {
    let compact = screen.width() <= 160 || screen.height() <= 80;
    let theme = Theme::DARK;
    canvas.clear(theme.bg);

    let font: &'static dyn mio_embedded::TextFont = if compact {
        &FONT_CJK_12_1BPP
    } else {
        &FONT_CJK_15_4BPP
    };
    let pad = if compact { 3 } else { 10 };
    let gap = if compact { 2 } else { 8 };
    let focus_idx = match model.focus_id {
        "brightness_slider" => 1,
        "save_btn" => 2,
        _ => 0,
    };

    let mut batt_text = FixedText::<24>::new();
    batt_text.push_str("电量 ");
    batt_text.push_u32(model.battery_pct as u32);
    batt_text.push_str("%");

    let conn_label = if model.connected { "已连接" } else { "断开连接" };

    let mut bright_text = FixedText::<24>::new();
    bright_text.push_str("亮度 ");
    let shown_brightness = if model.in_settings {
        model.draft_brightness
    } else {
        model.saved_brightness
    };
    bright_text.push_u32(shown_brightness as u32);
    bright_text.push_str("%");

    let mut ui = Ui::new(canvas, screen, theme, Input::default())
        .with_font(font)
        .with_focus(focus_idx);

    ui.col(
        Style::new().p(pad).gap(gap).bg(theme.bg).border(theme.border),
        |ui| {
            ui.row(Style::new().gap(gap).h(if compact { 14 } else { 24 }), |ui| {
                ui.label(if compact { "控制面板" } else { "Mio 控制面板" });
                ui.badge(
                    batt_text.as_str(),
                    if model.battery_pct <= 15 {
                        Tone::Danger
                    } else {
                        Tone::Success
                    },
                );
                if !compact {
                    ui.badge(
                        conn_label,
                        if model.connected {
                            Tone::Neutral
                        } else {
                            Tone::Warning
                        },
                    );
                }
            });

            if model.alert_open {
                if compact {
                    ui.label("警告：断开连接");
                } else {
                    ui.alert(Tone::Warning, "警告", "断开连接，可连接与确认保存");
                }
            }

            let bar_w = (screen.width() - pad * 2 - 4).max(40);
            let bar_h = if compact { 8 } else { 18 };
            ui.label(bright_text.as_str());
            ui.progress(bar_w, bar_h, shown_brightness);

            let btn_h = if compact { 13 } else { 24 };
            let btn_w = if compact { 38 } else { 72 };
            ui.row(Style::new().gap(gap).h(btn_h), |ui| {
                if model.in_settings {
                    ui.button("保存", Style::new().w(btn_w).h(btn_h));
                    ui.button("取消", Style::new().w(btn_w).h(btn_h));
                } else {
                    ui.button("设置", Style::new().w(btn_w).h(btn_h));
                    if compact {
                        ui.label(conn_label);
                    }
                }
            });
        },
    );
}
