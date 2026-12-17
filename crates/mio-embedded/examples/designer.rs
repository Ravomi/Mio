//! Mio Embedded Visual Drag-and-Drop Designer & `#![no_std]` Rust Code Generator
//! (SquareLine Studio / GUI Guider equivalent for `mio-embedded`).
//!
//! Run interactively on Linux desktop:
//!   cargo run --release -p mio-embedded --features os --example designer
//!
//! Features:
//! - 3-pane WYSIWYG Studio rendered with 15px & 20px 4-bpp anti-aliased Chinese (`HarmonyOS Sans SC`).
//! - Left Toolbox (`组件库`): click to spawn Label, Button, Switch, Checkbox, Progress, Slider,
//!   240° Gauge, Segmented, Badge, or Vector Icon onto the device canvas.
//! - Center Device Stage (`画布预览`): live switchable between `128×64 OLED` (3× pixel-grid zoom
//!   using 12px 1-bpp Chinese `FONT_CJK_12_1BPP`), `284×240 ST7789 RGB565`, and `480×320 MPU`.
//!   Supports mouse drag-and-drop positioning, corner resize handles, snap-to-grid alignment
//!   crosshairs, AND live interactive animation preview (`[拖拽编辑]` vs `[实时交互]`).
//! - Right Property Inspector & `#![no_std]` Rust Code Exporter (`属性面板 & 导出`): adjust `X/Y/W/H`,
//!   Chinese text presets, values, fonts, layer order, and export zero-heap `#![no_std]` Rust code!

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use mio_embedded::os::{OsPal, OsWindowConfig, run_window};
use mio_embedded::pal::{InputTracker, Pal, PalEvent};
use mio_embedded::{
    AnimContext, Animator, ButtonVariant, Canvas, Color, DamageList, DisplaySink,
    FONT_5X7, FONT_CJK_12_1BPP, FONT_CJK_15_4BPP, FONT_CJK_20_4BPP, FixedText, IRect, IconName,
    Input, MonoPageBuffer, MonoPageSink, Motion, Rgb565, StripBuffer, Style, TextFont, Theme, Tone,
    Ui, Xrgb8888, draw_text_line, render_mono_pages, render_strips,
};

const STUDIO_W: i32 = 960;
const STUDIO_H: i32 = 580;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceProfile {
    Oled128x64,
    St7789_284x240,
    Mpu480x320,
}

impl DeviceProfile {
    const fn from_index(idx: usize) -> Self {
        match idx {
            0 => Self::Oled128x64,
            1 => Self::St7789_284x240,
            _ => Self::Mpu480x320,
        }
    }

    const fn resolution(self) -> (i32, i32) {
        match self {
            Self::Oled128x64 => (128, 64),
            Self::St7789_284x240 => (284, 240),
            Self::Mpu480x320 => (480, 320),
        }
    }

    const fn zoom(self) -> i32 {
        match self {
            Self::Oled128x64 => 3, // 384 x 192 zoomed pixel grid
            Self::St7789_284x240 => 1,
            Self::Mpu480x320 => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WidgetKind {
    Label,
    Button,
    Switch,
    Checkbox,
    Progress,
    Slider,
    Gauge,
    Segmented,
    Badge,
    Icon,
    Row,
    Col,
    Card,
}

impl WidgetKind {
    const fn is_container(self) -> bool {
        matches!(self, Self::Row | Self::Col | Self::Card)
    }

    const fn cn_name(self) -> &'static str {
        match self {
            Self::Label => "标题文本",
            Self::Button => "交互按钮",
            Self::Switch => "状态开关",
            Self::Checkbox => "复选框",
            Self::Progress => "进度条",
            Self::Slider => "调节滑块",
            Self::Gauge => "圆弧表盘",
            Self::Segmented => "分段胶囊",
            Self::Badge => "状态徽章",
            Self::Icon => "矢量图标",
            Self::Row => "行框 row",
            Self::Col => "组框 col",
            Self::Card => "面板框 card",
        }
    }

    const fn default_size(self, mono_oled: bool) -> (i32, i32) {
        if mono_oled {
            match self {
                Self::Label => (54, 13),
                Self::Button => (42, 15),
                Self::Switch => (52, 13),
                Self::Checkbox => (46, 13),
                Self::Progress => (74, 8),
                Self::Slider => (74, 11),
                Self::Gauge => (40, 40),
                Self::Segmented => (84, 13),
                Self::Badge => (38, 15),
                Self::Icon => (14, 14),
                Self::Row => (116, 20),
                Self::Col => (64, 42),
                Self::Card => (120, 40),
            }
        } else {
            match self {
                Self::Label => (116, 20),
                Self::Button => (78, 24),
                Self::Switch => (88, 20),
                Self::Checkbox => (82, 20),
                Self::Progress => (150, 14),
                Self::Slider => (150, 14),
                Self::Gauge => (72, 72),
                Self::Segmented => (180, 22),
                Self::Badge => (64, 20),
                Self::Icon => (22, 22),
                Self::Row => (220, 44),
                Self::Col => (130, 72),
                Self::Card => (240, 64),
            }
        }
    }
}

const TEXT_PRESETS: &[&str] = &[
    "嵌入式系统",
    "硬件加速",
    "动画丝滑",
    "温度正常",
    "启动运行",
    "零堆内存",
    "网络就绪",
    "波特律动",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FontChoice {
    Cjk12_1Bpp,
    Cjk15_4Bpp,
    Cjk20_4Bpp,
    Ascii5x7,
}

impl FontChoice {
    fn font_ref(self) -> &'static dyn TextFont {
        match self {
            Self::Cjk12_1Bpp => &FONT_CJK_12_1BPP,
            Self::Cjk15_4Bpp => &FONT_CJK_15_4BPP,
            Self::Cjk20_4Bpp => &FONT_CJK_20_4BPP,
            Self::Ascii5x7 => &FONT_5X7,
        }
    }

    const fn rust_ident(self) -> &'static str {
        match self {
            Self::Cjk12_1Bpp => "FONT_CJK_12_1BPP",
            Self::Cjk15_4Bpp => "FONT_CJK_15_4BPP",
            Self::Cjk20_4Bpp => "FONT_CJK_20_4BPP",
            Self::Ascii5x7 => "FONT_5X7",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AnimPreset {
    None,
    EaseOut,
    EaseInOut,
    Spring,
    Reveal,
    Linear,
}

impl AnimPreset {
    const fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::EaseOut,
            2 => Self::EaseInOut,
            3 => Self::Spring,
            4 => Self::Reveal,
            5 => Self::Linear,
            _ => Self::None,
        }
    }

    const fn to_index(self) -> usize {
        match self {
            Self::None => 0,
            Self::EaseOut => 1,
            Self::EaseInOut => 2,
            Self::Spring => 3,
            Self::Reveal => 4,
            Self::Linear => 5,
        }
    }

    fn motion(self, ms: i32) -> Option<Motion> {
        let secs = (ms.clamp(40, 2000) as f32) / 1000.0;
        match self {
            Self::None => None,
            Self::EaseOut => Some(Motion::new(secs).ease_out()),
            Self::EaseInOut => Some(Motion::new(secs).ease_in_out()),
            Self::Spring => Some(Motion::new(secs).cubic_bezier(0.34, 1.56, 0.64, 1.0)),
            Self::Reveal => Some(Motion::new(secs).cubic_bezier(0.2, 0.0, 0.0, 1.0)),
            Self::Linear => Some(Motion::new(secs).linear()),
        }
    }

    fn rust_motion_expr(self, ms: i32) -> Option<String> {
        let secs = (ms.clamp(40, 2000) as f32) / 1000.0;
        match self {
            Self::None => None,
            Self::EaseOut => Some(format!("Motion::new({secs:.2}).ease_out()")),
            Self::EaseInOut => Some(format!("Motion::new({secs:.2}).ease_in_out()")),
            Self::Spring => Some(format!("Motion::new({secs:.2}).cubic_bezier(0.34, 1.56, 0.64, 1.0)")),
            Self::Reveal => Some(format!("Motion::new({secs:.2}).cubic_bezier(0.2, 0.0, 0.0, 1.0)")),
            Self::Linear => Some(format!("Motion::new({secs:.2}).linear()")),
        }
    }
}

#[derive(Debug, Clone)]
struct WidgetNode {
    id: u32,
    kind: WidgetKind,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    text_idx: usize,
    font_choice: FontChoice,
    bool_val: bool,
    int_val: i32,
    seg_val: usize,
    pad: i32,
    gap: i32,
    rounded: u8,
    anim_preset: AnimPreset,
    anim_ms: i32,
    children: Vec<WidgetNode>,
    last_rect: IRect,
}

impl WidgetNode {
    fn rect(&self) -> IRect {
        IRect::new(self.x, self.y, self.w.max(8), self.h.max(6))
    }

    fn text(&self) -> &'static str {
        TEXT_PRESETS[self.text_idx % TEXT_PRESETS.len()]
    }

    fn container_style(&self) -> Style {
        let base = match self.kind {
            WidgetKind::Row => Style::row(),
            _ => Style::column(),
        };
        let mut s = base.w(self.w.max(8)).h(self.h.max(6)).p(self.pad.max(0)).gap(self.gap.max(0));
        if self.rounded > 0 {
            s = s.rounded(self.rounded);
        }
        s
    }

    fn uses_motion_export(&self) -> bool {
        self.anim_preset != AnimPreset::None
            && matches!(self.kind, WidgetKind::Progress | WidgetKind::Gauge)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragAction {
    Move { grab_dx: i32, grab_dy: i32 },
    Resize { start_w: i32, start_h: i32, start_dx: i32, start_dy: i32 },
}

struct DesignerProject {
    profile_idx: usize,
    mode_idx: usize, // 0 = Edit (Drag/Resize), 1 = Live Interactive Preview
    snap_grid: bool,
    default_cjk_idx: usize, // 0 = 12px 1bpp, 1 = 15px 4bpp, 2 = 20px 4bpp
    nodes: Vec<WidgetNode>,
    selected_id: Option<u32>,
    next_id: u32,
    drag: Option<DragAction>,
    pointer_was_down: bool,
    toast_open: bool,
    toast_frames: u32,
    export_btn_rect: IRect,
    export_path: PathBuf,
}

impl DesignerProject {
    fn new(export_path: PathBuf) -> Self {
        let mut proj = Self {
            profile_idx: 0,
            mode_idx: 0,
            snap_grid: true,
            default_cjk_idx: 0,
            nodes: Vec::new(),
            selected_id: None,
            next_id: 1,
            drag: None,
            pointer_was_down: false,
            toast_open: false,
            toast_frames: 0,
            export_btn_rect: IRect::new(752, 6, 104, 24),
            export_path,
        };
        proj.load_preset_for_profile(DeviceProfile::Oled128x64);
        proj
    }

    fn profile(&self) -> DeviceProfile {
        DeviceProfile::from_index(self.profile_idx)
    }

    fn default_cjk_font(&self) -> FontChoice {
        match self.default_cjk_idx {
            0 => FontChoice::Cjk12_1Bpp,
            2 => FontChoice::Cjk20_4Bpp,
            _ => FontChoice::Cjk15_4Bpp,
        }
    }

    fn load_preset_for_profile(&mut self, profile: DeviceProfile) {
        self.nodes.clear();
        self.next_id = 1;
        match profile {
            DeviceProfile::Oled128x64 => {
                self.default_cjk_idx = 0;
                // Crisp 128x64 Chinese dashboard layout (`FONT_CJK_12_1BPP`), zero widget overlap
                self.push_preset(WidgetKind::Label, 2, 2, 62, 13, 0, FontChoice::Cjk12_1Bpp, true, 76);
                self.push_preset(WidgetKind::Badge, 68, 1, 58, 15, 5, FontChoice::Cjk12_1Bpp, true, 0);
                self.push_preset(WidgetKind::Switch, 2, 19, 76, 14, 2, FontChoice::Cjk12_1Bpp, true, 0);
                self.push_preset(WidgetKind::Progress, 2, 37, 78, 8, 1, FontChoice::Cjk12_1Bpp, true, 78);
                self.push_preset(WidgetKind::Slider, 2, 49, 78, 12, 3, FontChoice::Cjk12_1Bpp, true, 78);
                self.push_preset(WidgetKind::Gauge, 86, 21, 40, 40, 3, FontChoice::Ascii5x7, true, 78);
            }
            DeviceProfile::St7789_284x240 | DeviceProfile::Mpu480x320 => {
                self.default_cjk_idx = 1;
                self.push_preset(WidgetKind::Label, 10, 10, 140, 24, 0, FontChoice::Cjk20_4Bpp, true, 82);
                self.push_preset(WidgetKind::Badge, 196, 10, 76, 22, 5, FontChoice::Cjk15_4Bpp, true, 0);
                self.push_preset(WidgetKind::Segmented, 10, 40, 260, 24, 1, FontChoice::Cjk15_4Bpp, true, 1);
                self.push_preset(WidgetKind::Switch, 10, 72, 108, 22, 1, FontChoice::Cjk15_4Bpp, true, 0);
                self.push_preset(WidgetKind::Button, 126, 70, 68, 24, 4, FontChoice::Cjk15_4Bpp, false, 0);
                let p_idx = self.push_preset(WidgetKind::Progress, 10, 104, 178, 14, 2, FontChoice::Cjk15_4Bpp, true, 82);
                self.nodes[p_idx].anim_preset = AnimPreset::EaseOut;
                self.nodes[p_idx].anim_ms = 180;
                self.push_preset(WidgetKind::Slider, 10, 128, 178, 14, 3, FontChoice::Cjk15_4Bpp, true, 82);
                let g_idx = self.push_preset(WidgetKind::Gauge, 198, 72, 76, 76, 3, FontChoice::Ascii5x7, true, 82);
                self.nodes[g_idx].anim_preset = AnimPreset::Spring;
                self.nodes[g_idx].anim_ms = 220;
                self.push_preset(WidgetKind::Checkbox, 10, 154, 110, 22, 6, FontChoice::Cjk15_4Bpp, true, 0);

                // Nested container showcase (`card` -> `row` -> `col` + `badge` + animated `progress`)
                let mut child_lbl = self.make_node(WidgetKind::Label, 0, 0, 80, 14, 3, FontChoice::Cjk12_1Bpp, true, 0);
                child_lbl.last_rect = IRect::EMPTY;
                let mut child_prog = self.make_node(WidgetKind::Progress, 0, 0, 140, 10, 2, FontChoice::Cjk12_1Bpp, true, 64);
                child_prog.anim_preset = AnimPreset::Spring;
                child_prog.anim_ms = 220;
                let mut col_node = self.make_node(WidgetKind::Col, 0, 0, 148, 36, 0, FontChoice::Cjk12_1Bpp, true, 0);
                col_node.pad = 0;
                col_node.gap = 2;
                col_node.children = vec![child_lbl, child_prog];

                let child_badge = self.make_node(WidgetKind::Badge, 0, 0, 72, 20, 2, FontChoice::Cjk15_4Bpp, true, 0);
                let mut row_node = self.make_node(WidgetKind::Row, 0, 0, 252, 40, 0, FontChoice::Cjk15_4Bpp, true, 0);
                row_node.pad = 2;
                row_node.gap = 8;
                row_node.children = vec![col_node, child_badge];

                let mut card_node = self.make_node(WidgetKind::Card, 10, 180, 264, 52, 0, FontChoice::Cjk15_4Bpp, true, 0);
                card_node.pad = 5;
                card_node.gap = 4;
                card_node.rounded = 1;
                card_node.children = vec![row_node];
                self.nodes.push(card_node);
            }
        }
        self.selected_id = self.nodes.first().map(|n| n.id);
    }

    #[allow(clippy::too_many_arguments)]
    fn make_node(
        &mut self,
        kind: WidgetKind,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        text_idx: usize,
        font_choice: FontChoice,
        bool_val: bool,
        int_val: i32,
    ) -> WidgetNode {
        let id = self.next_id;
        self.next_id += 1;
        WidgetNode {
            id,
            kind,
            x,
            y,
            w,
            h,
            text_idx,
            font_choice,
            bool_val,
            int_val,
            seg_val: 1,
            pad: match kind {
                WidgetKind::Card => 6,
                WidgetKind::Row | WidgetKind::Col => 4,
                _ => 0,
            },
            gap: if kind.is_container() { 4 } else { 0 },
            rounded: if matches!(kind, WidgetKind::Card | WidgetKind::Button) { 1 } else { 0 },
            anim_preset: AnimPreset::None,
            anim_ms: 180,
            children: Vec::new(),
            last_rect: IRect::new(x, y, w.max(8), h.max(6)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_preset(
        &mut self,
        kind: WidgetKind,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        text_idx: usize,
        font_choice: FontChoice,
        bool_val: bool,
        int_val: i32,
    ) -> usize {
        let node = self.make_node(kind, x, y, w, h, text_idx, font_choice, bool_val, int_val);
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn spawn_widget(&mut self, kind: WidgetKind) {
        let mono = self.profile() == DeviceProfile::Oled128x64;
        let (dw, dh) = kind.default_size(mono);
        let (sw, sh) = self.profile().resolution();
        let offset = ((self.nodes.len() as i32) * 6) % 24;
        let x = (8 + offset).min((sw - dw).max(0));
        let y = (8 + offset).min((sh - dh).max(0));
        let font_choice = self.default_cjk_font();
        let mut node = self.make_node(
            kind,
            x,
            y,
            dw,
            dh,
            (self.next_id as usize) % TEXT_PRESETS.len(),
            font_choice,
            true,
            68,
        );
        node.seg_val = 0;
        let new_id = node.id;

        // If a container is currently selected, nest the newly spawned widget inside it!
        if let Some(sel_id) = self.selected_id
            && let Some(parent) = find_node_mut(&mut self.nodes, sel_id)
            && parent.kind.is_container()
        {
            parent.children.push(node);
            self.selected_id = Some(new_id);
            return;
        }

        self.nodes.push(node);
        self.selected_id = Some(new_id);
    }

    /// Generates clean, zero-heap, ready-to-compile `#![no_std]` Rust source code for `mio-embedded`!
    fn generate_rust_code(&self) -> String {
        let (sw, sh) = self.profile().resolution();
        let theme_expr = if self.profile() == DeviceProfile::Oled128x64 {
            "Theme::MONO"
        } else {
            "Theme::DARK"
        };

        // Emit only the imports this layout actually uses, so the exported module compiles
        // warning-free under `#[deny(warnings)]` (verified by `tests/designer_codegen.rs`).
        let mut flags = ImportFlags::default();
        collect_imports(&self.nodes, &mut flags);
        let mut core_imports = vec!["AnimContext", "Canvas", "IRect", "Input", "Theme", "Ui"];
        if flags.button {
            core_imports.push("ButtonVariant");
        }
        if flags.style {
            core_imports.push("Style");
        }
        if flags.gauge {
            core_imports.push("FixedText");
        }
        if flags.icon {
            core_imports.push("IconName");
        }
        if flags.badge {
            core_imports.push("Tone");
        }
        if flags.motion {
            core_imports.push("Motion");
        }
        let mut font_imports = flags.fonts;
        core_imports.sort_unstable();
        font_imports.sort_unstable();
        font_imports.dedup();

        let mut src = String::new();
        let _ = writeln!(
            src,
            "// @generated by `mio-embedded` Visual Designer (`{sw}x{sh}`).\n\
             // Zero-heap `#![no_std]` immediate-mode UI module.\n\n\
             use mio_embedded::{{{}}};",
            core_imports.join(", ")
        );
        if !font_imports.is_empty() {
            let _ = writeln!(src, "use mio_embedded::{{{}}};", font_imports.join(", "));
        }
        let _ = writeln!(src);

        let _ = writeln!(src, "#[derive(Debug, Clone, Copy)]");
        let _ = writeln!(src, "pub struct DesignedState {{");
        emit_state_fields(&mut src, &self.nodes);
        let _ = writeln!(src, "}}\n");

        let _ = writeln!(src, "impl Default for DesignedState {{");
        let _ = writeln!(src, "    fn default() -> Self {{");
        let _ = writeln!(src, "        Self {{");
        emit_state_defaults(&mut src, &self.nodes);
        let _ = writeln!(src, "        }}");
        let _ = writeln!(src, "    }}");
        let _ = writeln!(src, "}}\n");

        let _ = writeln!(
            src,
            "#[allow(clippy::too_many_arguments)]\n\
             pub fn render_designed_ui<C: Canvas + ?Sized>(\n\
             \x20   canvas: &mut C,\n\
             \x20   screen: IRect,\n\
             \x20   state: &mut DesignedState,\n\
             \x20   anim: Option<&mut (dyn AnimContext + 'static)>,\n\
             \x20   input: Input,\n\
             \x20   focus_idx: usize,\n\
             \x20   adjust_delta: i32,\n\
             ) -> usize {{"
        );
        let _ = writeln!(src, "    let theme = {theme_expr};");
        let _ = writeln!(
            src,
            "    let mut ui = Ui::new(canvas, screen, theme, input)\n\
             \x20       .with_focus(focus_idx)\n\
             \x20       .with_adjust(adjust_delta);"
        );
        let _ = writeln!(
            src,
            "    if let Some(a) = anim {{\n\
             \x20       ui = ui.with_animator(a);\n\
             \x20   }}"
        );

        for node in &self.nodes {
            emit_render_node(&mut src, node, 4, true);
        }

        let _ = writeln!(src, "    ui.focusable_count()");
        let _ = writeln!(src, "}}");
        src
    }
}

#[derive(Default)]
struct ImportFlags {
    button: bool,
    style: bool,
    gauge: bool,
    icon: bool,
    badge: bool,
    motion: bool,
    fonts: Vec<&'static str>,
}

fn collect_imports(nodes: &[WidgetNode], flags: &mut ImportFlags) {
    for node in nodes {
        match node.kind {
            WidgetKind::Button => {
                flags.button = true;
                flags.style = true;
            }
            WidgetKind::Row | WidgetKind::Col | WidgetKind::Card => {
                flags.style = true;
            }
            WidgetKind::Gauge => flags.gauge = true,
            WidgetKind::Icon => flags.icon = true,
            WidgetKind::Badge => flags.badge = true,
            _ => {}
        }
        if node.uses_motion_export() {
            flags.motion = true;
        }
        if !node.kind.is_container() {
            flags.fonts.push(node_font_ident(node));
        }
        collect_imports(&node.children, flags);
    }
}

fn emit_state_fields(src: &mut String, nodes: &[WidgetNode]) {
    for node in nodes {
        match node.kind {
            WidgetKind::Switch | WidgetKind::Checkbox => {
                let _ = writeln!(src, "    pub w{}_on: bool,", node.id);
            }
            WidgetKind::Progress | WidgetKind::Slider | WidgetKind::Gauge => {
                let _ = writeln!(src, "    pub w{}_val: i32,", node.id);
            }
            WidgetKind::Segmented => {
                let _ = writeln!(src, "    pub w{}_seg: usize,", node.id);
            }
            WidgetKind::Button => {
                let _ = writeln!(src, "    pub w{}_clicks: u32,", node.id);
            }
            _ => {}
        }
        emit_state_fields(src, &node.children);
    }
}

fn emit_state_defaults(src: &mut String, nodes: &[WidgetNode]) {
    for node in nodes {
        match node.kind {
            WidgetKind::Switch | WidgetKind::Checkbox => {
                let _ = writeln!(src, "            w{}_on: {},", node.id, node.bool_val);
            }
            WidgetKind::Progress | WidgetKind::Slider | WidgetKind::Gauge => {
                let _ = writeln!(src, "            w{}_val: {},", node.id, node.int_val);
            }
            WidgetKind::Segmented => {
                let _ = writeln!(src, "            w{}_seg: {},", node.id, node.seg_val);
            }
            WidgetKind::Button => {
                let _ = writeln!(src, "            w{}_clicks: 0,", node.id);
            }
            _ => {}
        }
        emit_state_defaults(src, &node.children);
    }
}

fn emit_container_style_expr(node: &WidgetNode) -> String {
    let mut s = match node.kind {
        WidgetKind::Row => format!("Style::row().w({}).h({})", node.w, node.h),
        _ => format!("Style::column().w({}).h({})", node.w, node.h),
    };
    if node.pad > 0 {
        let _ = write!(s, ".p({})", node.pad);
    }
    if node.gap > 0 {
        let _ = write!(s, ".gap({})", node.gap);
    }
    if node.rounded > 0 {
        let _ = write!(s, ".rounded({})", node.rounded);
    }
    s
}

fn emit_render_node(src: &mut String, node: &WidgetNode, indent: usize, is_top_level: bool) {
    let pad = " ".repeat(indent);
    if is_top_level {
        let _ = writeln!(
            src,
            "{pad}ui.at(IRect::new({}, {}, {}, {}), |ui| {{",
            node.x, node.y, node.w, node.h
        );
        emit_render_node_inner(src, node, indent + 4);
        let _ = writeln!(src, "{pad}}});");
    } else {
        emit_render_node_inner(src, node, indent);
    }
}

fn emit_render_node_inner(src: &mut String, node: &WidgetNode, indent: usize) {
    let pad = " ".repeat(indent);
    if node.kind.is_container() {
        let method = match node.kind {
            WidgetKind::Row => "row",
            WidgetKind::Col => "col",
            WidgetKind::Card => "card",
            _ => unreachable!(),
        };
        let style_expr = emit_container_style_expr(node);
        let _ = writeln!(src, "{pad}ui.{method}({style_expr}, |ui| {{");
        for child in &node.children {
            emit_render_node(src, child, indent + 4, false);
        }
        let _ = writeln!(src, "{pad}}});");
        return;
    }

    let (w, h) = (node.w, node.h);
    let txt = node.text();
    let font_id = node_font_ident(node);
    let _ = writeln!(src, "{pad}ui.set_font(&{font_id});");
    match node.kind {
        WidgetKind::Label => {
            let _ = writeln!(src, "{pad}let _ = ui.heading({txt:?});");
        }
        WidgetKind::Button => {
            let _ = writeln!(
                src,
                "{pad}if ui.button_variant({txt:?}, ButtonVariant::Primary, Style::new().w({w}).h({h}).rounded(1)).clicked() {{\n\
                 {pad}    state.w{id}_clicks = state.w{id}_clicks.wrapping_add(1);\n\
                 {pad}}}",
                id = node.id
            );
        }
        WidgetKind::Switch => {
            let _ = writeln!(
                src,
                "{pad}let _ = ui.switch({txt:?}, &mut state.w{id}_on);",
                id = node.id
            );
        }
        WidgetKind::Checkbox => {
            let _ = writeln!(
                src,
                "{pad}let _ = ui.checkbox({txt:?}, &mut state.w{id}_on);",
                id = node.id
            );
        }
        WidgetKind::Progress => {
            if let Some(motion_expr) = node.anim_preset.rust_motion_expr(node.anim_ms) {
                let _ = writeln!(
                    src,
                    "{pad}let anim_v = ui.animate_length(\"w{id}_anim\", state.w{id}_val.clamp(0, 100) as f32, {motion_expr});\n\
                     {pad}let _ = ui.progress({w}, {h}, anim_v.clamp(0.0, 100.0) as u8);",
                    id = node.id
                );
            } else {
                let _ = writeln!(
                    src,
                    "{pad}let _ = ui.progress({w}, {h}, state.w{id}_val.clamp(0, 100) as u8);",
                    id = node.id
                );
            }
        }
        WidgetKind::Slider => {
            let _ = writeln!(
                src,
                "{pad}let _ = ui.slider({w}, &mut state.w{id}_val, 0..=100);",
                id = node.id
            );
        }
        WidgetKind::Gauge => {
            let _ = writeln!(
                src,
                "{pad}let mut lbl = FixedText::<8>::new();\n\
                 {pad}lbl.push_i32(state.w{id}_val);\n\
                 {pad}lbl.push_str(\"%\");",
                id = node.id
            );
            if let Some(motion_expr) = node.anim_preset.rust_motion_expr(node.anim_ms) {
                let _ = writeln!(
                    src,
                    "{pad}let anim_v = ui.animate_length(\"w{id}_anim\", state.w{id}_val.clamp(0, 100) as f32, {motion_expr});\n\
                     {pad}let _ = ui.gauge({sz}, anim_v.clamp(0.0, 100.0) as u8, lbl.as_str());",
                    id = node.id,
                    sz = w.min(h)
                );
            } else {
                let _ = writeln!(
                    src,
                    "{pad}let _ = ui.gauge({sz}, state.w{id}_val.clamp(0, 100) as u8, lbl.as_str());",
                    id = node.id,
                    sz = w.min(h)
                );
            }
        }
        WidgetKind::Segmented => {
            let _ = writeln!(
                src,
                "{pad}let _ = ui.segmented(&[\"自动\", \"极速\", \"同步\"], &mut state.w{id}_seg, {w}, {h});",
                id = node.id
            );
        }
        WidgetKind::Badge => {
            let _ = writeln!(src, "{pad}let _ = ui.badge({txt:?}, Tone::Success);");
        }
        WidgetKind::Icon => {
            let _ = writeln!(
                src,
                "{pad}let _ = ui.icon(IconName::Cpu, {sz}, theme.accent);",
                sz = w.min(h)
            );
        }
        WidgetKind::Row | WidgetKind::Col | WidgetKind::Card => {}
    }
}

fn find_node(nodes: &[WidgetNode], id: u32) -> Option<&WidgetNode> {
    for node in nodes {
        if node.id == id {
            return Some(node);
        }
        if let Some(found) = find_node(&node.children, id) {
            return Some(found);
        }
    }
    None
}

fn find_node_mut(nodes: &mut [WidgetNode], id: u32) -> Option<&mut WidgetNode> {
    for node in nodes {
        if node.id == id {
            return Some(node);
        }
        if let Some(found) = find_node_mut(&mut node.children, id) {
            return Some(found);
        }
    }
    None
}

fn is_top_level_node(nodes: &[WidgetNode], id: u32) -> bool {
    nodes.iter().any(|n| n.id == id)
}

fn node_count_recursive(nodes: &[WidgetNode]) -> usize {
    nodes.iter().map(|n| 1 + node_count_recursive(&n.children)).sum()
}

fn hit_test_tree(nodes: &[WidgetNode], dx: i32, dy: i32) -> Option<(u32, IRect, bool)> {
    for node in nodes.iter().rev() {
        if let Some(child_hit) = hit_test_tree(&node.children, dx, dy) {
            return Some((child_hit.0, child_hit.1, false));
        }
        if node.last_rect.contains(dx, dy) {
            return Some((node.id, node.last_rect, true));
        }
    }
    None
}

fn delete_node_by_id(nodes: &mut Vec<WidgetNode>, id: u32) -> bool {
    if let Some(pos) = nodes.iter().position(|n| n.id == id) {
        nodes.remove(pos);
        return true;
    }
    for node in nodes.iter_mut() {
        if delete_node_by_id(&mut node.children, id) {
            return true;
        }
    }
    false
}

fn move_node_by_id(nodes: &mut [WidgetNode], id: u32, up: bool) -> bool {
    if let Some(pos) = nodes.iter().position(|n| n.id == id) {
        if up && pos + 1 < nodes.len() {
            nodes.swap(pos, pos + 1);
            return true;
        } else if !up && pos > 0 {
            nodes.swap(pos, pos - 1);
            return true;
        }
        return false;
    }
    for node in nodes.iter_mut() {
        if move_node_by_id(&mut node.children, id, up) {
            return true;
        }
    }
    false
}

/// Font actually used to render `node` (the gauge's centre percentage is always drawn in 5x7,
/// matching `draw_device_nodes`).
fn node_font_ident(node: &WidgetNode) -> &'static str {
    if node.kind == WidgetKind::Gauge {
        FontChoice::Ascii5x7.rust_ident()
    } else {
        node.font_choice.rust_ident()
    }
}

fn draw_device_node_inner<C: Canvas + ?Sized>(
    ui: &mut Ui<'_, C>,
    theme: Theme,
    node: &mut WidgetNode,
) {
    if node.kind.is_container() {
        let style = node.container_style();
        let rect = match node.kind {
            WidgetKind::Row => ui.row(style, |ui| {
                for child in node.children.iter_mut() {
                    draw_device_node_inner(ui, theme, child);
                }
            }),
            WidgetKind::Col => ui.col(style, |ui| {
                for child in node.children.iter_mut() {
                    draw_device_node_inner(ui, theme, child);
                }
            }),
            WidgetKind::Card => ui.card(style, |ui| {
                for child in node.children.iter_mut() {
                    draw_device_node_inner(ui, theme, child);
                }
            }),
            _ => IRect::EMPTY,
        };
        node.last_rect = rect;
        return;
    }

    let r = node.rect();
    let font = node.font_choice.font_ref();
    let txt = node.text();
    ui.set_font(font);
    let resp_rect = match node.kind {
        WidgetKind::Label => ui.heading(txt).rect,
        WidgetKind::Button => {
            let resp = ui.button_variant(
                txt,
                ButtonVariant::Primary,
                Style::new().w(r.width()).h(r.height()).rounded(1),
            );
            if resp.clicked() {
                node.bool_val = !node.bool_val;
            }
            resp.rect
        }
        WidgetKind::Switch => ui.switch(txt, &mut node.bool_val).rect,
        WidgetKind::Checkbox => ui.checkbox(txt, &mut node.bool_val).rect,
        WidgetKind::Progress => {
            let target = node.int_val.clamp(0, 100) as f32;
            let val = if let Some(motion) = node.anim_preset.motion(node.anim_ms) {
                ui.animate_length(("w_anim", node.id as usize), target, motion)
            } else {
                target
            };
            ui.progress(r.width(), r.height(), val.clamp(0.0, 100.0) as u8).rect
        }
        WidgetKind::Slider => ui.slider(r.width(), &mut node.int_val, 0..=100).rect,
        WidgetKind::Gauge => {
            let mut pct = FixedText::<8>::new();
            pct.push_i32(node.int_val.clamp(0, 100));
            pct.push_str("%");
            ui.set_font(&FONT_5X7);
            let target = node.int_val.clamp(0, 100) as f32;
            let val = if let Some(motion) = node.anim_preset.motion(node.anim_ms) {
                ui.animate_length(("w_anim", node.id as usize), target, motion)
            } else {
                target
            };
            ui.gauge(
                r.width().min(r.height()),
                val.clamp(0.0, 100.0) as u8,
                pct.as_str(),
            )
        }
        WidgetKind::Segmented => ui
            .segmented(
                &["自动", "极速", "同步"],
                &mut node.seg_val,
                r.width(),
                r.height(),
            )
            .rect,
        WidgetKind::Badge => ui.badge(txt, Tone::Success).rect,
        WidgetKind::Icon => ui.icon(IconName::Cpu, r.width().min(r.height()), theme.accent).rect,
        WidgetKind::Row | WidgetKind::Col | WidgetKind::Card => IRect::EMPTY,
    };
    if !resp_rect.is_empty() {
        node.last_rect = resp_rect;
    }
}

fn draw_device_nodes<C: Canvas + ?Sized>(
    canvas: &mut C,
    dev_screen: IRect,
    theme: Theme,
    nodes: &mut [WidgetNode],
    anim: Option<&mut (dyn AnimContext + 'static)>,
    dev_input: Input,
) {
    let mut ui = Ui::new(canvas, dev_screen, theme, dev_input);
    if let Some(a) = anim {
        ui = ui.with_animator(a);
    }
    for node in nodes.iter_mut() {
        let r = node.rect();
        node.last_rect = r;
        ui.at(r, |ui| {
            draw_device_node_inner(ui, theme, node);
        });
    }
}

/// Renders the simulated target device framebuffer (`128×64 Mono1`, `284×240 Rgb565`, or `480×320 Xrgb8888`)
/// into a `Vec<Color>` so it can be blitted onto the Studio's center stage with zoom & pixel grid!
fn render_device_preview(
    proj: &mut DesignerProject,
    dev_anim: &mut Animator<48, 16>,
    dev_input: Input,
) -> (i32, i32, Vec<Color>) {
    let profile = proj.profile();
    let (dw, dh) = profile.resolution();
    let dev_screen = IRect::new(0, 0, dw, dh);
    let mut dmg = DamageList::<2>::with_bounds(dev_screen);
    dmg.push(dev_screen);

    match profile {
        DeviceProfile::Oled128x64 => {
            struct MonoCapture {
                w: usize,
                pixels: Vec<Color>,
            }
            impl MonoPageSink for MonoCapture {
                type Error = ();
                fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), ()> {
                    let y_base = (page as usize) * 8;
                    for (i, &b) in bytes.iter().enumerate() {
                        let x = (x0 as usize) + i;
                        for bit in 0..8usize {
                            let on = ((b >> bit) & 1) != 0;
                            self.pixels[(y_base + bit) * self.w + x] = if on {
                                Color::from_hex(0x9FF8FF) // crisp cyan-white OLED phosphor tint!
                            } else {
                                Color::from_hex(0x070B10)
                            };
                        }
                    }
                    Ok(())
                }
            }
            let mut cap = MonoCapture {
                w: dw as usize,
                pixels: vec![Color::from_hex(0x070B10); (dw * dh) as usize],
            };
            let mut page_buf = [0u8; 128];
            let mut first = true;
            let _ = render_mono_pages(&dmg, dh, Color::BLACK, &mut page_buf, &mut cap, |c: &mut MonoPageBuffer<'_>| {
                let inp = if first { dev_input } else { Input::default() };
                first = false;
                draw_device_nodes(c, dev_screen, Theme::MONO, &mut proj.nodes, Some(dev_anim), inp);
            });
            (dw, dh, cap.pixels)
        }
        DeviceProfile::St7789_284x240 => {
            struct Rgb565Capture {
                w: usize,
                pixels: Vec<Color>,
            }
            impl DisplaySink<Rgb565> for Rgb565Capture {
                type Error = ();
                fn flush(&mut self, rect: IRect, px: &[Rgb565]) -> Result<(), ()> {
                    use mio_embedded::Pixel;
                    let rw = rect.width() as usize;
                    for r in 0..(rect.height() as usize) {
                        let dy = rect.y0 as usize + r;
                        for c in 0..rw {
                            self.pixels[dy * self.w + rect.x0 as usize + c] =
                                px[r * rw + c].to_color();
                        }
                    }
                    Ok(())
                }
            }
            let mut cap = Rgb565Capture {
                w: dw as usize,
                pixels: vec![Theme::DARK.bg; (dw * dh) as usize],
            };
            let mut strip_buf = [Rgb565::BLACK; 284 * 8];
            let mut first = true;
            let _ = render_strips(&dmg, Theme::DARK.bg, &mut strip_buf, &mut cap, |c| {
                let inp = if first { dev_input } else { Input::default() };
                first = false;
                draw_device_nodes(c, dev_screen, Theme::DARK, &mut proj.nodes, Some(dev_anim), inp);
            });
            (dw, dh, cap.pixels)
        }
        DeviceProfile::Mpu480x320 => {
            struct XrgbCapture {
                w: usize,
                pixels: Vec<Color>,
            }
            impl DisplaySink<Xrgb8888> for XrgbCapture {
                type Error = ();
                fn flush(&mut self, rect: IRect, px: &[Xrgb8888]) -> Result<(), ()> {
                    use mio_embedded::Pixel;
                    let rw = rect.width() as usize;
                    for r in 0..(rect.height() as usize) {
                        let dy = rect.y0 as usize + r;
                        for c in 0..rw {
                            self.pixels[dy * self.w + rect.x0 as usize + c] =
                                px[r * rw + c].to_color();
                        }
                    }
                    Ok(())
                }
            }
            let mut cap = XrgbCapture {
                w: dw as usize,
                pixels: vec![Theme::DARK.bg; (dw * dh) as usize],
            };
            let mut strip_buf = vec![Xrgb8888::BLACK; 480 * 16];
            let mut first = true;
            let _ = render_strips(&dmg, Theme::DARK.bg, &mut strip_buf, &mut cap, |c| {
                let inp = if first { dev_input } else { Input::default() };
                first = false;
                draw_device_nodes(c, dev_screen, Theme::DARK, &mut proj.nodes, Some(dev_anim), inp);
            });
            (dw, dh, cap.pixels)
        }
    }
}

fn stage_device_origin(profile: DeviceProfile) -> (IRect, IRect, i32) {
    let stage_panel = IRect::new(190, 44, 524, 528);
    let (dw, dh) = profile.resolution();
    let zoom = profile.zoom();
    let zw = dw * zoom;
    let zh = dh * zoom;
    let x0 = stage_panel.x0 + (stage_panel.width() - zw) / 2;
    let y0 = stage_panel.y0 + 28 + (stage_panel.height() - 36 - zh) / 2;
    (stage_panel, IRect::new(x0, y0, zw, zh), zoom)
}

fn handle_stage_pointer(proj: &mut DesignerProject, input: Input) -> Input {
    let profile = proj.profile();
    let (dw, dh) = profile.resolution();
    let (_, dev_view, zoom) = stage_device_origin(profile);

    // In Live Interactive Mode (`mode_idx == 1`), translate studio pointer into device coordinates!
    if proj.mode_idx == 1 {
        proj.drag = None;
        proj.pointer_was_down = input.pointer_down;
        let mapped_pt = input.pointer.and_then(|(mx, my)| {
            if dev_view.contains(mx, my) {
                Some(((mx - dev_view.x0) / zoom, (my - dev_view.y0) / zoom))
            } else {
                None
            }
        });
        return Input {
            pointer: mapped_pt,
            pointer_down: mapped_pt.is_some() && input.pointer_down,
            pointer_clicked: mapped_pt.is_some() && input.pointer_clicked,
            confirm: false,
        };
    }

    // Edit Mode (`mode_idx == 0`): Mouse Drag-and-Drop + Bottom-Right Corner Resize!
    let just_pressed = input.pointer_down && !proj.pointer_was_down;
    proj.pointer_was_down = input.pointer_down;

    if !input.pointer_down {
        proj.drag = None;
        return Input::default();
    }

    let Some((mx, my)) = input.pointer else {
        return Input::default();
    };

    let dx = (mx - dev_view.x0) / zoom;
    let dy = (my - dev_view.y0) / zoom;

    if just_pressed && dev_view.contains(mx, my) {
        // 1. Check resize handle of currently selected widget first (`5x5` device corner zone)
        if let Some(sel_id) = proj.selected_id
            && let Some(node) = find_node(&proj.nodes, sel_id)
        {
            let r = node.last_rect;
            let handle_zone = IRect::new(r.x1 - 5, r.y1 - 5, 8, 8);
            if handle_zone.contains(dx, dy) {
                proj.drag = Some(DragAction::Resize {
                    start_w: node.w,
                    start_h: node.h,
                    start_dx: dx,
                    start_dy: dy,
                });
                return Input::default();
            }
        }

        // 2. Hit-test topmost widget (reverse z-order, including nested container children)
        if let Some((hit_id, rect, is_top)) = hit_test_tree(&proj.nodes, dx, dy) {
            proj.selected_id = Some(hit_id);
            proj.drag = if is_top {
                Some(DragAction::Move {
                    grab_dx: dx - rect.x0,
                    grab_dy: dy - rect.y0,
                })
            } else {
                None
            };
        } else {
            proj.selected_id = None;
            proj.drag = None;
        }
    } else if let (Some(sel_id), Some(drag)) = (proj.selected_id, proj.drag) {
        let snap = if proj.snap_grid { 2 } else { 1 };
        let is_top = is_top_level_node(&proj.nodes, sel_id);
        if let Some(node) = find_node_mut(&mut proj.nodes, sel_id) {
            match drag {
                DragAction::Move { grab_dx, grab_dy } if is_top => {
                    let raw_x = dx - grab_dx;
                    let raw_y = dy - grab_dy;
                    let sx = ((raw_x + snap / 2) / snap) * snap;
                    let sy = ((raw_y + snap / 2) / snap) * snap;
                    node.x = sx.clamp(0, (dw - node.w).max(0));
                    node.y = sy.clamp(0, (dh - node.h).max(0));
                }
                DragAction::Move { .. } => {}
                DragAction::Resize {
                    start_w,
                    start_h,
                    start_dx,
                    start_dy,
                } => {
                    let raw_w = start_w + (dx - start_dx);
                    let raw_h = start_h + (dy - start_dy);
                    let sw_val = ((raw_w + snap / 2) / snap) * snap;
                    let sh_val = ((raw_h + snap / 2) / snap) * snap;
                    node.w = sw_val.clamp(12, dw - node.x);
                    node.h = sh_val.clamp(7, dh - node.y);
                }
            }
        }
    }

    Input::default()
}

fn draw_studio_frame(
    canvas: &mut StripBuffer<'_, Xrgb8888>,
    proj: &mut DesignerProject,
    studio_anim: &mut Animator<64, 16>,
    dev_img: &(i32, i32, Vec<Color>),
    studio_input: Input,
    focus_idx: usize,
) -> (usize, bool) {
    let screen = IRect::new(0, 0, STUDIO_W, STUDIO_H);
    let theme = Theme::DARK;
    let mut exported = false;
    let old_profile = proj.profile_idx;

    let mut ui = Ui::new(canvas, screen, theme, studio_input)
        .with_font(&FONT_CJK_15_4BPP)
        .with_focus(focus_idx)
        .with_animator(studio_anim);

    // 1. Top Studio Header Bar (`y = 0..38`)
    ui.at(IRect::new(0, 0, STUDIO_W, 38), |ui| {
        ui.row(
            Style::row()
                .w(STUDIO_W)
                .h(38)
                .px(10)
                .py(6)
                .gap(10)
                .bg(theme.surface)
                .border(theme.border),
            |ui| {
                ui.icon(IconName::Layers, 22, theme.accent);
                ui.text_sized("波特律动 Mio 设计器", &FONT_CJK_20_4BPP, theme.text);
                ui.segmented(
                    &["128x64单色", "284x240彩屏", "480x320桌面"],
                    &mut proj.profile_idx,
                    258,
                    24,
                );
                ui.segmented(&["拖拽编辑", "实时交互"], &mut proj.mode_idx, 156, 24);
                ui.checkbox("对齐网格", &mut proj.snap_grid);
                let exp_resp = ui.icon_button(
                    IconName::Save,
                    "导出源码",
                    ButtonVariant::Primary,
                    Style::new().w(104).h(24).rounded(1),
                );
                proj.export_btn_rect = exp_resp.rect;
                if exp_resp.clicked() {
                    exported = true;
                }
            },
        );
    });

    if proj.profile_idx != old_profile {
        let p = proj.profile();
        proj.load_preset_for_profile(p);
    }

    // 2. Left Component Toolbox (`x = 8..182, y = 44..572`)
    let mut spawn_req: Option<WidgetKind> = None;
    ui.at(IRect::new(8, 44, 174, 528), |ui| {
        ui.card(Style::column().w(174).h(528).p(8).gap(4), |ui| {
            ui.heading("组件库 (点击添加)");
            let palette = [
                (IconName::Type, WidgetKind::Label),
                (IconName::Mouse, WidgetKind::Button),
                (IconName::Power, WidgetKind::Switch),
                (IconName::SquareCheck, WidgetKind::Checkbox),
                (IconName::DownloadLine, WidgetKind::Progress),
                (IconName::Settings, WidgetKind::Slider),
                (IconName::Compass, WidgetKind::Gauge),
                (IconName::SplitView, WidgetKind::Segmented),
                (IconName::Tag, WidgetKind::Badge),
                (IconName::Cpu, WidgetKind::Icon),
                (IconName::SplitView, WidgetKind::Row),
                (IconName::Layers, WidgetKind::Col),
                (IconName::Layers, WidgetKind::Card),
            ];
            for (ic, kind) in palette {
                if ui
                    .icon_button(
                        ic,
                        kind.cn_name(),
                        ButtonVariant::Secondary,
                        Style::new().w(156).h(23).rounded(1),
                    )
                    .clicked()
                {
                    spawn_req = Some(kind);
                }
            }
            ui.divider();
            ui.muted("选中框可加内组件");
            ui.muted("拖动右下角锚点调大小");
        });
    });
    if let Some(k) = spawn_req {
        proj.spawn_widget(k);
    }

    // 3. Center WYSIWYG Device Stage (`x = 190..714, y = 44..572`)
    let (stage_panel, dev_view, zoom) = stage_device_origin(proj.profile());
    ui.at(stage_panel, |ui| {
        ui.card(
            Style::column()
                .w(stage_panel.width())
                .h(stage_panel.height())
                .p(8)
                .gap(4),
            |ui| {
                ui.row(Style::row().gap(8).h(20), |ui| {
                    ui.heading("画布预览区");
                    ui.badge(
                        if proj.mode_idx == 0 {
                            "编辑模式"
                        } else {
                            "动画预览"
                        },
                        if proj.mode_idx == 0 {
                            Tone::Info
                        } else {
                            Tone::Success
                        },
                    );
                    let mut cnt = FixedText::<24>::new();
                    cnt.push_str("组件:");
                    cnt.push_u32(node_count_recursive(&proj.nodes) as u32);
                    cnt.push_str(" 零堆内存");
                    ui.muted(cnt.as_str());
                });
            },
        );
    });

    // Blit zoomed device framebuffer + hardware bezel + selection handles onto `ui.canvas_mut()`
    {
        let c = ui.canvas_mut();
        let bezel = IRect::new(
            dev_view.x0 - 4,
            dev_view.y0 - 4,
            dev_view.width() + 8,
            dev_view.height() + 8,
        );
        c.fill_rect(bezel, Color::from_hex(0x0B0E14));
        c.stroke_rect(bezel, 2, Color::from_hex(0x475569));

        let (dw, dh, ref px_buf) = *dev_img;
        for py in 0..dh {
            for px in 0..dw {
                let col = px_buf[(py * dw + px) as usize];
                if zoom == 1 {
                    c.set_pixel(dev_view.x0 + px, dev_view.y0 + py, col);
                } else {
                    // Leave subtle 1px dark OLED pixel-matrix gap at 3x zoom when pixel is off
                    c.fill_rect(
                        IRect::new(
                            dev_view.x0 + px * zoom,
                            dev_view.y0 + py * zoom,
                            zoom,
                            zoom,
                        ),
                        col,
                    );
                }
            }
        }

        // In Edit Mode, draw snap grid alignment lines & selected widget gizmo handles!
        if proj.mode_idx == 0
            && let Some(sel_id) = proj.selected_id
            && let Some(node) = find_node(&proj.nodes, sel_id)
        {
            let r = node.last_rect;
            let gx0 = dev_view.x0 + r.x0 * zoom;
            let gy0 = dev_view.y0 + r.y0 * zoom;
            let gw = r.width() * zoom;
            let gh = r.height() * zoom;
            let gizmo = IRect::new(gx0, gy0, gw, gh);

            if proj.drag.is_some() {
                // Alignment ruler crosshairs across device viewport
                c.draw_hline(dev_view.x0, gy0, dev_view.width(), Color::from_hex(0x38BDF8));
                c.draw_vline(gx0, dev_view.y0, dev_view.height(), Color::from_hex(0x38BDF8));
            }

            let hi = Color::from_hex(0xF59E0B);
            c.stroke_rect(gizmo, 1, hi);
            // 4 corner handles + prominent bottom-right resize handle
            for (hx, hy) in [
                (gizmo.x0 - 2, gizmo.y0 - 2),
                (gizmo.x1 - 3, gizmo.y0 - 2),
                (gizmo.x0 - 2, gizmo.y1 - 3),
            ] {
                c.fill_rect(IRect::new(hx, hy, 5, 5), hi);
            }
            c.fill_rect(IRect::new(gizmo.x1 - 4, gizmo.y1 - 4, 7, 7), Color::from_hex(0x22C55E));

            // Coordinate HUD pill above selected widget
            let mut hud = FixedText::<32>::new();
            hud.push_str("X:");
            hud.push_i32(r.x0);
            hud.push_str(" Y:");
            hud.push_i32(r.y0);
            hud.push_str(" ");
            hud.push_i32(r.width());
            hud.push_str("x");
            hud.push_i32(r.height());
            let tag_y = (gizmo.y0 - 14).max(stage_panel.y0 + 30);
            let tag_rect = IRect::new(gizmo.x0, tag_y, 96, 12);
            c.fill_rect(tag_rect, Color::from_hex(0x0F172A));
            c.stroke_rect(tag_rect, 1, hi);
            draw_text_line(&FONT_5X7, c, tag_rect.x0 + 3, tag_rect.y0 + 2, hud.as_str(), hi, None);
        }
    }

    // 4. Right Property Inspector & Live Code Preview (`x = 722..952, y = 44..572`)
    let (dev_w, dev_h) = proj.profile().resolution();
    let mut delete_selected = false;
    let mut move_up = false;
    let mut move_down = false;
    let sel_is_top = proj
        .selected_id
        .is_some_and(|id| is_top_level_node(&proj.nodes, id));

    ui.at(IRect::new(722, 44, 230, 528), |ui| {
        ui.card(Style::column().w(230).h(528).p(8).gap(5), |ui| {
            ui.heading("属性面板 & 代码预览");
            ui.row(Style::row().gap(4).h(20), |ui| {
                ui.label("中文字号:");
                ui.segmented(&["12px", "15px", "20px"], &mut proj.default_cjk_idx, 134, 20);
            });
            if let Some(sel_id) = proj.selected_id
                && let Some(node) = find_node_mut(&mut proj.nodes, sel_id)
            {
                ui.row(Style::row().gap(6).h(20), |ui| {
                    ui.badge(node.kind.cn_name(), Tone::Info);
                    let mut id_txt = FixedText::<16>::new();
                    id_txt.push_str("#");
                    id_txt.push_u32(node.id);
                    if !sel_is_top {
                        id_txt.push_str(" (内嵌)");
                    }
                    ui.muted(id_txt.as_str());
                });

                if sel_is_top {
                    ui.row(Style::row().gap(6).h(20), |ui| {
                        ui.label("坐标 X:");
                        ui.set_font(&FONT_5X7);
                        ui.number_input(&mut node.x, 0..=(dev_w - 8).max(0), 2);
                        ui.set_font(&FONT_CJK_15_4BPP);
                    });
                    ui.row(Style::row().gap(6).h(20), |ui| {
                        ui.label("坐标 Y:");
                        ui.set_font(&FONT_5X7);
                        ui.number_input(&mut node.y, 0..=(dev_h - 6).max(0), 2);
                        ui.set_font(&FONT_CJK_15_4BPP);
                    });
                }
                ui.row(Style::row().gap(6).h(20), |ui| {
                    ui.label("宽度 W:");
                    ui.set_font(&FONT_5X7);
                    ui.number_input(&mut node.w, 8..=dev_w, 4);
                    ui.set_font(&FONT_CJK_15_4BPP);
                });
                ui.row(Style::row().gap(6).h(20), |ui| {
                    ui.label("高度 H:");
                    ui.set_font(&FONT_5X7);
                    ui.number_input(&mut node.h, 6..=dev_h, 2);
                    ui.set_font(&FONT_CJK_15_4BPP);
                });

                if node.kind.is_container() {
                    ui.row(Style::row().gap(6).h(20), |ui| {
                        ui.label("Pad:");
                        ui.set_font(&FONT_5X7);
                        ui.number_input(&mut node.pad, 0..=24, 1);
                        ui.set_font(&FONT_CJK_15_4BPP);
                    });
                    ui.row(Style::row().gap(6).h(20), |ui| {
                        ui.label("Gap:");
                        ui.set_font(&FONT_5X7);
                        ui.number_input(&mut node.gap, 0..=24, 1);
                        ui.set_font(&FONT_CJK_15_4BPP);
                    });
                } else {
                    ui.select("文本", TEXT_PRESETS, &mut node.text_idx, 212);

                    let mut font_idx = match node.font_choice {
                        FontChoice::Cjk12_1Bpp => 0,
                        FontChoice::Cjk15_4Bpp => 1,
                        FontChoice::Cjk20_4Bpp => 2,
                        FontChoice::Ascii5x7 => 3,
                    };
                    if ui
                        .select(
                            "字号",
                            &["12px中文", "15px抗锯齿", "20px大标题", "5x7英文"],
                            &mut font_idx,
                            212,
                        )
                        .changed()
                    {
                        node.font_choice = match font_idx {
                            0 => FontChoice::Cjk12_1Bpp,
                            1 => FontChoice::Cjk15_4Bpp,
                            2 => FontChoice::Cjk20_4Bpp,
                            _ => FontChoice::Ascii5x7,
                        };
                    }

                    ui.row(Style::row().gap(6).h(18), |ui| {
                        ui.label("数值:");
                        ui.slider(156, &mut node.int_val, 0..=100);
                    });

                    let mut anim_idx = node.anim_preset.to_index();
                    if ui
                        .select(
                            "动画",
                            &["无动画", "缓出 EaseOut", "缓入缓出", "弹性 Spring", "丝滑 Reveal", "线性 Linear"],
                            &mut anim_idx,
                            212,
                        )
                        .changed()
                    {
                        node.anim_preset = AnimPreset::from_index(anim_idx);
                    }
                    if node.anim_preset != AnimPreset::None {
                        ui.row(Style::row().gap(6).h(20), |ui| {
                            ui.label("动画ms:");
                            ui.set_font(&FONT_5X7);
                            ui.number_input(&mut node.anim_ms, 40..=1000, 20);
                            ui.set_font(&FONT_CJK_15_4BPP);
                        });
                    }
                }

                ui.row(Style::row().gap(4).h(24), |ui| {
                    if ui
                        .button("上移", Style::new().w(62).h(24).rounded(1))
                        .clicked()
                    {
                        move_up = true;
                    }
                    if ui
                        .button("下移", Style::new().w(62).h(24).rounded(1))
                        .clicked()
                    {
                        move_down = true;
                    }
                    if ui
                        .button_variant(
                            "删除",
                            ButtonVariant::Danger,
                            Style::new().w(78).h(24).rounded(1),
                        )
                        .clicked()
                    {
                        delete_selected = true;
                    }
                });

                ui.divider();
                ui.muted("实时 #![no_std] Rust 代码:");
                let mut l1 = FixedText::<44>::new();
                if node.kind.is_container() {
                    let m = match node.kind {
                        WidgetKind::Row => "ui.row(Style::row()",
                        WidgetKind::Col => "ui.col(Style::column()",
                        _ => "ui.card(Style::column()",
                    };
                    l1.push_str(m);
                    l1.push_str(".w(");
                    l1.push_i32(node.w);
                    l1.push_str(").h(");
                    l1.push_i32(node.h);
                    l1.push_str(")");
                } else {
                    l1.push_str("ui.at(IRect::new(");
                    l1.push_i32(node.x);
                    l1.push_str(",");
                    l1.push_i32(node.y);
                    l1.push_str(",");
                    l1.push_i32(node.w);
                    l1.push_str(",");
                    l1.push_i32(node.h);
                    l1.push_str("),");
                }
                ui.with_scoped_font(&FONT_5X7, |ui| {
                    ui.muted(l1.as_str());
                    let mut l2 = FixedText::<44>::new();
                    if node.kind.is_container() {
                        l2.push_str("  .p(");
                        l2.push_i32(node.pad);
                        l2.push_str(").gap(");
                        l2.push_i32(node.gap);
                        l2.push_str("), |ui| ...);");
                    } else if node.uses_motion_export() {
                        l2.push_str("  ui.animate_length(..., Motion::new(");
                        l2.push_i32(node.anim_ms);
                        l2.push_str("ms));");
                    } else {
                        l2.push_str("  ui.set_font(&");
                        l2.push_str(node.font_choice.rust_ident());
                        l2.push_str(");");
                    }
                    ui.muted(l2.as_str());
                });
            } else {
                ui.paragraph("点击画布中的组件进行属性编辑，或从左侧组件库添加新组件。", Some(210));
            }
        });
    });

    if let Some(sel_id) = proj.selected_id {
        if delete_selected {
            delete_node_by_id(&mut proj.nodes, sel_id);
            proj.selected_id = proj.nodes.first().map(|n| n.id);
        } else if move_up {
            move_node_by_id(&mut proj.nodes, sel_id, true);
        } else if move_down {
            move_node_by_id(&mut proj.nodes, sel_id, false);
        }
    }

    ui.toast(
        proj.toast_open,
        Tone::Success,
        "已导出零堆内存 Rust 源码！",
        screen,
    );

    (ui.focusable_count(), exported)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let mut verify_dir: Option<PathBuf> = None;
    let mut export_path = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/generated_ui.rs"
    ));

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--verify-designer" if i + 1 < args.len() => {
                verify_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--export" if i + 1 < args.len() => {
                export_path = PathBuf::from(&args[i + 1]);
                i += 2;
            }
            _ => i += 1,
        }
    }

    if let Some(ref d) = verify_dir {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
        export_path = d.join("generated_ui.rs");
    }

    let mut proj = DesignerProject::new(export_path);
    let mut studio_anim = Animator::<64, 16>::new();
    let mut dev_anim = Animator::<48, 16>::new();
    let mut sim_ms = 0u32;

    let pal = OsPal::new(STUDIO_W, STUDIO_H);
    let mut tracker = InputTracker::new();
    let mut studio_buf = vec![Xrgb8888::BLACK; (STUDIO_W * 32) as usize];
    let mut verify_step = 0u32;

    let cfg = OsWindowConfig {
        title: String::from("波特律动 Mio 可视化拖拽设计器 // #![no_std] Rust Code Generator"),
        window_width: STUDIO_W as u32,
        window_height: STUDIO_H as u32,
        frame_interval: Duration::from_millis(16),
        show_dirty_overlay: false,
    };

    run_window(
        cfg,
        pal,
        |_ch, _pal, _dirty| {},
        |pal, ctx| {
            sim_ms = sim_ms.wrapping_add(50);

            if let Some(ref out_dir) = verify_dir {
                match verify_step {
                    0 => {
                        // Frame 0: initial 128x64 OLED 3x zoomed Chinese dashboard
                    }
                    1 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("designer_1_oled_cjk.png"),
                            1,
                            false,
                        );
                        // Simulate real mouse drag-and-drop on widget #2 (`Switch` at x=2, y=19):
                        let (_, dev_view, zoom) = stage_device_origin(proj.profile());
                        let grab_x = dev_view.x0 + 12 * zoom;
                        let grab_y = dev_view.y0 + 24 * zoom;
                        pal.push_event(PalEvent::PointerMove { x: grab_x, y: grab_y });
                        pal.push_event(PalEvent::PointerDown { x: grab_x, y: grab_y });
                    }
                    2 => {
                        // Drag Switch right & up by (+8, -3) device pixels (snapped to grid!)
                        let (_, dev_view, zoom) = stage_device_origin(proj.profile());
                        let drop_x = dev_view.x0 + 20 * zoom;
                        let drop_y = dev_view.y0 + 21 * zoom;
                        pal.push_event(PalEvent::PointerMove { x: drop_x, y: drop_y });
                    }
                    3 => {
                        let (_, dev_view, zoom) = stage_device_origin(proj.profile());
                        let drop_x = dev_view.x0 + 20 * zoom;
                        let drop_y = dev_view.y0 + 21 * zoom;
                        pal.push_event(PalEvent::PointerUp { x: drop_x, y: drop_y });
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("designer_2_dragged_gizmo.png"),
                            1,
                            false,
                        );
                        // Switch to 284x240 ST7789 Color TFT profile + click `[导出源码]` button!
                        proj.profile_idx = 1;
                        proj.load_preset_for_profile(DeviceProfile::St7789_284x240);
                    }
                    4 => {
                        // Click `[导出源码]` button using its exact measured toolbar rect!
                        let ex = proj.export_btn_rect.x0 + proj.export_btn_rect.width() / 2;
                        let ey = proj.export_btn_rect.y0 + proj.export_btn_rect.height() / 2;
                        pal.push_event(PalEvent::PointerMove { x: ex, y: ey });
                        pal.push_event(PalEvent::PointerDown { x: ex, y: ey });
                        pal.push_event(PalEvent::PointerUp { x: ex, y: ey });
                    }
                    5 => {
                        sim_ms = sim_ms.wrapping_add(220);
                    }
                    6 => {
                        let _ = pal.framebuffer().save_png(
                            Path::new(out_dir).join("designer_3_st7789_cjk_exported.png"),
                            1,
                            false,
                        );
                        ctx.request_exit();
                    }
                    _ => {}
                }
                verify_step += 1;
            }

            let frame = tracker.poll_frame(pal).unwrap();
            if proj.toast_open {
                proj.toast_frames += 1;
                if verify_dir.is_none() && proj.toast_frames > 140 {
                    proj.toast_open = false;
                }
            }

            let now_ms = if verify_dir.is_some() {
                sim_ms
            } else {
                pal.now_ms()
            };

            let dev_input = handle_stage_pointer(&mut proj, frame.ui);
            dev_anim.begin_frame(now_ms);
            let dev_img = render_device_preview(&mut proj, &mut dev_anim, dev_input);

            studio_anim.begin_frame(now_ms);
            let bounds = pal.screen_bounds();
            let mut dmg = DamageList::<2>::with_bounds(bounds);
            dmg.push(bounds);

            let mut focus_cnt = 0usize;
            let mut do_export = false;
            let mut first = true;
            render_strips(&dmg, Theme::DARK.bg, &mut studio_buf, pal.display(), |c| {
                let inp = if first { frame.ui } else { Input::default() };
                first = false;
                let (fc, exp) =
                    draw_studio_frame(c, &mut proj, &mut studio_anim, &dev_img, inp, frame.focus_index);
                focus_cnt = fc;
                do_export |= exp;
            })
            .unwrap();
            tracker.sync_focusable_count(focus_cnt);

            if do_export {
                let code = proj.generate_rust_code();
                if let Err(e) = fs::write(&proj.export_path, &code) {
                    eprintln!("[DESIGNER] Failed to write {}: {e}", proj.export_path.display());
                } else {
                    eprintln!(
                        "[DESIGNER] Exported #![no_std] Rust UI ({} bytes) -> {}",
                        code.len(),
                        proj.export_path.display()
                    );
                    proj.toast_open = true;
                    proj.toast_frames = 0;
                }
            }
        },
    )
}
