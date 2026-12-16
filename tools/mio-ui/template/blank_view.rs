//! Minimal starter view for `blank` UI projects.

use super::model::PanelModel;
use mio_embedded::{
    Canvas, FONT_CJK_12_1BPP, FONT_CJK_15_4BPP, FixedText, IRect, Input, Style, Theme, Tone, Ui,
};

pub fn status_header_rect(screen: IRect) -> IRect {
    screen
}

pub fn draw<C: Canvas + ?Sized>(model: &PanelModel, canvas: &mut C, screen: IRect) {
    let compact = screen.width() <= 160 || screen.height() <= 80;
    let theme = Theme::DARK;
    canvas.clear(theme.bg);
    let font: &'static dyn mio_embedded::TextFont = if compact {
        &FONT_CJK_12_1BPP
    } else {
        &FONT_CJK_15_4BPP
    };
    let pad = if compact { 4 } else { 12 };
    let gap = if compact { 3 } else { 8 };

    let mut status = FixedText::<24>::new();
    status.push_str("状态 ");
    status.push_u32(model.battery_pct as u32);
    status.push_str("%");

    let mut ui = Ui::new(canvas, screen, theme, Input::default()).with_font(font);
    ui.col(
        Style::new().p(pad).gap(gap).bg(theme.bg).border(theme.border),
        |ui| {
            ui.label("Mio 新页面");
            ui.badge(status.as_str(), Tone::Success);
            ui.button("确认", Style::new().w(if compact { 44 } else { 80 }).h(if compact { 14 } else { 24 }));
        },
    );
}
