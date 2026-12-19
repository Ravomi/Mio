//! `#![no_std]` structured, serializable declarative UI & responsive cross-screen layout layer.
//!
//! Designed for both AI-generated / partial-replacement workflows and zero-allocation MCU firmware:
//! - Strong-typed [`UiSpec`] tree stored in fixed-capacity stack arrays (`MAX_UI_NODES`).
//! - Line-oriented, human- and AI-friendly DSL (`parse_dsl` / `write_dsl`) with round-trip fidelity.
//! - Responsive cross-screen adaptation via [`ScreenTier`], [`ResponsiveTokens`], [`SizeConstraint`],
//!   [`LayoutAxis::Responsive`], and [`VisibilityMask`] (covering `128×64` OLED, `284×240` TFT, and
//!   `480×320+` desktop panels without hardcoded pixel coordinates).

use core::fmt::{self, Write};

use crate::IRect;
use crate::pixel::Color;
use crate::surface::Canvas;
use crate::text::FixedText;
use crate::ui::{Axis, ButtonVariant, Style, Theme, Tone, Ui};

/// Maximum number of nodes in a single `#![no_std]` [`UiSpec`] tree.
pub const MAX_UI_NODES: usize = 24;

/// Current declarative DSL schema version.
pub const UI_SPEC_VERSION: u16 = 1;

/// Screen size classification for responsive cross-screen adaptation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ScreenTier {
    /// Ultra-compact panels (`width <= 160`, e.g., `128×64` OLED).
    Compact,
    /// Medium embedded TFTs (`161 <= width <= 320`, e.g., `284×240` ST7789).
    #[default]
    Medium,
    /// Large embedded or desktop panels (`width > 320`, e.g., `480×320+`).
    Large,
}

impl ScreenTier {
    /// Classifies a target screen rectangle into a [`ScreenTier`].
    #[inline]
    pub const fn from_rect(screen: IRect) -> Self {
        let w = screen.width();
        if w <= 160 {
            Self::Compact
        } else if w <= 320 {
            Self::Medium
        } else {
            Self::Large
        }
    }

    /// Bitmask bit corresponding to this tier.
    #[inline]
    pub const fn bit(self) -> u8 {
        match self {
            Self::Compact => VisibilityMask::COMPACT_BIT,
            Self::Medium => VisibilityMask::MEDIUM_BIT,
            Self::Large => VisibilityMask::LARGE_BIT,
        }
    }
}

/// Bitmask controlling on which [`ScreenTier`]s a node is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct VisibilityMask(pub u8);

impl VisibilityMask {
    pub const COMPACT_BIT: u8 = 0b001;
    pub const MEDIUM_BIT: u8 = 0b010;
    pub const LARGE_BIT: u8 = 0b100;

    pub const ALL: Self = Self(Self::COMPACT_BIT | Self::MEDIUM_BIT | Self::LARGE_BIT);
    pub const COMPACT_ONLY: Self = Self(Self::COMPACT_BIT);
    pub const MEDIUM_AND_UP: Self = Self(Self::MEDIUM_BIT | Self::LARGE_BIT);
    pub const COMPACT_AND_MEDIUM: Self = Self(Self::COMPACT_BIT | Self::MEDIUM_BIT);

    /// Returns `true` if the node should be rendered on `tier`.
    #[inline]
    pub const fn matches(self, tier: ScreenTier) -> bool {
        (self.0 & tier.bit()) != 0
    }

    /// Canonical DSL token representation.
    pub const fn as_str(self) -> &'static str {
        match self.0 & 0b111 {
            0b111 => "all",
            0b001 => "compact",
            0b010 => "medium",
            0b100 => "large",
            0b110 => "medium_up",
            0b011 => "compact_medium",
            _ => "all",
        }
    }

    /// Parses a visibility token.
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "all" => Some(Self::ALL),
            "compact" => Some(Self::COMPACT_ONLY),
            "medium" => Some(Self(Self::MEDIUM_BIT)),
            "large" => Some(Self(Self::LARGE_BIT)),
            "medium_up" => Some(Self::MEDIUM_AND_UP),
            "compact_medium" => Some(Self::COMPACT_AND_MEDIUM),
            _ => None,
        }
    }
}

impl Default for VisibilityMask {
    fn default() -> Self {
        Self::ALL
    }
}

/// Design tokens derived from the target screen dimensions (no hardcoded pixel coordinates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResponsiveTokens {
    pub tier: ScreenTier,
    pub pad: i32,
    pub gap: i32,
    pub bar_height: i32,
    pub button_height: i32,
    pub button_width: i32,
    pub max_content_width: i32,
}

impl ResponsiveTokens {
    /// Derives responsive spacing and sizing tokens from `screen`.
    pub const fn for_screen(screen: IRect) -> Self {
        let tier = ScreenTier::from_rect(screen);
        let w = screen.width();
        let h = screen.height();
        match tier {
            ScreenTier::Compact => {
                let pad = if w <= 128 { 3 } else { 4 };
                Self {
                    tier,
                    pad,
                    gap: 3,
                    bar_height: if h <= 64 { 10 } else { 14 },
                    button_height: 13,
                    button_width: (w - pad * 2 - 4) / 2,
                    max_content_width: w - pad * 2,
                }
            }
            ScreenTier::Medium => {
                let pad = 10;
                let max_w = w - pad * 2;
                Self {
                    tier,
                    pad,
                    gap: 6,
                    bar_height: 22,
                    button_height: 22,
                    button_width: (max_w - 12) / 3,
                    max_content_width: max_w,
                }
            }
            ScreenTier::Large => {
                let pad = 14;
                let max_w = if w - pad * 2 > 420 { 420 } else { w - pad * 2 };
                Self {
                    tier,
                    pad,
                    gap: 8,
                    bar_height: 28,
                    button_height: 26,
                    button_width: 96,
                    max_content_width: max_w,
                }
            }
        }
    }
}

/// Theme preset token for declarative UI specs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ThemeToken {
    #[default]
    Dark,
    Mono,
    MonoLight,
    /// Adapts automatically: [`Theme::MONO`] on [`ScreenTier::Compact`], [`Theme::DARK`] otherwise.
    Auto,
}

impl ThemeToken {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Mono => "mono",
            Self::MonoLight => "mono_light",
            Self::Auto => "auto",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "dark" => Some(Self::Dark),
            "mono" => Some(Self::Mono),
            "mono_light" => Some(Self::MonoLight),
            "auto" => Some(Self::Auto),
            _ => None,
        }
    }

    /// Resolves into a concrete [`Theme`] for `tier` with optional color overrides.
    pub const fn resolve(
        self,
        tier: ScreenTier,
        accent_override: Option<Color>,
        bar_fg_override: Option<Color>,
    ) -> Theme {
        let mut theme = match self {
            Self::Dark => Theme::DARK,
            Self::Mono => Theme::MONO,
            Self::MonoLight => Theme::MONO_LIGHT,
            Self::Auto => match tier {
                ScreenTier::Compact => Theme::MONO,
                ScreenTier::Medium | ScreenTier::Large => Theme::DARK,
            },
        };
        if !theme.is_mono() {
            if let Some(accent) = accent_override {
                theme.accent = accent;
            }
            if let Some(bar_fg) = bar_fg_override {
                theme.bar_fg = bar_fg;
            }
        }
        theme
    }
}

/// Responsive layout axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum LayoutAxis {
    #[default]
    Col,
    Row,
    /// Stacks vertically (`Col`) on [`ScreenTier::Compact`] and horizontally (`Row`) on larger screens.
    Responsive,
}

impl LayoutAxis {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Col => "col",
            Self::Row => "row",
            Self::Responsive => "responsive",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "col" => Some(Self::Col),
            "row" => Some(Self::Row),
            "responsive" => Some(Self::Responsive),
            _ => None,
        }
    }

    #[inline]
    pub const fn resolve(self, tier: ScreenTier) -> Axis {
        match self {
            Self::Col => Axis::Col,
            Self::Row => Axis::Row,
            Self::Responsive => match tier {
                ScreenTier::Compact => Axis::Col,
                ScreenTier::Medium | ScreenTier::Large => Axis::Row,
            },
        }
    }
}

/// Size constraint resolved against available parent width/height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum SizeConstraint {
    #[default]
    Auto,
    Fill,
    Fixed(i32),
    Percent(u8),
    Clamp { min: i32, max: i32 },
}

impl SizeConstraint {
    /// Resolves the constraint against `available` pixels, returning `None` for `Auto`.
    pub const fn resolve(self, available: i32) -> Option<i32> {
        let avail = if available < 0 { 0 } else { available };
        match self {
            Self::Auto => None,
            Self::Fill => Some(avail),
            Self::Fixed(px) => Some(if px > avail { avail } else { px }),
            Self::Percent(pct) => {
                let p = if pct > 100 { 100 } else { pct as i32 };
                Some((avail * p) / 100)
            }
            Self::Clamp { min, max } => {
                let clamped = if avail < min {
                    min
                } else if avail > max {
                    max
                } else {
                    avail
                };
                Some(if clamped > avail { avail } else { clamped })
            }
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s == "auto" {
            return Some(Self::Auto);
        }
        if s == "fill" {
            return Some(Self::Fill);
        }
        if let Some(pct) = s.strip_suffix('%') {
            return pct.trim().parse::<u8>().ok().map(Self::Percent);
        }
        if let Some(rest) = s.strip_prefix("clamp(").and_then(|v| v.strip_suffix(')')) {
            let (a, b) = rest.split_once(',')?;
            let min = a.trim().parse::<i32>().ok()?;
            let max = b.trim().parse::<i32>().ok()?;
            return Some(Self::Clamp { min, max });
        }
        s.parse::<i32>().ok().map(Self::Fixed)
    }
}

/// Container layout properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutConstraint {
    pub axis: LayoutAxis,
    pub width: SizeConstraint,
    pub height: SizeConstraint,
    pub pad: Option<i32>,
    pub gap: Option<i32>,
    pub bordered: bool,
}

/// Strong-typed widget or container payload for a [`UiNode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    Container {
        layout: LayoutConstraint,
    },
    Heading {
        text: FixedText<48>,
    },
    Label {
        text: FixedText<48>,
    },
    Badge {
        text: FixedText<24>,
        tone: Tone,
    },
    ProgressBar {
        percent: u8,
        framed: bool,
    },
    Button {
        label: FixedText<24>,
        variant: ButtonVariant,
    },
    Toggle {
        label: FixedText<24>,
        checked: bool,
    },
    Divider,
    Spacer {
        size: i32,
    },
    Alert {
        tone: Tone,
        title: FixedText<32>,
        message: FixedText<48>,
    },
}

impl Default for NodeKind {
    fn default() -> Self {
        Self::Container {
            layout: LayoutConstraint::default(),
        }
    }
}

impl NodeKind {
    pub const fn kind_str(&self) -> &'static str {
        match self {
            Self::Container { .. } => "container",
            Self::Heading { .. } => "heading",
            Self::Label { .. } => "label",
            Self::Badge { .. } => "badge",
            Self::ProgressBar { .. } => "progress",
            Self::Button { .. } => "button",
            Self::Toggle { .. } => "toggle",
            Self::Divider => "divider",
            Self::Spacer { .. } => "spacer",
            Self::Alert { .. } => "alert",
        }
    }

    #[inline]
    pub const fn is_container(&self) -> bool {
        matches!(self, Self::Container { .. })
    }
}

/// Single node in a declarative [`UiSpec`] tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UiNode {
    pub id: FixedText<24>,
    pub parent: Option<u8>,
    pub visibility: VisibilityMask,
    pub kind: NodeKind,
}

impl UiNode {
    /// Creates a new node with an explicit string `id`.
    pub fn new(id: &str, parent: Option<u8>, kind: NodeKind) -> Self {
        let mut node_id = FixedText::new();
        node_id.push_str(id);
        Self {
            id: node_id,
            parent,
            visibility: VisibilityMask::ALL,
            kind,
        }
    }

    /// Sets the [`VisibilityMask`] on this node.
    #[inline]
    pub const fn with_visibility(mut self, visibility: VisibilityMask) -> Self {
        self.visibility = visibility;
        self
    }
}

/// Detailed parse error reason for [`SpecError::Parse`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum ParseErrorKind {
    MissingEquals,
    InvalidSectionHeader,
    KeyOutsideSection,
    UnknownKey,
    InvalidValue,
    MissingNodeKind,
    UnknownParent,
}

/// Validation, serialization, or mutation error for [`UiSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum SpecError {
    EmptySpec,
    TooManyNodes,
    UnsupportedVersion(u16),
    InvalidRoot,
    InvalidParent(usize),
    NonContainerParent(usize),
    DuplicateId,
    InvalidPercent(u8),
    InvalidClamp,
    InvalidSpacer,
    NotFound,
    BufferTooSmall,
    Parse { line: usize, kind: ParseErrorKind },
}

/// Summary of a declarative [`UiSpec::render`] pass for cross-screen verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RenderSummary {
    pub tier: ScreenTier,
    pub rendered_nodes: usize,
    pub skipped_nodes: usize,
    pub content_bounds: IRect,
    pub overflowed: bool,
}

/// Fixed-capacity, `#![no_std]` serializable declarative UI specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UiSpec {
    pub version: u16,
    pub title: FixedText<48>,
    pub theme: ThemeToken,
    pub accent_override: Option<Color>,
    pub bar_fg_override: Option<Color>,
    nodes: [UiNode; MAX_UI_NODES],
    len: usize,
}

impl Default for UiSpec {
    fn default() -> Self {
        Self::new("Mio")
    }
}

impl UiSpec {
    /// Creates an empty [`UiSpec`] with schema [`UI_SPEC_VERSION`].
    pub fn new(title: &str) -> Self {
        let mut t = FixedText::new();
        t.push_str(title);
        Self {
            version: UI_SPEC_VERSION,
            title: t,
            theme: ThemeToken::Auto,
            accent_override: None,
            bar_fg_override: None,
            nodes: [UiNode::default(); MAX_UI_NODES],
            len: 0,
        }
    }

    /// Number of nodes currently in the spec.
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if no nodes have been added.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Slice of active nodes in tree order.
    #[inline]
    pub fn nodes(&self) -> &[UiNode] {
        &self.nodes[..self.len]
    }

    /// Appends a [`UiNode`], returning its index.
    pub fn push_node(&mut self, node: UiNode) -> Result<u8, SpecError> {
        if self.len >= MAX_UI_NODES {
            return Err(SpecError::TooManyNodes);
        }
        let idx = self.len;
        self.nodes[idx] = node;
        self.len += 1;
        Ok(idx as u8)
    }

    /// Finds a node index by its `id`.
    pub fn find_index(&self, id: &str) -> Option<usize> {
        if id.is_empty() {
            return None;
        }
        self.nodes[..self.len]
            .iter()
            .position(|n| n.id.as_str() == id)
    }

    /// Returns a reference to a node by `id`.
    pub fn get_node(&self, id: &str) -> Option<&UiNode> {
        self.find_index(id).map(|i| &self.nodes[i])
    }

    /// AI-friendly partial replacement: replaces the payload & visibility of the node with `id`
    /// while preserving its tree position (`parent` link).
    pub fn replace_node(
        &mut self,
        id: &str,
        kind: NodeKind,
        visibility: Option<VisibilityMask>,
    ) -> Result<(), SpecError> {
        let idx = self.find_index(id).ok_or(SpecError::NotFound)?;
        let old_kind = self.nodes[idx].kind;
        if old_kind.is_container() && !kind.is_container() {
            let has_children = self.nodes[..self.len]
                .iter()
                .any(|n| n.parent == Some(idx as u8));
            if has_children {
                return Err(SpecError::NonContainerParent(idx));
            }
        }
        self.nodes[idx].kind = kind;
        if let Some(vis) = visibility {
            self.nodes[idx].visibility = vis;
        }
        self.validate()
    }

    /// Validates structural invariants, parent references, ID uniqueness, and value ranges.
    pub fn validate(&self) -> Result<(), SpecError> {
        if self.version != UI_SPEC_VERSION {
            return Err(SpecError::UnsupportedVersion(self.version));
        }
        if self.len == 0 {
            return Err(SpecError::EmptySpec);
        }
        if self.nodes[0].parent.is_some() || !self.nodes[0].kind.is_container() {
            return Err(SpecError::InvalidRoot);
        }

        for i in 0..self.len {
            let node = &self.nodes[i];
            if i > 0 {
                let Some(p) = node.parent else {
                    return Err(SpecError::InvalidParent(i));
                };
                let p_idx = p as usize;
                if p_idx >= i {
                    return Err(SpecError::InvalidParent(i));
                }
                if !self.nodes[p_idx].kind.is_container() {
                    return Err(SpecError::NonContainerParent(p_idx));
                }
            }

            if !node.id.is_empty()
                && self.nodes[(i + 1)..self.len]
                    .iter()
                    .any(|other| other.id.as_str() == node.id.as_str())
            {
                return Err(SpecError::DuplicateId);
            }

            match node.kind {
                NodeKind::Container { layout } => {
                    for constraint in [layout.width, layout.height] {
                        match constraint {
                            SizeConstraint::Percent(p) if p > 100 => {
                                return Err(SpecError::InvalidPercent(p));
                            }
                            SizeConstraint::Clamp { min, max } if min < 0 || min > max => {
                                return Err(SpecError::InvalidClamp);
                            }
                            _ => {}
                        }
                    }
                }
                NodeKind::ProgressBar { percent, .. } if percent > 100 => {
                    return Err(SpecError::InvalidPercent(percent));
                }
                NodeKind::Spacer { size } if size < 0 => {
                    return Err(SpecError::InvalidSpacer);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Parses a structured declarative UI DSL string and validates the resulting [`UiSpec`].
    pub fn parse_dsl(input: &str) -> Result<Self, SpecError> {
        let mut spec = Self::new("");
        let mut cur_idx: Option<usize> = None;
        let mut cur_has_kind = false;

        for (line_idx, raw) in input.lines().enumerate() {
            let line_no = line_idx + 1;
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            if line.starts_with('[') {
                if cur_idx.is_some() && !cur_has_kind {
                    return Err(SpecError::Parse {
                        line: line_no,
                        kind: ParseErrorKind::MissingNodeKind,
                    });
                }
                let inner = line
                    .strip_prefix('[')
                    .and_then(|s| s.strip_suffix(']'))
                    .ok_or(SpecError::Parse {
                        line: line_no,
                        kind: ParseErrorKind::InvalidSectionHeader,
                    })?
                    .trim();
                let id_str = inner.strip_prefix("node ").ok_or(SpecError::Parse {
                    line: line_no,
                    kind: ParseErrorKind::InvalidSectionHeader,
                })?;
                let id_trimmed = id_str.trim();
                if id_trimmed.is_empty() {
                    return Err(SpecError::Parse {
                        line: line_no,
                        kind: ParseErrorKind::InvalidSectionHeader,
                    });
                }
                let parent = if spec.len == 0 { None } else { Some(0) };
                let idx = spec.push_node(UiNode::new(id_trimmed, parent, NodeKind::default()))?
                    as usize;
                cur_idx = Some(idx);
                cur_has_kind = false;
                continue;
            }

            let (k, v) = line.split_once('=').ok_or(SpecError::Parse {
                line: line_no,
                kind: ParseErrorKind::MissingEquals,
            })?;
            let key = k.trim();
            let val = v.trim();

            if let Some(idx) = cur_idx {
                match key {
                    "parent" => {
                        if idx == 0 && val != "none" {
                            return Err(SpecError::InvalidRoot);
                        }
                        if val == "none" {
                            spec.nodes[idx].parent = None;
                        } else {
                            let p = spec.nodes[..idx]
                                .iter()
                                .position(|n| n.id.as_str() == val)
                                .ok_or(SpecError::Parse {
                                    line: line_no,
                                    kind: ParseErrorKind::UnknownParent,
                                })?;
                            spec.nodes[idx].parent = Some(p as u8);
                        }
                    }
                    "visibility" => {
                        let vis = VisibilityMask::parse(val).ok_or(SpecError::Parse {
                            line: line_no,
                            kind: ParseErrorKind::InvalidValue,
                        })?;
                        spec.nodes[idx].visibility = vis;
                    }
                    "kind" => {
                        cur_has_kind = true;
                        spec.nodes[idx].kind = match val {
                            "container" => NodeKind::Container {
                                layout: LayoutConstraint::default(),
                            },
                            "heading" => NodeKind::Heading {
                                text: FixedText::new(),
                            },
                            "label" => NodeKind::Label {
                                text: FixedText::new(),
                            },
                            "badge" => NodeKind::Badge {
                                text: FixedText::new(),
                                tone: Tone::Neutral,
                            },
                            "progress" => NodeKind::ProgressBar {
                                percent: 0,
                                framed: false,
                            },
                            "button" => NodeKind::Button {
                                label: FixedText::new(),
                                variant: ButtonVariant::Secondary,
                            },
                            "toggle" => NodeKind::Toggle {
                                label: FixedText::new(),
                                checked: false,
                            },
                            "divider" => NodeKind::Divider,
                            "spacer" => NodeKind::Spacer { size: 4 },
                            "alert" => NodeKind::Alert {
                                tone: Tone::Info,
                                title: FixedText::new(),
                                message: FixedText::new(),
                            },
                            _ => {
                                return Err(SpecError::Parse {
                                    line: line_no,
                                    kind: ParseErrorKind::InvalidValue,
                                });
                            }
                        };
                    }
                    _ => apply_node_field(&mut spec.nodes[idx], key, val, line_no)?,
                }
            } else {
                match key {
                    "version" => {
                        spec.version = val.parse::<u16>().map_err(|_| SpecError::Parse {
                            line: line_no,
                            kind: ParseErrorKind::InvalidValue,
                        })?;
                    }
                    "title" => {
                        spec.title.clear();
                        spec.title.push_str(val);
                    }
                    "theme" => {
                        spec.theme = ThemeToken::parse(val).ok_or(SpecError::Parse {
                            line: line_no,
                            kind: ParseErrorKind::InvalidValue,
                        })?;
                    }
                    "accent" => {
                        spec.accent_override = Some(parse_hex_color(val, line_no)?);
                    }
                    "bar_fg" => {
                        spec.bar_fg_override = Some(parse_hex_color(val, line_no)?);
                    }
                    _ => {
                        return Err(SpecError::Parse {
                            line: line_no,
                            kind: ParseErrorKind::KeyOutsideSection,
                        });
                    }
                }
            }
        }

        if cur_idx.is_some() && !cur_has_kind {
            return Err(SpecError::Parse {
                line: input.lines().count().max(1),
                kind: ParseErrorKind::MissingNodeKind,
            });
        }

        spec.validate()?;
        Ok(spec)
    }

    /// Serializes the [`UiSpec`] into a canonical DSL string in `out`.
    pub fn write_dsl(&self, out: &mut impl Write) -> Result<(), SpecError> {
        self.validate()?;
        writeln!(out, "version = {}", self.version).map_err(|_| SpecError::BufferTooSmall)?;
        writeln!(out, "title = {}", self.title.as_str()).map_err(|_| SpecError::BufferTooSmall)?;
        writeln!(out, "theme = {}", self.theme.as_str()).map_err(|_| SpecError::BufferTooSmall)?;
        if let Some(c) = self.accent_override {
            writeln!(out, "accent = {:02X}{:02X}{:02X}", c.r, c.g, c.b)
                .map_err(|_| SpecError::BufferTooSmall)?;
        }
        if let Some(c) = self.bar_fg_override {
            writeln!(out, "bar_fg = {:02X}{:02X}{:02X}", c.r, c.g, c.b)
                .map_err(|_| SpecError::BufferTooSmall)?;
        }

        for (idx, node) in self.nodes[..self.len].iter().enumerate() {
            writeln!(out, "[node {}]", node.id.as_str()).map_err(|_| SpecError::BufferTooSmall)?;
            if idx > 0
                && let Some(p) = node.parent
            {
                writeln!(out, "parent = {}", self.nodes[p as usize].id.as_str())
                    .map_err(|_| SpecError::BufferTooSmall)?;
            }
            if node.visibility != VisibilityMask::ALL {
                writeln!(out, "visibility = {}", node.visibility.as_str())
                    .map_err(|_| SpecError::BufferTooSmall)?;
            }
            writeln!(out, "kind = {}", node.kind.kind_str())
                .map_err(|_| SpecError::BufferTooSmall)?;
            write_node_fields(out, &node.kind).map_err(|_| SpecError::BufferTooSmall)?;
        }
        Ok(())
    }

    /// Serializes the [`UiSpec`] into a fixed-capacity stack buffer [`FixedText<N>`].
    pub fn to_dsl<const N: usize>(&self) -> Result<FixedText<N>, SpecError> {
        let mut buf = FixedTextWriter::<N>::new();
        self.write_dsl(&mut buf)?;
        if buf.overflowed {
            return Err(SpecError::BufferTooSmall);
        }
        Ok(buf.text)
    }

    /// Renders this validated [`UiSpec`] onto `canvas` using responsive cross-screen layout.
    pub fn render<C: Canvas + ?Sized>(
        &self,
        canvas: &mut C,
        screen: IRect,
    ) -> Result<RenderSummary, SpecError> {
        self.validate()?;
        let tokens = ResponsiveTokens::for_screen(screen);
        let theme = self
            .theme
            .resolve(tokens.tier, self.accent_override, self.bar_fg_override);

        let mut summary = RenderSummary {
            tier: tokens.tier,
            rendered_nodes: 0,
            skipped_nodes: 0,
            content_bounds: IRect::EMPTY,
            overflowed: false,
        };

        let mut ui = Ui::new(canvas, screen, theme, crate::ui::Input::default()).with_focus(0);
        let root_rect = self.render_node_recursive(0, screen, &tokens, &theme, &mut ui, &mut summary);
        summary.content_bounds = root_rect;
        summary.overflowed = root_rect.x1 > screen.x1 || root_rect.y1 > screen.y1;
        Ok(summary)
    }

    fn render_node_recursive<C: Canvas + ?Sized>(
        &self,
        idx: usize,
        avail: IRect,
        tokens: &ResponsiveTokens,
        theme: &Theme,
        ui: &mut Ui<'_, C>,
        summary: &mut RenderSummary,
    ) -> IRect {
        let node = &self.nodes[idx];
        if !node.visibility.matches(tokens.tier) {
            summary.skipped_nodes += 1;
            return IRect::EMPTY;
        }
        summary.rendered_nodes += 1;

        match node.kind {
            NodeKind::Container { layout } => {
                let mut style = match layout.axis.resolve(tokens.tier) {
                    Axis::Col => Style::column(),
                    Axis::Row => Style::row(),
                };
                let pad = layout.pad.unwrap_or(if idx == 0 { tokens.pad } else { 0 });
                let gap = layout.gap.unwrap_or(tokens.gap);
                style = style.p(pad).gap(gap);
                if idx == 0 {
                    style = style.bg(theme.bg);
                }
                if layout.bordered {
                    style = style.border(theme.border);
                }
                let avail_w = avail.width().min(tokens.max_content_width + tokens.pad * 2);
                if let Some(w) = layout.width.resolve(avail_w) {
                    style = style.w(w);
                }
                if let Some(h) = layout.height.resolve(avail.height()) {
                    style = style.h(h);
                }
                let inner_w = (style.width.unwrap_or(avail_w) - pad * 2).max(16);
                let inner_avail = IRect::new(avail.x0, avail.y0, inner_w, avail.height());
                ui.container(style, |ui| {
                    for child_idx in (idx + 1)..self.len {
                        if self.nodes[child_idx].parent == Some(idx as u8) {
                            self.render_node_recursive(
                                child_idx,
                                inner_avail,
                                tokens,
                                theme,
                                ui,
                                summary,
                            );
                        }
                    }
                })
            }
            NodeKind::Heading { ref text } => ui.heading(text.as_str()).rect,
            NodeKind::Label { ref text } => ui.label(text.as_str()).rect,
            NodeKind::Badge { ref text, tone } => ui.badge(text.as_str(), tone).rect,
            NodeKind::ProgressBar { percent, framed } => {
                let w = avail.width().min(tokens.max_content_width).max(16);
                let h = tokens.bar_height;
                let filled = ((w.saturating_sub(2) as u32) * (percent as u32)) / 100;
                if framed {
                    ui.bar_framed(w, h, filled, theme.border).rect
                } else {
                    ui.bar(w, h, filled).rect
                }
            }
            NodeKind::Button { ref label, variant } => {
                let style = Style::new()
                    .w(tokens.button_width.max(28))
                    .h(tokens.button_height);
                ui.button_variant(label.as_str(), variant, style).rect
            }
            NodeKind::Toggle { ref label, checked } => {
                let mut state = checked;
                let style = Style::new().h(tokens.button_height);
                ui.toggle(label.as_str(), &mut state, style).rect
            }
            NodeKind::Divider => ui.divider(),
            NodeKind::Spacer { size } => {
                ui.spacer(size);
                IRect::EMPTY
            }
            NodeKind::Alert {
                tone,
                ref title,
                ref message,
            } => ui.alert(tone, title.as_str(), message.as_str()),
        }
    }
}

struct FixedTextWriter<const N: usize> {
    text: FixedText<N>,
    overflowed: bool,
}

impl<const N: usize> FixedTextWriter<N> {
    const fn new() -> Self {
        Self {
            text: FixedText::new(),
            overflowed: false,
        }
    }
}

impl<const N: usize> Write for FixedTextWriter<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let before = self.text.len();
        self.text.push_str(s);
        if self.text.len() - before < s.len() {
            self.overflowed = true;
            return Err(fmt::Error);
        }
        Ok(())
    }
}

fn parse_hex_color(val: &str, line: usize) -> Result<Color, SpecError> {
    let hex_str = val.trim_start_matches("0x").trim_start_matches('#');
    u32::from_str_radix(hex_str, 16)
        .map(Color::from_hex)
        .map_err(|_| SpecError::Parse {
            line,
            kind: ParseErrorKind::InvalidValue,
        })
}

fn parse_bool(val: &str) -> Option<bool> {
    match val.trim() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn parse_tone(val: &str) -> Option<Tone> {
    match val.trim() {
        "neutral" => Some(Tone::Neutral),
        "info" => Some(Tone::Info),
        "success" => Some(Tone::Success),
        "warning" => Some(Tone::Warning),
        "danger" => Some(Tone::Danger),
        _ => None,
    }
}

fn tone_str(tone: Tone) -> &'static str {
    match tone {
        Tone::Neutral => "neutral",
        Tone::Info => "info",
        Tone::Success => "success",
        Tone::Warning => "warning",
        Tone::Danger => "danger",
    }
}

fn parse_button_variant(val: &str) -> Option<ButtonVariant> {
    match val.trim() {
        "primary" => Some(ButtonVariant::Primary),
        "secondary" => Some(ButtonVariant::Secondary),
        "outline" => Some(ButtonVariant::Outline),
        "ghost" => Some(ButtonVariant::Ghost),
        "danger" => Some(ButtonVariant::Danger),
        _ => None,
    }
}

fn button_variant_str(v: ButtonVariant) -> &'static str {
    match v {
        ButtonVariant::Primary => "primary",
        ButtonVariant::Secondary => "secondary",
        ButtonVariant::Outline => "outline",
        ButtonVariant::Ghost => "ghost",
        ButtonVariant::Danger => "danger",
    }
}

fn apply_node_field(
    node: &mut UiNode,
    key: &str,
    val: &str,
    line: usize,
) -> Result<(), SpecError> {
    let invalid = SpecError::Parse {
        line,
        kind: ParseErrorKind::InvalidValue,
    };
    let unknown = SpecError::Parse {
        line,
        kind: ParseErrorKind::UnknownKey,
    };

    match &mut node.kind {
        NodeKind::Container { layout } => match key {
            "axis" => layout.axis = LayoutAxis::parse(val).ok_or(invalid)?,
            "width" => layout.width = SizeConstraint::parse(val).ok_or(invalid)?,
            "height" => layout.height = SizeConstraint::parse(val).ok_or(invalid)?,
            "pad" => layout.pad = Some(val.parse::<i32>().map_err(|_| invalid)?),
            "gap" => layout.gap = Some(val.parse::<i32>().map_err(|_| invalid)?),
            "bordered" => layout.bordered = parse_bool(val).ok_or(invalid)?,
            _ => return Err(unknown),
        },
        NodeKind::Heading { text } | NodeKind::Label { text } => match key {
            "text" => {
                text.clear();
                text.push_str(val);
            }
            _ => return Err(unknown),
        },
        NodeKind::Badge { text, tone } => match key {
            "text" => {
                text.clear();
                text.push_str(val);
            }
            "tone" => *tone = parse_tone(val).ok_or(invalid)?,
            _ => return Err(unknown),
        },
        NodeKind::ProgressBar { percent, framed } => match key {
            "percent" => *percent = val.parse::<u8>().map_err(|_| invalid)?,
            "framed" => *framed = parse_bool(val).ok_or(invalid)?,
            _ => return Err(unknown),
        },
        NodeKind::Button { label, variant } => match key {
            "label" | "text" => {
                label.clear();
                label.push_str(val);
            }
            "variant" => *variant = parse_button_variant(val).ok_or(invalid)?,
            _ => return Err(unknown),
        },
        NodeKind::Toggle { label, checked } => match key {
            "label" | "text" => {
                label.clear();
                label.push_str(val);
            }
            "checked" => *checked = parse_bool(val).ok_or(invalid)?,
            _ => return Err(unknown),
        },
        NodeKind::Divider => return Err(unknown),
        NodeKind::Spacer { size } => match key {
            "size" => *size = val.parse::<i32>().map_err(|_| invalid)?,
            _ => return Err(unknown),
        },
        NodeKind::Alert {
            tone,
            title,
            message,
        } => match key {
            "tone" => *tone = parse_tone(val).ok_or(invalid)?,
            "title" => {
                title.clear();
                title.push_str(val);
            }
            "message" => {
                message.clear();
                message.push_str(val);
            }
            _ => return Err(unknown),
        },
    }
    Ok(())
}

fn write_size_constraint(out: &mut impl Write, key: &str, c: SizeConstraint) -> fmt::Result {
    match c {
        SizeConstraint::Auto => Ok(()),
        SizeConstraint::Fill => writeln!(out, "{key} = fill"),
        SizeConstraint::Fixed(px) => writeln!(out, "{key} = {px}"),
        SizeConstraint::Percent(p) => writeln!(out, "{key} = {p}%"),
        SizeConstraint::Clamp { min, max } => writeln!(out, "{key} = clamp({min}, {max})"),
    }
}

fn write_node_fields(out: &mut impl Write, kind: &NodeKind) -> fmt::Result {
    match kind {
        NodeKind::Container { layout } => {
            writeln!(out, "axis = {}", layout.axis.as_str())?;
            write_size_constraint(out, "width", layout.width)?;
            write_size_constraint(out, "height", layout.height)?;
            if let Some(p) = layout.pad {
                writeln!(out, "pad = {p}")?;
            }
            if let Some(g) = layout.gap {
                writeln!(out, "gap = {g}")?;
            }
            if layout.bordered {
                writeln!(out, "bordered = true")?;
            }
        }
        NodeKind::Heading { text } | NodeKind::Label { text } => {
            writeln!(out, "text = {}", text.as_str())?;
        }
        NodeKind::Badge { text, tone } => {
            writeln!(out, "text = {}", text.as_str())?;
            writeln!(out, "tone = {}", tone_str(*tone))?;
        }
        NodeKind::ProgressBar { percent, framed } => {
            writeln!(out, "percent = {percent}")?;
            if *framed {
                writeln!(out, "framed = true")?;
            }
        }
        NodeKind::Button { label, variant } => {
            writeln!(out, "label = {}", label.as_str())?;
            writeln!(out, "variant = {}", button_variant_str(*variant))?;
        }
        NodeKind::Toggle { label, checked } => {
            writeln!(out, "label = {}", label.as_str())?;
            writeln!(out, "checked = {checked}")?;
        }
        NodeKind::Divider => {}
        NodeKind::Spacer { size } => {
            writeln!(out, "size = {size}")?;
        }
        NodeKind::Alert {
            tone,
            title,
            message,
        } => {
            writeln!(out, "tone = {}", tone_str(*tone))?;
            writeln!(out, "title = {}", title.as_str())?;
            writeln!(out, "message = {}", message.as_str())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::damage::DamageList;
    use crate::pixel::{Rgb565, Xrgb8888};
    use crate::render::{DisplaySink, MonoPageSink, render_mono_pages, render_strips};

    const SAMPLE_DSL: &str = "\
version = 1
title = Mio Dashboard
theme = auto
accent = 3B82F6
bar_fg = 22C55E
[node root]
kind = container
axis = col
bordered = true
[node hdr]
parent = root
kind = label
text = CPU: 42C
[node prog]
parent = root
kind = progress
percent = 76
framed = true
[node actions]
parent = root
kind = container
axis = responsive
[node btn_run]
parent = actions
kind = button
label = RUN
variant = primary
[node btn_set]
parent = actions
kind = button
label = SET
variant = secondary
[node extra_status]
parent = root
visibility = medium_up
kind = badge
text = DMA READY
tone = success
";

    struct TestMonoSink {
        w: usize,
        pages: [u8; 8 * 128],
    }

    impl MonoPageSink for TestMonoSink {
        type Error = ();
        fn flush_page(&mut self, page: u8, x0: i32, bytes: &[u8]) -> Result<(), Self::Error> {
            let base = (page as usize) * self.w + (x0 as usize);
            self.pages[base..base + bytes.len()].copy_from_slice(bytes);
            Ok(())
        }
    }

    struct TestRgb565Sink {
        w: usize,
        pixels: [Rgb565; 284 * 240],
    }

    impl DisplaySink<Rgb565> for TestRgb565Sink {
        type Error = ();
        fn flush(&mut self, rect: IRect, pixels: &[Rgb565]) -> Result<(), Self::Error> {
            let rw = rect.width() as usize;
            for row in 0..rect.height() as usize {
                let dst_y = (rect.y0 as usize) + row;
                let dst_start = dst_y * self.w + (rect.x0 as usize);
                let src_start = row * rw;
                self.pixels[dst_start..dst_start + rw]
                    .copy_from_slice(&pixels[src_start..src_start + rw]);
            }
            Ok(())
        }
    }

    struct TestXrgbSink {
        w: usize,
        pixels: [Xrgb8888; 480 * 320],
    }

    impl DisplaySink<Xrgb8888> for TestXrgbSink {
        type Error = ();
        fn flush(&mut self, rect: IRect, pixels: &[Xrgb8888]) -> Result<(), Self::Error> {
            let rw = rect.width() as usize;
            for row in 0..rect.height() as usize {
                let dst_y = (rect.y0 as usize) + row;
                let dst_start = dst_y * self.w + (rect.x0 as usize);
                let src_start = row * rw;
                self.pixels[dst_start..dst_start + rw]
                    .copy_from_slice(&pixels[src_start..src_start + rw]);
            }
            Ok(())
        }
    }

    #[test]
    fn dsl_parse_validate_and_round_trip() {
        let spec = UiSpec::parse_dsl(SAMPLE_DSL).expect("sample DSL should parse");
        assert_eq!(spec.len(), 7);
        assert_eq!(spec.title.as_str(), "Mio Dashboard");
        assert_eq!(spec.theme, ThemeToken::Auto);

        let serialized = spec.to_dsl::<2048>().expect("round-trip serialization");
        let reparsed = UiSpec::parse_dsl(serialized.as_str()).expect("reparse serialized DSL");
        assert_eq!(spec, reparsed);
    }

    #[test]
    fn validation_rejects_malformed_specs() {
        assert_eq!(UiSpec::new("empty").validate(), Err(SpecError::EmptySpec));

        let bad_percent = "\
version = 1
[node root]
kind = container
[node p]
parent = root
kind = progress
percent = 120
";
        assert_eq!(
            UiSpec::parse_dsl(bad_percent),
            Err(SpecError::InvalidPercent(120))
        );

        let non_container_parent = "\
version = 1
[node root]
kind = container
[node lbl]
parent = root
kind = label
text = hi
[node child]
parent = lbl
kind = divider
";
        assert_eq!(
            UiSpec::parse_dsl(non_container_parent),
            Err(SpecError::NonContainerParent(1))
        );

        let dup_id = "\
version = 1
[node root]
kind = container
[node a]
parent = root
kind = divider
[node a]
parent = root
kind = divider
";
        assert_eq!(UiSpec::parse_dsl(dup_id), Err(SpecError::DuplicateId));
    }

    #[test]
    fn ai_partial_node_replacement_preserves_tree() {
        let mut spec = UiSpec::parse_dsl(SAMPLE_DSL).unwrap();
        spec.replace_node(
            "prog",
            NodeKind::ProgressBar {
                percent: 42,
                framed: true,
            },
            None,
        )
        .expect("replace_node should succeed");

        let prog = spec.get_node("prog").unwrap();
        assert_eq!(
            prog.kind,
            NodeKind::ProgressBar {
                percent: 42,
                framed: true
            }
        );
        assert_eq!(spec.len(), 7);
    }

    #[test]
    fn cross_screen_adaptation_128x64_284x240_and_480x320() {
        let spec = UiSpec::parse_dsl(SAMPLE_DSL).unwrap();

        // 1. 128x64 OLED (Compact tier): skips medium_up badge, stays within 128x64
        let oled_screen = IRect::new(0, 0, 128, 64);
        let mut oled_sink = TestMonoSink {
            w: 128,
            pages: [0; 8 * 128],
        };
        let mut page_buf = [0u8; 128];
        let mut damage = DamageList::<4>::with_bounds(oled_screen);
        damage.push(oled_screen);
        let mut oled_summary = RenderSummary::default();
        render_mono_pages(&damage, 64, Color::BLACK, &mut page_buf, &mut oled_sink, |c| {
            oled_summary = spec.render(c, oled_screen).unwrap();
        })
        .unwrap();
        assert_eq!(oled_summary.tier, ScreenTier::Compact);
        assert_eq!(oled_summary.rendered_nodes, 6);
        assert_eq!(oled_summary.skipped_nodes, 1);
        assert!(oled_summary.content_bounds.width() <= 128);
        assert!(oled_sink.pages.iter().any(|&b| b != 0));

        // 2. 284x240 TFT (Medium tier): renders all 7 nodes, stays within 284x240
        let tft_screen = IRect::new(0, 0, 284, 240);
        let mut tft_sink = TestRgb565Sink {
            w: 284,
            pixels: [Rgb565::BLACK; 284 * 240],
        };
        let mut strip_buf = [Rgb565::BLACK; 284 * 4];
        let mut tft_damage = DamageList::<4>::with_bounds(tft_screen);
        tft_damage.push(tft_screen);
        let mut tft_summary = RenderSummary::default();
        render_strips(
            &tft_damage,
            Theme::DARK.bg,
            &mut strip_buf,
            &mut tft_sink,
            |c| {
                tft_summary = spec.render(c, tft_screen).unwrap();
            },
        )
        .unwrap();
        assert_eq!(tft_summary.tier, ScreenTier::Medium);
        assert_eq!(tft_summary.rendered_nodes, 7);
        assert_eq!(tft_summary.skipped_nodes, 0);
        assert!(!tft_summary.overflowed);
        assert!(tft_sink.pixels.iter().any(|&p| p != Rgb565::BLACK));

        // 3. 480x320 Desktop/MPU (Large tier): renders all 7 nodes, capped max_content_width
        let desktop_screen = IRect::new(0, 0, 480, 320);
        let mut desktop_sink = TestXrgbSink {
            w: 480,
            pixels: [Xrgb8888::BLACK; 480 * 320],
        };
        let mut desktop_strip = [Xrgb8888::BLACK; 480 * 4];
        let mut desktop_damage = DamageList::<4>::with_bounds(desktop_screen);
        desktop_damage.push(desktop_screen);
        let mut desktop_summary = RenderSummary::default();
        render_strips(
            &desktop_damage,
            Theme::DARK.bg,
            &mut desktop_strip,
            &mut desktop_sink,
            |c| {
                desktop_summary = spec.render(c, desktop_screen).unwrap();
            },
        )
        .unwrap();
        assert_eq!(desktop_summary.tier, ScreenTier::Large);
        assert_eq!(desktop_summary.rendered_nodes, 7);
        assert!(!desktop_summary.overflowed);
        assert!(desktop_summary.content_bounds.width() <= 480);
        assert!(desktop_summary.content_bounds.height() <= 320);
    }
}
