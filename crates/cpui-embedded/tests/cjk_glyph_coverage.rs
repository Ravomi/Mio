//! Every CJK character used by the shipped UIs (examples, firmware, tests) must exist in all
//! three generated subset fonts, otherwise it renders as a missing-glyph box.
//!
//! Regenerate `src/cjk_fonts.rs` with `tools/cpui-fontconv` (see README) when this fails.

use std::path::Path;

use cpui_embedded::{FONT_CJK_12_1BPP, FONT_CJK_15_4BPP, FONT_CJK_20_4BPP};

fn is_cjk(c: char) -> bool {
    ('\u{3000}'..='\u{9FFF}').contains(&c) || ('\u{FF00}'..='\u{FFEF}').contains(&c)
}

/// Collect CJK chars that appear inside Rust string literals (comments are ignored).
fn collect_literal_cjk(src: &str, out: &mut Vec<(char, String)>, file: &str) {
    for line in src.lines() {
        let code = line.split("//").next().unwrap_or("");
        let mut in_str = false;
        let mut prev = '\0';
        for c in code.chars() {
            if c == '"' && prev != '\\' {
                in_str = !in_str;
            } else if in_str && is_cjk(c) && !out.iter().any(|(o, _)| *o == c) {
                out.push((c, file.to_string()));
            }
            prev = c;
        }
    }
}

fn walk(dir: &Path, out: &mut Vec<(char, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs")
            && !p.ends_with("cjk_fonts.rs")
            && let Ok(src) = std::fs::read_to_string(&p)
        {
            collect_literal_cjk(&src, out, &p.display().to_string());
        }
    }
}

#[test]
fn every_ui_cjk_string_has_glyphs_in_all_subset_fonts() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut chars = Vec::new();
    for sub in ["examples", "tests", "src"] {
        walk(&crate_dir.join(sub), &mut chars);
    }
    walk(&crate_dir.join("../../firmware"), &mut chars);
    assert!(chars.len() > 50, "scanner found suspiciously few CJK chars: {}", chars.len());

    let missing: Vec<String> = chars
        .iter()
        .filter(|(c, _)| {
            FONT_CJK_12_1BPP.lookup(*c).is_none()
                || FONT_CJK_15_4BPP.lookup(*c).is_none()
                || FONT_CJK_20_4BPP.lookup(*c).is_none()
        })
        .map(|(c, f)| format!("'{c}' ({f})"))
        .collect();
    assert!(missing.is_empty(), "missing CJK glyphs, regenerate cjk_fonts.rs: {missing:?}");
}
