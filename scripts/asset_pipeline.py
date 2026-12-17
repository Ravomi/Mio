#!/usr/bin/env python3
"""Reproducible declarative font & icon asset pipeline for Mio."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_MANIFEST = ROOT / "scripts" / "assets.toml"


def is_cjk(ch: str) -> bool:
    code = ord(ch)
    return (0x3000 <= code <= 0x9FFF) or (0xFF00 <= code <= 0xFFEF)


def collect_literal_cjk(src: str, out: set[str]) -> None:
    """Collect CJK characters from Rust string literals (matches cjk_glyph_coverage.rs)."""
    for line in src.splitlines():
        code = line.split("//", 1)[0]
        in_str = False
        prev = "\0"
        for ch in code:
            if ch == '"' and prev != "\\":
                in_str = not in_str
            elif in_str and is_cjk(ch):
                out.add(ch)
            prev = ch


def walk_rust_files(dirs: list[str], exclude_files: set[Path]) -> list[Path]:
    files: list[Path] = []
    for rel in dirs:
        base = ROOT / rel
        if not base.exists():
            continue
        for p in sorted(base.rglob("*.rs")):
            if "target" in p.parts:
                continue
            if p.resolve() in exclude_files:
                continue
            files.append(p)
    return files


def extract_charset(manifest: dict) -> list[str]:
    pipe = manifest["pipeline"]
    exclude = {(ROOT / f).resolve() for f in pipe.get("charset_exclude_files", [])}
    chars: set[str] = set()
    for path in walk_rust_files(pipe["charset_scan_dirs"], exclude):
        collect_literal_cjk(path.read_text(encoding="utf-8"), chars)
    for ch in pipe.get("extra_chars", ""):
        if not ch.isspace():
            chars.add(ch)
    return sorted(chars)


def validate_manifest(manifest: dict) -> dict[str, dict]:
    pipe = manifest.get("pipeline")
    if not pipe:
        raise ValueError("missing [pipeline] section in manifest")
    sources = {s["id"]: s for s in manifest.get("font_sources", [])}
    if not sources:
        raise ValueError("missing [[font_sources]] entries in manifest")
    fonts = manifest.get("fonts", [])
    if not fonts:
        raise ValueError("missing [[fonts]] entries in manifest")
    for f in fonts:
        src_id = f.get("source")
        if src_id not in sources:
            raise ValueError(f"font {f.get('name')} references unknown source `{src_id}`")
        fb_id = f.get("fallback_source")
        if fb_id and fb_id not in sources:
            raise ValueError(
                f"font {f.get('name')} references unknown fallback_source `{fb_id}`"
            )
        bpp = f.get("bpp")
        if bpp not in (1, 2, 4, 8):
            raise ValueError(f"font {f.get('name')} has invalid bpp={bpp} (expected 1|2|4|8)")
        if f.get("bitmap_strike") and bpp != 1:
            raise ValueError(
                f"font {f.get('name')} sets bitmap_strike=true which requires bpp=1"
            )
    return sources


def verify_licenses(manifest: dict, sources: dict[str, dict]) -> list[str]:
    pipe = manifest["pipeline"]
    lic_dir = ROOT / pipe["license_dir"]
    if not lic_dir.is_dir():
        raise FileNotFoundError(f"license directory not found: {lic_dir}")

    declared: set[Path] = set()
    checked: list[str] = []
    for src_id, src in sources.items():
        if not src.get("license"):
            raise ValueError(f"font_source `{src_id}` is missing `license` field")
        for rel in src.get("license_files", []):
            p = (lic_dir / rel).resolve()
            if not p.is_file() or p.stat().st_size == 0:
                raise FileNotFoundError(
                    f"missing or empty license file for `{src_id}`: {p}"
                )
            declared.add(p)
            digest = hashlib.sha256(p.read_bytes()).hexdigest()[:12]
            checked.append(f"{rel} ({src['license']}, sha256:{digest})")

    actual = {p.resolve() for p in lic_dir.rglob("*") if p.is_file()}
    untracked = sorted(str(p.relative_to(lic_dir)) for p in actual - declared)
    if untracked:
        raise ValueError(
            f"untracked license files in {lic_dir} not declared in manifest: {untracked}"
        )

    mio_ui_build = ROOT / "tools" / "mio-ui" / "build.rs"
    if mio_ui_build.is_file():
        build_txt = mio_ui_build.read_text(encoding="utf-8")
        if "crates/mio-embedded/font-licenses" not in build_txt:
            raise ValueError(
                "tools/mio-ui/build.rs must bundle `crates/mio-embedded/font-licenses`"
            )

    return checked


def parse_cpui_icons(icon_lib: Path) -> list[str]:
    text = icon_lib.read_text(encoding="utf-8")
    if "static ITEMS: [Shape; LEN]" not in text:
        raise ValueError(
            f"{icon_lib} does not emit per-icon `static ITEMS: [Shape; LEN]` slices"
        )
    m = re.search(r"^icons!\s*\{(.*?)^\}", text, re.MULTILINE | re.DOTALL)
    if not m:
        raise ValueError(f"could not locate `icons! {{ ... }}` block in {icon_lib}")
    # Strip // comments before matching `Name {`
    body = "\n".join(line.split("//", 1)[0] for line in m.group(1).splitlines())
    return re.findall(r"(?m)^\s*([A-Z][A-Za-z0-9_]*)\s*\{", body)


def analyze_icons(manifest: dict, include_tests: bool = False) -> dict:
    pipe = manifest["pipeline"]
    icon_lib = ROOT / pipe["icon_crate"]
    defined = parse_cpui_icons(icon_lib)
    defined_set = set(defined)

    scan_dirs = list(pipe["icon_scan_dirs"])
    if include_tests:
        scan_dirs.append("crates/mio-embedded/tests")

    used_by_file: dict[str, list[str]] = {}
    used_set: set[str] = set(manifest.get("icons", {}).get("keep_extra", []))
    unknown: list[tuple[str, str]] = []

    pattern = re.compile(r"\bIconName::([A-Z][A-Za-z0-9_]*)\b")
    for path in walk_rust_files(scan_dirs, set()):
        matches = sorted(set(pattern.findall(path.read_text(encoding="utf-8"))))
        if not matches:
            continue
        rel = str(path.relative_to(ROOT))
        used_by_file[rel] = matches
        for name in matches:
            if name not in defined_set:
                unknown.append((rel, name))
            else:
                used_set.add(name)

    if unknown:
        raise ValueError(f"unknown IconName variants referenced: {unknown}")

    used_sorted = sorted(used_set)
    pruned = sorted(defined_set - used_set)
    return {
        "pruning_strategy": manifest.get("icons", {}).get(
            "pruning_strategy", "per-icon-static-slice-gc-sections"
        ),
        "total_defined": len(defined),
        "used_count": len(used_sorted),
        "pruned_count": len(pruned),
        "used_icons": used_sorted,
        "used_by_file": used_by_file,
    }


def resolve_font_file(source: dict) -> Path | None:
    env_var = source.get("env_var")
    if env_var and os.environ.get(env_var):
        candidate = Path(os.environ[env_var]).expanduser()
        if candidate.is_file():
            return candidate

    filename = source["filename"]
    for raw_dir in source.get("search_paths", []):
        base = Path(raw_dir).expanduser()
        direct = base / filename
        if direct.is_file():
            return direct
        if base.is_dir():
            for hit in base.rglob(filename):
                if hit.is_file():
                    return hit
    return None


def build_fontconv_cmd(
    font_cfg: dict,
    sources: dict[str, dict],
    font_path: Path,
    fallback_path: Path | None,
    chars_file: Path,
    out_path: Path,
) -> list[str]:
    cmd = [
        "cargo",
        "run",
        "--release",
        "--locked",
        "-p",
        "cpui-fontconv",
        "--",
        "--font",
        str(font_path),
        "--size",
        str(font_cfg["size"]),
        "--bpp",
        str(font_cfg["bpp"]),
        "--name",
        font_cfg["name"],
    ]
    if "face_index" in font_cfg:
        cmd.extend(["--face-index", str(font_cfg["face_index"])])
    if font_cfg.get("bitmap_strike"):
        cmd.append("--bitmap-strike")
    if fallback_path is not None:
        cmd.extend(["--fallback-font", str(fallback_path)])
    if font_cfg.get("ascii", True):
        cmd.append("--ascii")
    cmd.extend(["--chars-file", str(chars_file), "--out", str(out_path)])
    if font_cfg.get("append"):
        cmd.append("--append")
    return cmd


def cmd_check(manifest: dict, sources: dict[str, dict], with_tests: bool) -> int:
    licenses = verify_licenses(manifest, sources)
    print(f"[asset-pipeline] Licenses OK ({len(licenses)} verified):")
    for item in licenses:
        print(f"  - {item}")

    charset = extract_charset(manifest)
    print(f"[asset-pipeline] Extracted {len(charset)} unique CJK/symbol chars from workspace")

    out_rust = ROOT / manifest["pipeline"]["output_rust"]
    if not out_rust.is_file():
        raise FileNotFoundError(f"missing generated font file: {out_rust}")
    out_text = out_rust.read_text(encoding="utf-8")
    for f in manifest["fonts"]:
        needle = f"pub static {f['name']}: PackedFont"
        if needle not in out_text:
            raise ValueError(f"{out_rust} is missing `{needle}`")
    print(
        f"[asset-pipeline] Font statics OK in {out_rust.relative_to(ROOT)}: "
        + ", ".join(f["name"] for f in manifest["fonts"])
    )

    icon_info = analyze_icons(manifest)
    print(
        f"[asset-pipeline] Icons OK ({icon_info['pruning_strategy']}): "
        f"{icon_info['used_count']}/{icon_info['total_defined']} used in production, "
        f"{icon_info['pruned_count']} pruned by --gc-sections + LTO"
    )

    if with_tests:
        for cmd in (
            ["cargo", "build", "--locked", "-p", "cpui-fontconv"],
            ["cargo", "test", "--locked", "-p", "mio-embedded", "--test", "cjk_glyph_coverage"],
        ):
            print(f"[asset-pipeline] Running: {' '.join(cmd)}")
            subprocess.run(cmd, cwd=ROOT, check=True)
    return 0


def cmd_generate_fonts(
    manifest: dict, sources: dict[str, dict], dry_run: bool, out_override: str | None
) -> int:
    verify_licenses(manifest, sources)
    charset = extract_charset(manifest)
    out_path = Path(out_override) if out_override else (ROOT / manifest["pipeline"]["output_rust"])

    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", suffix=".txt", prefix="mio-chars-", delete=False
    ) as tf:
        tf.write("".join(charset))
        chars_file = Path(tf.name)

    try:
        missing: list[str] = []
        cmds: list[list[str]] = []
        for f in manifest["fonts"]:
            src = sources[f["source"]]
            resolved = resolve_font_file(src)
            if resolved is None:
                if dry_run:
                    resolved = Path(f"<{src['env_var'] or src['filename']}>")
                else:
                    missing.append(
                        f"  - {src['id']}: expected `{src['filename']}` "
                        f"(set {src.get('env_var', 'N/A')} or download from {src['upstream']})"
                    )
                    continue

            fb_path: Path | None = None
            if f.get("fallback_source"):
                fb_src = sources[f["fallback_source"]]
                fb_path = resolve_font_file(fb_src)
                if fb_path is None and dry_run:
                    fb_path = Path(f"<{fb_src['env_var'] or fb_src['filename']}>")

            cmds.append(build_fontconv_cmd(f, sources, resolved, fb_path, chars_file, out_path))

        if missing:
            print("[asset-pipeline] Missing local font source file(s):", file=sys.stderr)
            for m in missing:
                print(m, file=sys.stderr)
            return 1

        for cmd in cmds:
            print(f"[asset-pipeline] {'(dry-run) ' if dry_run else ''}Running: {' '.join(cmd)}")
            if not dry_run:
                subprocess.run(cmd, cwd=ROOT, check=True)

        if not dry_run and out_override is None:
            subprocess.run(
                ["cargo", "test", "--locked", "-p", "mio-embedded", "--test", "cjk_glyph_coverage"],
                cwd=ROOT,
                check=True,
            )
    finally:
        chars_file.unlink(missing_ok=True)
    return 0


def cmd_prune_icons(manifest: dict, include_tests: bool, out_json: str | None) -> int:
    info = analyze_icons(manifest, include_tests=include_tests)
    if out_json:
        Path(out_json).write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")
        print(f"[asset-pipeline] Wrote icon pruning report to {out_json}")
    else:
        print(json.dumps(info, indent=2))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Mio reproducible font & icon asset pipeline")
    parser.add_argument(
        "--manifest",
        default=str(DEFAULT_MANIFEST),
        help="Path to declarative assets.toml manifest",
    )
    sub = parser.add_subparsers(dest="command")

    p_check = sub.add_parser("check", help="Verify licenses, font statics, and icon pruning")
    p_check.add_argument("--with-tests", action="store_true", help="Also build cpui-fontconv & run cjk_glyph_coverage")

    p_gen = sub.add_parser("generate-fonts", help="Regenerate cjk_fonts.rs via cpui-fontconv")
    p_gen.add_argument("--dry-run", action="store_true", help="Print cpui-fontconv commands without executing")
    p_gen.add_argument("--out", default=None, help="Override output Rust file path")

    p_icons = sub.add_parser("prune-icons", help="Report used vs pruned cpui-icons variants")
    p_icons.add_argument("--include-tests", action="store_true", help="Include test files in icon scan")
    p_icons.add_argument("--out", default=None, help="Write JSON report to path")

    args = parser.parse_args()
    manifest = tomllib.loads(Path(args.manifest).read_text(encoding="utf-8"))
    sources = validate_manifest(manifest)

    cmd = args.command or "check"
    if cmd == "check":
        return cmd_check(manifest, sources, getattr(args, "with_tests", False))
    if cmd == "generate-fonts":
        return cmd_generate_fonts(manifest, sources, args.dry_run, args.out)
    if cmd == "prune-icons":
        return cmd_prune_icons(manifest, args.include_tests, args.out)
    parser.print_help()
    return 2


if __name__ == "__main__":
    sys.exit(main())
