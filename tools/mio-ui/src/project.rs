use anyhow::{Context, Result, ensure};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::Path,
};

#[allow(dead_code)]
#[path = "../template"]
mod tpl_dashboard {
    #[path = "dashboard_model.rs"]
    pub mod model;
    #[path = "dashboard_view.rs"]
    pub mod view;
    #[path = "harness.rs"]
    pub mod harness;
}

#[allow(dead_code)]
#[path = "../template"]
mod tpl_blank {
    #[path = "blank_model.rs"]
    pub mod model;
    #[path = "blank_view.rs"]
    pub mod view;
    #[allow(clippy::duplicate_mod)]
    #[path = "harness.rs"]
    pub mod harness;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TemplateKind {
    Dashboard,
    Blank,
}

impl TemplateKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dashboard => "dashboard",
            Self::Blank => "blank",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Dashboard => "控制面板 (dashboard)",
            Self::Blank => "基础页面 (blank)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DisplayProfile {
    Oled,
    Rgb565,
    Desktop,
}

impl DisplayProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Oled => "oled",
            Self::Rgb565 => "rgb565",
            Self::Desktop => "desktop",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Oled => "128 × 64    OLED     Mono1 按键导航",
            Self::Rgb565 => "284 × 240   RGB565   触摸控制面板",
            Self::Desktop => "480 × 320   Desktop  XRGB8888 宽屏预览",
        }
    }

    pub const fn default_font(self) -> &'static str {
        match self {
            Self::Oled => "cjk-12-1bpp",
            Self::Rgb565 | Self::Desktop => "cjk-15-4bpp",
        }
    }

    pub fn buffer_budget(self) -> BufferBudget {
        match self {
            Self::Oled => BufferBudget {
                estimate_kind: "static_buffer_budget",
                tier: "T0_mono_mcu",
                width: 128,
                height: 64,
                pixel_format: "Mono1",
                render_unit: "8_row_vertical_page",
                single_buffer_bytes: 128,
                double_buffer_bytes: None,
                full_frame_payload_bytes: 1024,
                units_per_full_frame: 8,
                note: "仅计静态页缓冲预算，不等同于实测栈/总 RAM 峰值",
            },
            Self::Rgb565 => BufferBudget {
                estimate_kind: "static_buffer_budget",
                tier: "T1_color_mcu",
                width: 284,
                height: 240,
                pixel_format: "RGB565",
                render_unit: "4_row_horizontal_strip",
                single_buffer_bytes: 2272,
                double_buffer_bytes: Some(4544),
                full_frame_payload_bytes: 136_320,
                units_per_full_frame: 60,
                note: "仅计 4 行条带像素缓冲预算，不含栈、字形掩码或 SPI 暂存",
            },
            Self::Desktop => BufferBudget {
                estimate_kind: "static_buffer_budget",
                tier: "T3_desktop_host",
                width: 480,
                height: 320,
                pixel_format: "XRGB8888",
                render_unit: "8_row_horizontal_strip",
                single_buffer_bytes: 15_360,
                double_buffer_bytes: None,
                full_frame_payload_bytes: 614_400,
                units_per_full_frame: 40,
                note: "桌面宿主条带参考预算，非 MCU 内存指标",
            },
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BufferBudget {
    pub estimate_kind: &'static str,
    pub tier: &'static str,
    pub width: u32,
    pub height: u32,
    pub pixel_format: &'static str,
    pub render_unit: &'static str,
    pub single_buffer_bytes: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double_buffer_bytes: Option<u32>,
    pub full_frame_payload_bytes: u32,
    pub units_per_full_frame: u32,
    pub note: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    pub schema_version: u32,
    pub name: String,
    pub template: TemplateKind,
    pub display: DisplayProfile,
    pub font: String,
    pub sources: Vec<String>,
}

impl ProjectConfig {
    pub fn load_from(root: &Path) -> Result<Self> {
        let manifest = root.join("mio-ui.toml");
        let raw = fs::read_to_string(&manifest)
            .with_context(|| format!("未找到 {}（请在 Mio UI 项目根目录运行）", manifest.display()))?;
        let cfg: Self = toml::from_str(&raw).context("mio-ui.toml 格式或字段无效")?;
        ensure!(cfg.schema_version == 1, "不支持的 mio-ui.toml schema_version: {}", cfg.schema_version);
        ensure!(
            matches!(cfg.font.as_str(), "cjk-12-1bpp" | "cjk-15-4bpp" | "cjk-20-4bpp"),
            "不支持的内置字库标识 `{}`（可选 cjk-12-1bpp / cjk-15-4bpp / cjk-20-4bpp）",
            cfg.font
        );
        ensure!(!cfg.sources.is_empty(), "mio-ui.toml 中 `sources` 不能为空");
        Ok(cfg)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaselineFrame {
    pub frame: usize,
    pub step: String,
    pub battery_pct: u8,
    pub connected: bool,
    pub alert_open: bool,
    pub focus_id: String,
    pub saved_brightness: u8,
    pub draft_brightness: u8,
    pub commit_count: u32,
    pub flushes: u32,
    pub bytes: u32,
    pub mismatched_pixels: u32,
    pub pixel_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineSuite {
    pub schema_version: u32,
    pub case: String,
    pub display: DisplayProfile,
    pub frames: Vec<BaselineFrame>,
}

pub fn validate_project_dir(dir: &Path) -> Result<String> {
    let name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .context("需要有效的项目目录名称")?;
    ensure!(
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "项目目录名 `{name}` 需以英文字母开头，且仅包含 ASCII 字母、数字、`-` 或 `_`"
    );
    ensure!(
        !dir.exists(),
        "目标路径 {} 已存在（已有文件未修改）",
        dir.display()
    );
    if let Some(parent) = dir.parent()
        && !parent.as_os_str().is_empty()
    {
        ensure!(parent.is_dir(), "父目录 {} 不存在", parent.display());
    }
    Ok(name.to_owned())
}

fn generate_baseline(template: TemplateKind, display: DisplayProfile) -> Result<BaselineSuite> {
    let case = template.as_str();
    let frames = match template {
        TemplateKind::Dashboard => {
            let raw = tpl_dashboard::harness::run_replay(display.as_str(), case)
                .map_err(|e| anyhow::anyhow!(e))?;
            raw.into_iter()
                .map(|f| BaselineFrame {
                    frame: f.frame,
                    step: f.step.to_owned(),
                    battery_pct: f.battery_pct,
                    connected: f.connected,
                    alert_open: f.alert_open,
                    focus_id: f.focus_id.to_owned(),
                    saved_brightness: f.saved_brightness,
                    draft_brightness: f.draft_brightness,
                    commit_count: f.commit_count,
                    flushes: f.flushes,
                    bytes: f.bytes,
                    mismatched_pixels: f.mismatched_pixels,
                    pixel_hash: format!("{:016x}", f.pixel_hash),
                })
                .collect()
        }
        TemplateKind::Blank => {
            let raw = tpl_blank::harness::run_replay(display.as_str(), case)
                .map_err(|e| anyhow::anyhow!(e))?;
            raw.into_iter()
                .map(|f| BaselineFrame {
                    frame: f.frame,
                    step: f.step.to_owned(),
                    battery_pct: f.battery_pct,
                    connected: f.connected,
                    alert_open: f.alert_open,
                    focus_id: f.focus_id.to_owned(),
                    saved_brightness: f.saved_brightness,
                    draft_brightness: f.draft_brightness,
                    commit_count: f.commit_count,
                    flushes: f.flushes,
                    bytes: f.bytes,
                    mismatched_pixels: f.mismatched_pixels,
                    pixel_hash: format!("{:016x}", f.pixel_hash),
                })
                .collect()
        }
    };
    Ok(BaselineSuite {
        schema_version: 1,
        case: case.to_owned(),
        display,
        frames,
    })
}

const RUNTIME_CARGO_TOML: &str = r#"[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.package]
version = "0.3.0"
edition = "2024"
rust-version = "1.89"
license = "Apache-2.0"
repository = "https://github.com/Ravomi/Mio"
homepage = "https://cpui.io"
authors = ["Chenyme", "DEEIX AI"]

[workspace.dependencies]
cpui-icons = { path = "crates/cpui-icons", version = "0.3.0", default-features = false }
libm = "0.2"
embedded-hal = "1.0"
defmt = "1"
softbuffer = { version = "0.4", default-features = false, features = ["x11", "x11-dlopen", "wayland", "wayland-dlopen"] }

[workspace.lints.rust]
unsafe_code = "deny"
"#;

pub fn scaffold_project(dir: &Path, template: TemplateKind, display: DisplayProfile) -> Result<()> {
    let name = validate_project_dir(dir)?;
    fs::create_dir(dir)
        .with_context(|| format!("无法创建项目目录 {}；目标路径必须不存在", dir.display()))?;
    write_project_files(dir, &name, template, display).with_context(|| {
        format!(
            "写入 UI 工程中断，残留路径：{}（未自动删除任何目录，请检查后处理）",
            dir.display()
        )
    })
}

fn write_project_files(
    dir: &Path,
    name: &str,
    template: TemplateKind,
    display: DisplayProfile,
) -> Result<()> {
    fs::create_dir(dir.join("src"))?;
    fs::create_dir(dir.join("tests"))?;

    let runtime: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/runtime.rs"));
    for &(rel_path, content) in runtime {
        let dest = dir.join(rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(dest, content)?;
    }

    let cfg = ProjectConfig {
        schema_version: 1,
        name: name.to_owned(),
        template,
        display,
        font: display.default_font().to_owned(),
        sources: vec!["src/model.rs".into(), "src/view.rs".into()],
    };

    let cargo_toml = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2024"

[workspace]
exclude = ["runtime"]

[features]
default = []
desktop-window = ["mio-embedded/os"]

[dependencies]
mio-embedded = {{ path = "runtime/crates/mio-embedded", default-features = false, features = ["std"] }}
"#
    );

    let (model_src, view_src) = match template {
        TemplateKind::Dashboard => (
            include_str!("../template/dashboard_model.rs"),
            include_str!("../template/dashboard_view.rs"),
        ),
        TemplateKind::Blank => (
            include_str!("../template/blank_model.rs"),
            include_str!("../template/blank_view.rs"),
        ),
    };

    let main_src = include_str!("../template/main.rs")
        .replace("@display@", display.as_str())
        .replace("@template@", template.as_str());
    let harness_src = include_str!("../template/harness.rs");
    let baseline = generate_baseline(template, display)?;

    for (rel, body) in [
        ("mio-ui.toml", toml::to_string_pretty(&cfg)?),
        ("Cargo.toml", cargo_toml),
        ("runtime/Cargo.toml", RUNTIME_CARGO_TOML.to_owned()),
        ("src/model.rs", model_src.to_owned()),
        ("src/view.rs", view_src.to_owned()),
        ("src/harness.rs", harness_src.to_owned()),
        ("src/main.rs", main_src),
        ("tests/baseline.toml", toml::to_string_pretty(&baseline)?),
        (".gitignore", "target/\n".into()),
    ] {
        fs::File::create_new(dir.join(rel))?.write_all(body.as_bytes())?;
    }

    Ok(())
}
