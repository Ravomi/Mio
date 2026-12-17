//! Verifies the declarative font & icon asset pipeline (`scripts/assets.toml`) and license
//! inventory under `crates/mio-embedded/font-licenses/`.

use std::path::Path;
use std::process::Command;

#[test]
fn font_licenses_and_asset_pipeline_manifest_are_valid() {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = crate_dir.join("../..");

    for rel in [
        "scripts/assets.toml",
        "scripts/asset_pipeline.py",
        "scripts/asset_pipeline.sh",
        "crates/mio-embedded/font-licenses/fusion-pixel-font/OFL.txt",
        "crates/mio-embedded/font-licenses/fusion-pixel-font/LICENSES/ark-pixel/OFL.txt",
        "crates/mio-embedded/font-licenses/fusion-pixel-font/LICENSES/cubic-11/OFL.txt",
        "crates/mio-embedded/font-licenses/fusion-pixel-font/LICENSES/galmuri/LICENSE.txt",
    ] {
        let p = repo_root.join(rel);
        assert!(p.is_file(), "missing required asset pipeline file: {}", p.display());
        let meta = std::fs::metadata(&p).expect("stat asset file");
        assert!(meta.len() > 0, "empty asset pipeline file: {}", p.display());
    }

    let script = repo_root.join("scripts/asset_pipeline.sh");
    let check = Command::new("bash").arg(&script).arg("check").output();
    if let Ok(out) = check {
        assert!(
            out.status.success(),
            "asset_pipeline.sh check failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let dry_run = Command::new("bash")
        .arg(&script)
        .args(["generate-fonts", "--dry-run"])
        .output()
        .expect("run asset_pipeline.sh generate-fonts --dry-run");
    assert!(
        dry_run.status.success(),
        "generate-fonts --dry-run failed: {}",
        String::from_utf8_lossy(&dry_run.stderr)
    );
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(dry_stdout.contains("--bitmap-strike"), "expected --bitmap-strike in dry-run");
    assert!(dry_stdout.contains("--fallback-font"), "expected --fallback-font in dry-run");
    assert!(dry_stdout.contains("FONT_CJK_12_1BPP"), "expected FONT_CJK_12_1BPP in dry-run");
    assert!(dry_stdout.contains("FONT_CJK_15_4BPP"), "expected FONT_CJK_15_4BPP in dry-run");
    assert!(dry_stdout.contains("FONT_CJK_20_4BPP"), "expected FONT_CJK_20_4BPP in dry-run");

    let icons = Command::new("bash")
        .arg(&script)
        .arg("prune-icons")
        .output()
        .expect("run asset_pipeline.sh prune-icons");
    assert!(
        icons.status.success(),
        "prune-icons failed: {}",
        String::from_utf8_lossy(&icons.stderr)
    );
    let icons_stdout = String::from_utf8_lossy(&icons.stdout);
    assert!(
        icons_stdout.contains("per-icon-static-slice-gc-sections"),
        "expected pruning strategy in prune-icons output"
    );
}
