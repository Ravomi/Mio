//! Line-oriented Clack-style interactive prompts and accessible task feedback.
//!
//! All human prompts and status lines write to `stderr` so `stdout` remains clean
//! for machine-consumable artifact paths and `--json` documents.

use anyhow::{Result, bail};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute, terminal,
};
use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};
use std::{
    env,
    io::{self, BufRead, IsTerminal, Write},
    time::Duration,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Returns `true` when stdin, stdout, and stderr are all attached to a live terminal
/// and `CI` is not set. Redirecting stdout/stderr or running in CI disables prompts.
pub fn is_interactive() -> bool {
    io::stdin().is_terminal()
        && io::stderr().is_terminal()
        && io::stdout().is_terminal()
        && env::var_os("CI").is_none()
}

/// Returns `true` when `TERM` requests a dumb/ASCII-only terminal (`TERM=dumb` or empty).
pub fn is_dumb() -> bool {
    matches!(env::var("TERM").as_deref(), Ok("dumb" | ""))
}

/// Returns `true` when rich box-drawing and raw-mode key handling may be used.
pub fn is_rich() -> bool {
    is_interactive() && !is_dumb()
}

/// Returns `true` when ANSI color sequences are permitted (`NO_COLOR` unset and rich TTY).
pub fn use_color() -> bool {
    is_rich() && env::var_os("NO_COLOR").is_none()
}

/// Detects current terminal column width, honoring PTY size or `COLUMNS` fallback.
pub fn term_cols() -> usize {
    if is_rich()
        && let Ok((cols, _)) = terminal::size()
        && cols > 0
    {
        return (cols as usize).max(20);
    }
    env::var("COLUMNS")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|&c| c > 0)
        .unwrap_or(80)
        .max(20)
}

#[derive(Clone, Copy)]
enum Tone {
    Brand,
    Muted,
    Success,
    Error,
    Active,
}

fn style_text(text: &str, tone: Tone, bold: bool) -> String {
    if !use_color() {
        return text.to_owned();
    }
    let code = match (tone, bold) {
        (Tone::Brand, true) => "1;36",
        (Tone::Brand, false) => "36",
        (Tone::Active, true) => "1;34",
        (Tone::Active, false) => "34",
        (Tone::Success, true) => "1;32",
        (Tone::Success, false) => "32",
        (Tone::Error, true) => "1;31",
        (Tone::Error, false) => "31",
        (Tone::Muted, _) => "2",
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

/// Wraps `text` by terminal display width (`CJK = 2`, `ASCII = 1`) without dropping or
/// truncating characters. Every returned line has display width `<= max_width`.
pub fn wrap_display_width(text: &str, max_width: usize) -> Vec<String> {
    let limit = max_width.max(8);
    if text.is_empty() {
        return vec![String::new()];
    }
    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        if raw_line.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut cur = String::new();
        let mut cur_w = 0usize;
        for ch in raw_line.chars() {
            let w = UnicodeWidthChar::width(ch).unwrap_or(0);
            if cur_w + w > limit && !cur.is_empty() {
                lines.push(cur);
                cur = String::new();
                cur_w = 0;
            }
            cur.push(ch);
            cur_w += w;
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    lines
}

fn guide_bar() -> String {
    if is_dumb() {
        "|".to_owned()
    } else {
        style_text("│", Tone::Muted, false)
    }
}

/// Prints a guide line (`│  ...`) wrapped to terminal width, keeping filesystem paths
/// unbroken on their own line if wrapping with a prefix would split a copyable path.
pub fn print_guide_line(text: &str) {
    let cols = term_cols();
    let bar = guide_bar();
    let content_budget = cols.saturating_sub(4).max(12);
    let looks_like_path =
        !text.contains(' ') && (text.contains('/') || text.contains('\\')) && text.width() > content_budget;
    if looks_like_path {
        // Keep long paths unbroken without mid-path guide characters so triple-click / copy works.
        eprintln!("{text}");
        return;
    }
    for seg in wrap_display_width(text, content_budget) {
        eprintln!("{bar}  {seg}");
    }
}

/// Prints the opening banner of a wizard or multi-stage workflow.
pub fn print_intro(title: &str) {
    if is_dumb() {
        eprintln!("[+] {title}");
    } else {
        let sym = style_text("┌", Tone::Brand, true);
        let head = style_text(title, Tone::Brand, true);
        eprintln!("{sym}  {head}");
        eprintln!("{}", guide_bar());
    }
}

/// Prints a confirmed / read-only field in the guide rail (`◇  label` + `│  value`).
pub fn print_confirmed(label: &str, value: &str) {
    if is_dumb() {
        eprintln!("[ok] {label}: {value}");
    } else {
        let sym = style_text("◇", Tone::Success, false);
        for (idx, seg) in wrap_display_width(label, term_cols().saturating_sub(4).max(12))
            .into_iter()
            .enumerate()
        {
            if idx == 0 {
                eprintln!("{sym}  {seg}");
            } else {
                eprintln!("{}  {seg}", guide_bar());
            }
        }
        print_guide_line(&style_text(value, Tone::Muted, false));
        eprintln!("{}", guide_bar());
    }
}

/// Prints a closing footer line (`└  message`).
pub fn print_outro(message: &str) {
    if is_dumb() {
        eprintln!("[ok] {message}");
    } else {
        let sym = style_text("└", Tone::Success, true);
        let budget = term_cols().saturating_sub(4).max(12);
        let segs = wrap_display_width(message, budget);
        for (i, seg) in segs.into_iter().enumerate() {
            if i == 0 {
                eprintln!("{sym}  {seg}");
            } else {
                eprintln!("   {seg}");
            }
        }
    }
}

/// Prints a structured, actionable error diagnostic to `stderr`.
pub fn print_error(summary: &str, details: &[String], hint: Option<&str>) {
    if is_dumb() || !is_interactive() {
        eprintln!("[!] {summary}");
        for d in details {
            eprintln!("    {d}");
        }
        if let Some(h) = hint {
            eprintln!("    建议：{h}");
        }
        return;
    }
    let cols = term_cols();
    let budget = cols.saturating_sub(4).max(12);
    let sym = style_text("×", Tone::Error, true);
    for (idx, seg) in wrap_display_width(summary, budget).into_iter().enumerate() {
        if idx == 0 {
            eprintln!("{sym}  {}", style_text(&seg, Tone::Error, true));
        } else {
            eprintln!("{}  {}", guide_bar(), style_text(&seg, Tone::Error, false));
        }
    }
    for d in details {
        print_guide_line(d);
    }
    if let Some(h) = hint {
        let end = style_text("└", Tone::Error, false);
        let segs = wrap_display_width(h, budget);
        for (i, seg) in segs.into_iter().enumerate() {
            if i == 0 {
                eprintln!("{end}  {seg}");
            } else {
                eprintln!("   {seg}");
            }
        }
    }
}

/// Runs a real synchronous stage with accessible status feedback (no fake percentages or delays).
pub fn run_task<T>(label: &str, enabled: bool, action: impl FnOnce() -> Result<T>) -> Result<T> {
    if !enabled {
        return action();
    }
    let spinner = if is_rich() {
        let pb = ProgressBar::with_draw_target(None, ProgressDrawTarget::stderr());
        let style = ProgressStyle::with_template("{spinner}  {msg}")
            .unwrap_or_else(|_| ProgressStyle::default_spinner())
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏", " "]);
        pb.set_style(style);
        pb.set_message(label.to_owned());
        pb.enable_steady_tick(Duration::from_millis(90));
        Some(pb)
    } else if is_interactive() {
        eprintln!("[..] {label}");
        None
    } else {
        None
    };

    let result = action();
    if let Some(pb) = spinner {
        pb.finish_and_clear();
    }
    if is_interactive() {
        if is_dumb() {
            eprintln!(
                "{} {label}",
                if result.is_ok() { "[ok]" } else { "[!]" }
            );
        } else {
            let sym = if result.is_ok() {
                style_text("✓", Tone::Success, true)
            } else {
                style_text("×", Tone::Error, true)
            };
            eprintln!("{}  {sym} {label}", guide_bar());
        }
    }
    result
}

/// Result of a single wizard prompt step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepOutcome<T> {
    Confirmed(T),
    Back,
    Cancelled,
}

/// Choice entry for [`prompt_select`].
pub struct SelectOption<'a> {
    pub label: &'a str,
    pub hint: &'a str,
}

struct RawModeGuard;

impl RawModeGuard {
    fn enter() -> Result<Self> {
        terminal::enable_raw_mode()?;
        let _ = execute!(io::stderr(), cursor::Hide);
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = execute!(io::stderr(), cursor::Show);
        let _ = terminal::disable_raw_mode();
    }
}

fn clear_drawn_rows(out: &mut io::Stderr, rows: usize) -> Result<()> {
    if rows > 0 {
        if rows > 1 {
            execute!(out, cursor::MoveUp((rows - 1) as u16))?;
        }
        execute!(
            out,
            cursor::MoveToColumn(0),
            terminal::Clear(terminal::ClearType::FromCursorDown)
        )?;
    }
    Ok(())
}

fn draw_raw_block(out: &mut io::Stderr, prev_rows: usize, lines: &[String]) -> Result<usize> {
    clear_drawn_rows(out, prev_rows)?;
    for (idx, line) in lines.iter().enumerate() {
        if idx + 1 < lines.len() {
            write!(out, "{line}\r\n")?;
        } else {
            write!(out, "{line}")?;
        }
    }
    out.flush()?;
    Ok(lines.len())
}

/// Prompts for a single-line text value with in-place validation, `Esc` back/cancel, and `Ctrl+C`.
pub fn prompt_text<T>(
    question: &str,
    placeholder: &str,
    buf: &mut String,
    allow_back: bool,
    mut validate: impl FnMut(&str) -> std::result::Result<T, String>,
) -> Result<StepOutcome<T>> {
    if !is_interactive() {
        bail!("非交互终端缺少必需参数");
    }
    if is_dumb() {
        let stdin = io::stdin();
        let mut reader = stdin.lock();
        loop {
            let back_tip = if allow_back {
                ", 输入 :back 返回, :q 取消"
            } else {
                ", 输入 :q 取消"
            };
            eprint!("[?] {question} [默认: {placeholder}{back_tip}]: ");
            io::stderr().flush()?;
            let mut line = String::new();
            let n = reader.read_line(&mut line)?;
            if n == 0 || line.contains('\u{3}') {
                eprintln!("[!] 已取消，未创建工程。");
                return Ok(StepOutcome::Cancelled);
            }
            let trimmed = line.trim_end_matches(['\r', '\n']).trim();
            if trimmed == "\u{1b}" || trimmed == ":back" {
                return Ok(if allow_back {
                    StepOutcome::Back
                } else {
                    eprintln!("[!] 已取消，未创建工程。");
                    StepOutcome::Cancelled
                });
            }
            if trimmed == ":q" || trimmed == ":cancel" {
                eprintln!("[!] 已取消，未创建工程。");
                return Ok(StepOutcome::Cancelled);
            }
            let candidate = if trimmed.is_empty() {
                if buf.is_empty() {
                    placeholder.to_owned()
                } else {
                    buf.clone()
                }
            } else {
                trimmed.to_owned()
            };
            match validate(&candidate) {
                Ok(val) => {
                    *buf = candidate.clone();
                    print_confirmed(question, &candidate);
                    return Ok(StepOutcome::Confirmed(val));
                }
                Err(err) => {
                    *buf = candidate;
                    eprintln!("[!] {err}");
                }
            }
        }
    }

    let mut out = io::stderr();
    let mut drawn_rows = 0usize;
    let mut error: Option<String> = None;

    let outcome = {
        let _guard = RawModeGuard::enter()?;
        loop {
            let cols = term_cols();
            // Wrap strictly below `cols` to avoid VT100 right-margin auto-wrap ambiguity.
            let budget = cols.saturating_sub(5).max(12);
            let mut lines = Vec::new();
            let q_sym = style_text("◆", Tone::Active, true);
            for (i, seg) in wrap_display_width(question, budget).into_iter().enumerate() {
                if i == 0 {
                    lines.push(format!("{q_sym}  {}", style_text(&seg, Tone::Active, true)));
                } else {
                    lines.push(format!("{}  {seg}", guide_bar()));
                }
            }
            let shown = if buf.is_empty() {
                style_text(&format!("{placeholder}▌"), Tone::Muted, false)
            } else {
                format!("{buf}▌")
            };
            let raw_shown = if buf.is_empty() {
                format!("{placeholder}▌")
            } else {
                format!("{buf}▌")
            };
            let wrapped_input = wrap_display_width(&raw_shown, budget);
            if buf.is_empty() && wrapped_input.len() == 1 {
                lines.push(format!("{}  {shown}", guide_bar()));
            } else {
                for seg in wrapped_input {
                    let s = if buf.is_empty() {
                        style_text(&seg, Tone::Muted, false)
                    } else {
                        seg
                    };
                    lines.push(format!("{}  {s}", guide_bar()));
                }
            }

            if let Some(err) = &error {
                let err_sym = style_text("×", Tone::Error, true);
                for (i, seg) in wrap_display_width(err, budget).into_iter().enumerate() {
                    if i == 0 {
                        lines.push(format!(
                            "{err_sym}  {}",
                            style_text(&seg, Tone::Error, false)
                        ));
                    } else {
                        lines.push(format!(
                            "{}  {}",
                            guide_bar(),
                            style_text(&seg, Tone::Error, false)
                        ));
                    }
                }
            }

            let footer = if allow_back {
                "Enter 确认   Esc 返回   Ctrl+C 取消"
            } else {
                "Enter 确认   Esc 取消"
            };
            let foot_sym = style_text("└", Tone::Muted, false);
            for (i, seg) in wrap_display_width(footer, budget).into_iter().enumerate() {
                if i == 0 {
                    lines.push(format!("{foot_sym}  {}", style_text(&seg, Tone::Muted, false)));
                } else {
                    lines.push(format!("   {}", style_text(&seg, Tone::Muted, false)));
                }
            }

            drawn_rows = draw_raw_block(&mut out, drawn_rows, &lines)?;

            match event::read()? {
                Event::Resize(_, _) => continue,
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if k.modifiers.contains(KeyModifiers::CONTROL)
                        && matches!(k.code, KeyCode::Char('c' | 'C'))
                    {
                        clear_drawn_rows(&mut out, drawn_rows)?;
                        out.flush()?;
                        break StepOutcome::Cancelled;
                    }
                    if k.modifiers.contains(KeyModifiers::CONTROL)
                        && matches!(k.code, KeyCode::Char('u' | 'U' | 'w' | 'W'))
                    {
                        buf.clear();
                        error = None;
                        continue;
                    }
                    match k.code {
                        KeyCode::Esc => {
                            clear_drawn_rows(&mut out, drawn_rows)?;
                            out.flush()?;
                            break if allow_back {
                                StepOutcome::Back
                            } else {
                                StepOutcome::Cancelled
                            };
                        }
                        KeyCode::Enter => {
                            let candidate = if buf.trim().is_empty() {
                                placeholder.to_owned()
                            } else {
                                buf.trim().to_owned()
                            };
                            match validate(&candidate) {
                                Ok(val) => {
                                    *buf = candidate;
                                    clear_drawn_rows(&mut out, drawn_rows)?;
                                    out.flush()?;
                                    break StepOutcome::Confirmed(val);
                                }
                                Err(msg) => {
                                    if buf.is_empty() {
                                        *buf = candidate;
                                    }
                                    error = Some(msg);
                                }
                            }
                        }
                        KeyCode::Backspace => {
                            buf.pop();
                            error = None;
                        }
                        KeyCode::Char(ch)
                            if !k.modifiers.contains(KeyModifiers::CONTROL)
                                && !k.modifiers.contains(KeyModifiers::ALT) =>
                        {
                            buf.push(ch);
                            error = None;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    };

    match &outcome {
        StepOutcome::Confirmed(_) => print_confirmed(question, buf),
        StepOutcome::Cancelled => {
            print_error("已取消操作，未写入任何工程文件。", &[], None);
        }
        StepOutcome::Back => {}
    }
    Ok(outcome)
}

/// Prompts the user to select one option with `↑`/`↓`, `Enter` to confirm, and `Esc` to go back.
pub fn prompt_select(
    question: &str,
    options: &[SelectOption<'_>],
    current: &mut usize,
    allow_back: bool,
) -> Result<StepOutcome<usize>> {
    if !is_interactive() {
        bail!("非交互终端缺少必需参数");
    }
    if *current >= options.len() {
        *current = 0;
    }

    if is_dumb() {
        let stdin = io::stdin();
        let mut reader = stdin.lock();
        loop {
            eprintln!("[?] {question}");
            for (idx, opt) in options.iter().enumerate() {
                let mark = if idx == *current { "[*]" } else { "[ ]" };
                if opt.hint.is_empty() {
                    eprintln!("  {}) {mark} {}", idx + 1, opt.label);
                } else {
                    eprintln!("  {}) {mark} {} - {}", idx + 1, opt.label, opt.hint);
                }
            }
            let back_tip = if allow_back { ", b 返回" } else { "" };
            eprint!(
                "选择编号 [1-{}, 默认 {}{back_tip}, q 取消]: ",
                options.len(),
                *current + 1
            );
            io::stderr().flush()?;
            let mut line = String::new();
            let n = reader.read_line(&mut line)?;
            if n == 0 || line.contains('\u{3}') {
                eprintln!("[!] 已取消，未创建工程。");
                return Ok(StepOutcome::Cancelled);
            }
            let trimmed = line.trim_end_matches(['\r', '\n']).trim();
            if trimmed == "\u{1b}" || trimmed.eq_ignore_ascii_case("b") {
                return Ok(if allow_back {
                    StepOutcome::Back
                } else {
                    eprintln!("[!] 已取消，未创建工程。");
                    StepOutcome::Cancelled
                });
            }
            if trimmed.eq_ignore_ascii_case("q") {
                eprintln!("[!] 已取消，未创建工程。");
                return Ok(StepOutcome::Cancelled);
            }
            if trimmed.is_empty() {
                print_confirmed(question, options[*current].label);
                return Ok(StepOutcome::Confirmed(*current));
            }
            if let Ok(num) = trimmed.parse::<usize>()
                && (1..=options.len()).contains(&num)
            {
                *current = num - 1;
                print_confirmed(question, options[*current].label);
                return Ok(StepOutcome::Confirmed(*current));
            }
            eprintln!("[!] 请输入 1 到 {} 之间的编号。", options.len());
        }
    }

    let mut out = io::stderr();
    let mut drawn_rows = 0usize;

    let outcome = {
        let _guard = RawModeGuard::enter()?;
        loop {
            let cols = term_cols();
            let budget = cols.saturating_sub(5).max(12);
            let mut lines = Vec::new();
            let q_sym = style_text("◆", Tone::Active, true);
            for (i, seg) in wrap_display_width(question, budget).into_iter().enumerate() {
                if i == 0 {
                    lines.push(format!("{q_sym}  {}", style_text(&seg, Tone::Active, true)));
                } else {
                    lines.push(format!("{}  {seg}", guide_bar()));
                }
            }

            for (idx, opt) in options.iter().enumerate() {
                let selected = idx == *current;
                let radio = if selected {
                    style_text("●", Tone::Brand, true)
                } else {
                    style_text("○", Tone::Muted, false)
                };
                let full_text = if opt.hint.is_empty() {
                    opt.label.to_owned()
                } else {
                    format!("{}   {}", opt.label, opt.hint)
                };
                let item_budget = budget.saturating_sub(3).max(10);
                for (line_idx, seg) in wrap_display_width(&full_text, item_budget)
                    .into_iter()
                    .enumerate()
                {
                    let styled = if selected {
                        style_text(&seg, Tone::Brand, line_idx == 0)
                    } else {
                        style_text(&seg, Tone::Muted, false)
                    };
                    if line_idx == 0 {
                        lines.push(format!("{}  {radio} {styled}", guide_bar()));
                    } else {
                        lines.push(format!("{}    {styled}", guide_bar()));
                    }
                }
            }

            let footer = if allow_back {
                "↑↓ 选择   Enter 确认   Esc 返回"
            } else {
                "↑↓ 选择   Enter 确认   Esc 取消"
            };
            let foot_sym = style_text("└", Tone::Muted, false);
            for (i, seg) in wrap_display_width(footer, budget).into_iter().enumerate() {
                if i == 0 {
                    lines.push(format!("{foot_sym}  {}", style_text(&seg, Tone::Muted, false)));
                } else {
                    lines.push(format!("   {}", style_text(&seg, Tone::Muted, false)));
                }
            }

            drawn_rows = draw_raw_block(&mut out, drawn_rows, &lines)?;

            match event::read()? {
                Event::Resize(_, _) => continue,
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    if k.modifiers.contains(KeyModifiers::CONTROL)
                        && matches!(k.code, KeyCode::Char('c' | 'C'))
                    {
                        clear_drawn_rows(&mut out, drawn_rows)?;
                        out.flush()?;
                        break StepOutcome::Cancelled;
                    }
                    match k.code {
                        KeyCode::Up | KeyCode::Char('k') => {
                            *current = (*current + options.len() - 1) % options.len();
                        }
                        KeyCode::Down | KeyCode::Char('j') => {
                            *current = (*current + 1) % options.len();
                        }
                        KeyCode::Char(c @ '1'..='9') => {
                            let idx = (c as usize) - ('1' as usize);
                            if idx < options.len() {
                                *current = idx;
                            }
                        }
                        KeyCode::Enter => {
                            clear_drawn_rows(&mut out, drawn_rows)?;
                            out.flush()?;
                            break StepOutcome::Confirmed(*current);
                        }
                        KeyCode::Esc => {
                            clear_drawn_rows(&mut out, drawn_rows)?;
                            out.flush()?;
                            break if allow_back {
                                StepOutcome::Back
                            } else {
                                StepOutcome::Cancelled
                            };
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    };

    match &outcome {
        StepOutcome::Confirmed(idx) => print_confirmed(question, options[*idx].label),
        StepOutcome::Cancelled => {
            print_error("已取消操作，未写入任何工程文件。", &[], None);
        }
        StepOutcome::Back => {}
    }
    Ok(outcome)
}
