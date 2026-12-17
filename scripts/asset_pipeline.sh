#!/usr/bin/env bash
# Reproducible Font & Icon Asset Pipeline for Mio (aligned with RavomIO G1).
#
# Usage:
#   ./scripts/asset_pipeline.sh                       # Verify licenses, charset, cjk_fonts.rs, and cpui-icons pruning
#   ./scripts/asset_pipeline.sh check --with-tests    # Also build cpui-fontconv and run cjk_glyph_coverage
#   ./scripts/asset_pipeline.sh generate-fonts        # Regenerate crates/mio-embedded/src/cjk_fonts.rs
#   ./scripts/asset_pipeline.sh generate-fonts --dry-run
#   ./scripts/asset_pipeline.sh prune-icons           # Print JSON report of used vs pruned cpui-icons

set -euo pipefail
cd "$(dirname "$0")/.."

exec python3 scripts/asset_pipeline.py "$@"
