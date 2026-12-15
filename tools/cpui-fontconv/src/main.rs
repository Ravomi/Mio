//! `cpui-fontconv`: Offline TTF/OTF to `#![no_std]` `1 / 2 / 4 / 8 bpp` anti-aliased proportional
//! & CJK subset font converter for `cpui-embedded` (Rust equivalent of LVGL's `lv_font_conv`).
//!
//! Example:
//!   cargo run -p cpui-fontconv -- \
//!     --font /path/to/HarmonyOS_Sans_SC_Bold.ttf \
//!     --size 16 --bpp 4 --name FONT_CJK_16_4BPP --ascii \
//!     --chars "嵌入式系统状态设置动画帧率确认取消" \
//!     --out my_font.rs

use std::collections::BTreeSet;
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

struct Spec {
    font_path: PathBuf,
    px_size: f32,
    bpp: u8,
    const_name: String,
    include_ascii: bool,
    extra_chars: String,
    threshold: f32,
}

fn pack_samples(alphas: &[u8], bpp: u8, out: &mut Vec<u8>) {
    match bpp {
        8 => out.extend_from_slice(alphas),
        4 => {
            for chunk in alphas.chunks(2) {
                let a0 = (chunk[0] as u16 * 15 + 127) / 255;
                let a1 = if chunk.len() > 1 {
                    (chunk[1] as u16 * 15 + 127) / 255
                } else {
                    0
                };
                out.push(((a0 as u8) << 4) | (a1 as u8));
            }
        }
        2 => {
            for chunk in alphas.chunks(4) {
                let mut byte = 0u8;
                for (i, &a) in chunk.iter().enumerate() {
                    let q = ((a as u16 * 3 + 127) / 255) as u8;
                    byte |= q << (6 - i * 2);
                }
                out.push(byte);
            }
        }
        1 => {
            for chunk in alphas.chunks(8) {
                let mut byte = 0u8;
                for (i, &a) in chunk.iter().enumerate() {
                    if a >= 128 {
                        byte |= 1 << (7 - i);
                    }
                }
                out.push(byte);
            }
        }
        _ => panic!("unsupported bpp {bpp} (must be 1, 2, 4, or 8)"),
    }
}

fn convert_one(spec: &Spec, emit_header: bool) -> Result<String, String> {
    let raw = fs::read(&spec.font_path)
        .map_err(|e| format!("failed to read {}: {e}", spec.font_path.display()))?;
    let font = FontVec::try_from_vec(raw)
        .map_err(|e| format!("failed to parse TTF/OTF {}: {e}", spec.font_path.display()))?;

    // Collect deduplicated sorted Unicode scalar values (`BTreeSet<char>` guarantees ascending order!)
    let mut charset = BTreeSet::new();
    if spec.include_ascii {
        for c in ' '..='~' {
            charset.insert(c);
        }
    }
    for c in spec.extra_chars.chars() {
        if !c.is_control() {
            charset.insert(c);
        }
    }

    let scale = PxScale::from(spec.px_size);
    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent().ceil().max(1.0) as i32;
    let descent = scaled.descent().floor().min(0.0) as i32;
    let line_height = (ascent - descent).max(spec.px_size.ceil() as i32).clamp(1, 255) as u8;
    let ascent_u8 = ascent.clamp(1, 255) as u8;

    let mut glyph_entries = Vec::with_capacity(charset.len());
    let mut packed_data: Vec<u8> = Vec::new();

    for ch in charset {
        let gid = scaled.glyph_id(ch);
        if gid.0 == 0 && ch != ' ' {
            continue;
        }
        let adv = scaled.h_advance(gid).round().clamp(1.0, 255.0) as u8;
        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(0.0, ascent as f32));

        let data_offset = packed_data.len() as u32;
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bb = outlined.px_bounds();
            let gw = (bb.max.x - bb.min.x).round().max(0.0) as usize;
            let gh = (bb.max.y - bb.min.y).round().max(0.0) as usize;
            if gw > 0 && gh > 0 && gw <= 255 && gh <= 255 {
                let mut alphas = vec![0u8; gw * gh];
                outlined.draw(|x, y, cov| {
                    let ix = x as usize;
                    let iy = y as usize;
                    if ix < gw && iy < gh {
                        let a = if spec.bpp == 1 {
                            if cov >= spec.threshold { 255 } else { 0 }
                        } else {
                            // Subtle gamma boost (cov^0.85) for crisp small-screen readability
                            let boosted = cov.clamp(0.0, 1.0).powf(0.85);
                            (boosted * 255.0 + 0.5) as u8
                        };
                        alphas[iy * gw + ix] = a;
                    }
                });
                pack_samples(&alphas, spec.bpp, &mut packed_data);
                let ox = (bb.min.x.round() as i32).clamp(-128, 127) as i8;
                let oy = (bb.min.y.round() as i32).clamp(-128, 127) as i8;
                glyph_entries.push((ch, adv, ox, oy, gw as u8, gh as u8, data_offset));
                continue;
            }
        }
        glyph_entries.push((ch, adv, 0i8, 0i8, 0u8, 0u8, data_offset));
    }

    let mut code = String::new();
    if emit_header {
        let _ = writeln!(
            code,
            "// @generated by `tools/cpui-fontconv` — `#![no_std]` zero-heap PackedFont data.\n\
             use crate::font::{{PackedFont, PackedGlyph}};\n"
        );
    }

    let name = &spec.const_name;
    let _ = writeln!(
        code,
        "/// `{px}px` `{bpp}-bpp` subset font ({count} glyphs, {bytes} bytes bitmap data).",
        px = spec.px_size as u32,
        bpp = spec.bpp,
        count = glyph_entries.len(),
        bytes = packed_data.len()
    );
    let _ = writeln!(code, "pub static {name}: PackedFont = PackedFont {{");
    let _ = writeln!(code, "    line_height: {line_height},");
    let _ = writeln!(code, "    ascent: {ascent_u8},");
    let _ = writeln!(code, "    bpp: {},", spec.bpp);
    let _ = writeln!(code, "    glyphs: &{name}_GLYPHS,");
    let _ = writeln!(code, "    data: &{name}_DATA,");
    let _ = writeln!(code, "}};\n");

    let _ = writeln!(
        code,
        "static {name}_GLYPHS: [PackedGlyph; {}] = [",
        glyph_entries.len()
    );
    for &(ch, adv, ox, oy, w, h, off) in &glyph_entries {
        let _ = writeln!(
            code,
            "    PackedGlyph {{ ch: '\\u{{{:04X}}}', advance_x: {adv}, offset_x: {ox}, offset_y: {oy}, width: {w}, height: {h}, data_offset: {off} }},",
            ch as u32
        );
    }
    let _ = writeln!(code, "];\n");

    let _ = writeln!(code, "#[rustfmt::skip]");
    let _ = writeln!(code, "static {name}_DATA: [u8; {}] = [", packed_data.len());
    for chunk in packed_data.chunks(16) {
        code.push_str("    ");
        for (idx, &b) in chunk.iter().enumerate() {
            if idx > 0 {
                code.push(' ');
            }
            let _ = write!(code, "0x{b:02X},");
        }
        code.push('\n');
    }
    let _ = writeln!(code, "];");

    eprintln!(
        "[cpui-fontconv] Generated {name}: {}px {}-bpp, {} glyphs, {} bytes bitmap (.rodata)",
        spec.px_size,
        spec.bpp,
        glyph_entries.len(),
        packed_data.len()
    );
    Ok(code)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    let mut font_path: Option<PathBuf> = None;
    let mut px_size = 16.0f32;
    let mut bpp = 4u8;
    let mut const_name = String::from("CUSTOM_FONT");
    let mut include_ascii = false;
    let mut extra_chars = String::new();
    let mut threshold = 0.42f32;
    let mut out_path: Option<PathBuf> = None;
    let mut append = false;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--font" if i + 1 < args.len() => {
                font_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--size" if i + 1 < args.len() => {
                px_size = args[i + 1].parse().map_err(|e| format!("bad --size: {e}"))?;
                i += 2;
            }
            "--bpp" if i + 1 < args.len() => {
                bpp = args[i + 1].parse().map_err(|e| format!("bad --bpp: {e}"))?;
                i += 2;
            }
            "--name" if i + 1 < args.len() => {
                const_name = args[i + 1].clone();
                i += 2;
            }
            "--ascii" => {
                include_ascii = true;
                i += 1;
            }
            "--chars" if i + 1 < args.len() => {
                extra_chars.push_str(&args[i + 1]);
                i += 2;
            }
            "--chars-file" if i + 1 < args.len() => {
                let txt = fs::read_to_string(&args[i + 1]).map_err(|e| e.to_string())?;
                extra_chars.push_str(&txt);
                i += 2;
            }
            "--threshold" if i + 1 < args.len() => {
                threshold = args[i + 1]
                    .parse()
                    .map_err(|e| format!("bad --threshold: {e}"))?;
                i += 2;
            }
            "--out" if i + 1 < args.len() => {
                out_path = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--append" => {
                append = true;
                i += 1;
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }

    let font_path = font_path.ok_or_else(|| {
        "usage: cpui-fontconv --font <TTF/OTF> --size <PX> --bpp <1|2|4|8> --name <CONST> [--ascii] [--chars <STR>] [--out <FILE.rs>]".to_string()
    })?;

    let spec = Spec {
        font_path,
        px_size,
        bpp,
        const_name,
        include_ascii,
        extra_chars,
        threshold,
    };

    let rust_src = convert_one(&spec, !append)?;
    if let Some(path) = out_path {
        if append && path.exists() {
            let mut existing = fs::read_to_string(&path).map_err(|e| e.to_string())?;
            existing.push_str(&rust_src);
            fs::write(&path, existing).map_err(|e| e.to_string())?;
        } else {
            fs::write(&path, rust_src).map_err(|e| e.to_string())?;
        }
    } else {
        print!("{rust_src}");
    }
    Ok(())
}
