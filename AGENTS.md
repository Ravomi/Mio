# AGENTS.md

Repository instructions for human contributors and AI coding agents working in **Mio**.

## Architecture & Scope

- `crates/mio-embedded`: `#![no_std]`, zero-heap embedded UI engine (core geometry, dirty rects, strip/page surfaces, `Animator`, Q16 fixed-point motion, `Frame` replay, `cpui-icons` rasterizer, 27 widgets, PAL/drivers).
- `crates/cpui-icons`: `#![no_std]`, zero-dependency vector icon library (298 icons, per-icon static slices for `--gc-sections` / LTO).
- `tools/mio-ui`: Standalone host CLI (`new`, `check`, `replay`, `preview`).
- `tools/cpui-fontconv`: Offline TTF/OTF/TTC to `#![no_std]` `PackedFont` converter.
- `firmware/stm32c532-oled` & `firmware/riscv32-qemu`: Bare-metal verification firmware (excluded from root workspace `members`; build from each firmware directory).
- `crates/cpui*`: Upstream CPUI `v0.3.0` desktop reference crates. Do not modify unless explicitly requested.

## Hard Constraints

1. **Zero-heap & `#![no_std]`**: Keep `crates/mio-embedded` (default features) and `crates/cpui-icons` strictly `#![no_std]` with zero heap allocation.
2. **Safety**: Workspace lints set `unsafe_code = "deny"` in `Cargo.toml`.
3. **No unverified claims**: Only report tests, firmware builds, or benchmarks as passing after running them on the final code.
4. **Licensing & Trademarks**: Respect `LICENSE`, `NOTICE`, and `TRADEMARKS.md` (Apache-2.0; do not use `CPUI` trademark for crates.io publication).

## Local Verification Commands

Run the relevant checks after edits (from repo root):

```sh
# Core tests (unit, integration, doctests)
cargo test --locked -p mio-embedded --all-features
cargo test --locked -p cpui-icons --all-features
cargo test --locked -p mio-ui

# Strict Clippy
cargo clippy --locked -p mio-embedded -p cpui-fontconv -p mio-ui --all-targets --all-features -- -D warnings

# Cross-target checks
cargo check --locked -p mio-embedded --features "embedded,defmt" --target thumbv7m-none-eabi
cargo check --locked -p mio-embedded --features "embedded,defmt" --target thumbv8m.main-none-eabi
cargo check --locked -p mio-embedded --features "embedded,defmt" --target riscv32imc-unknown-none-elf
cargo check --locked -p mio-embedded --features linux-fb --target aarch64-unknown-linux-musl

# Bare-metal firmware builds
(cd firmware/stm32c532-oled && cargo build --release)
(cd firmware/riscv32-qemu && cargo build --release)
```

## GitHub Issue -> Branch/Worktree -> PR Workflow

1. **Pick up an Issue**: Read requirements and acceptance criteria via `gh issue view <number>`, and check `gh pr list --state open` for overlapping work.
2. **Isolate**: Create a dedicated branch (`<type>/issue-<number>-<short-slug>`) or `git worktree` from `main`.
3. **Verify & Commit**: Run tests/clippy + `git diff --check`, then stage only task-related files for an atomic local commit.
4. **Push & PR**: Only push or open a PR when explicitly requested. Link the Issue with `Closes #<number>` (if fully resolved with no overlapping open PR) or `Refs #<number>`.
