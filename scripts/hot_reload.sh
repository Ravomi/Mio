#!/usr/bin/env bash
# Live Linux Desktop Simulator + Optional STM32C532 Hardware-in-the-Loop Hot-Reload Runner.
#
# Usage:
#   ./scripts/hot_reload.sh                     # Desktop simulator + watch live_ui.cfg & Rust sources
#   ./scripts/hot_reload.sh /dev/ttyACM0        # Also live-sync UI state to physical STM32C532 1.3" OLED!

set -euo pipefail
cd "$(dirname "$0")/.."

SERIAL_ARG=()
if [[ $# -ge 1 && -e "$1" ]]; then
    SERIAL_ARG=(--sync-serial "$1")
fi

snapshot_sources() {
    stat -c '%Y:%n' \
        Cargo.toml \
        crates/cpui-embedded/Cargo.toml \
        crates/cpui-embedded/src/*.rs \
        crates/cpui-embedded/examples/simulator.rs 2>/dev/null | sha256sum
}

LAST_HASH=""
SIM_PID=""

cleanup() {
    if [[ -n "$SIM_PID" ]] && kill -0 "$SIM_PID" 2>/dev/null; then
        kill "$SIM_PID" 2>/dev/null || true
    fi
}
trap cleanup EXIT INT TERM

echo "[hot-reload] Tip: edit crates/cpui-embedded/examples/live_ui.cfg for 0ms instant hot-reload,"
echo "[hot-reload]      or edit crates/cpui-embedded/src/*.rs for auto-rebuild."

while true; do
    CUR_HASH="$(snapshot_sources)"
    if [[ "$CUR_HASH" != "$LAST_HASH" ]]; then
        if cargo build --release -p cpui-embedded --features os --example simulator; then
            cleanup
            ./target/release/examples/simulator "${SERIAL_ARG[@]}" &
            SIM_PID=$!
            LAST_HASH="$CUR_HASH"
        fi
    fi
    if [[ -n "$SIM_PID" ]] && ! kill -0 "$SIM_PID" 2>/dev/null; then
        echo "[hot-reload] Simulator window closed by user."
        exit 0
    fi
    sleep 0.4
done
