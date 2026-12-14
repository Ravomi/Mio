# cpui-embedded

非官方 CPUI 嵌入式移植，独立于 RavomIO，直接使用 Cargo。核心 crate 默认 `#![no_std]`、零堆分配，面向**纯 CPU 直接渲染**，一套即时模式（Immediate-Mode）UI 代码同时覆盖：

- **u8g2 级极小单色屏 MCU**（`Mono1` 1-bit 垂直字节分页缓冲，`PageIter` + `MonoPageBuffer`，128×64 OLED 仅需 128 B 栈缓冲，支持 `thumbv7m-none-eabi` / `riscv32imc-unknown-none-elf`）
- **彩屏 SPI TFT MCU**（`Rgb565` 条带缓冲，`StripIter` + `StripBuffer<Rgb565>`，284×240 ST7789 4 行单缓冲仅需 2272 B）
- **Linux MPU**（可选 `linux-fb` feature：零第三方依赖的 `/dev/fb0` 脏区直写 + `evdev` 原始事件解码，免 X11/Wayland，支持 `aarch64-unknown-linux-musl`）
- **桌面电脑**（`Xrgb8888` 像素格式 + 同一套 `Ui` 代码直接预览与内存回放校验）

## 模块结构

- `src/geometry.rs`：移植自 cpui-render 0.3.0 (`6987c46fff839ce23111bcb3754d167e0b4d6978`, `crates/cpui-render/src/geometry.rs`)，保留 `Rect`/`Corners`，以 `libm` 处理 `no_std` 取整。见 LICENSE、NOTICE。
- `src/pixel.rs`：统一 `Color` 与 `Pixel` Trait（`Mono1` / `Rgb565` / `Xrgb8888`）。
- `src/damage.rs`：零堆分配固定容量脏矩形队列 `DamageList<N>`（自动合并与满容退化），以及 `StripIter`（按行数或像素预算切条带）和 `PageIter`（u8g2/SSD1306 8 行分页）。
- `src/surface.rs`：统一 `Canvas` Trait、`StripBuffer<P>` 与 `MonoPageBuffer`。
- `src/font.rs`：内置 5×7 ASCII 点阵字库 `FONT_5X7`（475 B Flash）。
- `src/render.rs`：`DisplaySink<P>`、`MonoPageSink` 以及脏区驱动的 `render_strips` / `render_mono_pages`（空闲帧 0 绘制、0 字节传输）。
- `src/ui.rs`：CPUI 风格 `#![no_std]` 即时模式布局与控件（`Style` 链式样式、`col`/`row`/`label`/`bar`/`bar_framed`/`button`/`list` 及焦点/指针输入）。
- `src/linux_fb.rs`（`feature = "linux-fb"`）：Linux `/dev/fbN` 脏区输出与 `evdev` `input_event` 解码。
- `examples/preview.rs`（`feature = "std"`）：同一份 UI 代码同时渲染 128×64 OLED、284×240 ST7789、480×320 MPU/桌面三端预览图并输出字节统计。

`IRect::bar_damage` 仅适合位置和样式固定的不透明直角进度条；首次绘制、移动或换色必须另行刷新。

## 构建与验证

```sh
cargo test --locked --release
cargo test --locked --release --features linux-fb
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --features linux-fb -- -D warnings
cargo run --locked --release --features std --example preview

# MCU (STM32F103 Cortex-M3 & ESP32-C3 / CH32 RISC-V)
cargo build --locked --release --target thumbv7m-none-eabi
cargo build --locked --release --target riscv32imc-unknown-none-elf

# Linux MPU (ARM64 static musl, /dev/fb0)
cargo build --locked --release --features linux-fb --target aarch64-unknown-linux-musl
```

## 性能目标：在 CATCAT 上与 LVGL 对测（板级实测待完成）

- ESP32-C3 同一块板，固定 CPU 频率，ST7789 284×240，RGB565，20 MHz SPI，统一阻塞驱动，单缓冲 4 行（2272 字节）。两边均允许局部刷新。记录 LVGL 精确版本、lv_conf.h、两边工具链、优化参数、代码提交和板级设置。
- 分别测静止、252×32 进度条每次增减 1 px、相同字形的文本更新、列表滚动、整屏切换。使用相同事件序列，先回放到内存检查每帧输出一致。每场景预热 100 次，再采集 1000 次，交替运行 5 轮。静止场景单独统计 60 秒空闲 CPU 和总线写入。
- 报告事件注入到最后一笔 SPI 完成的 P50/P95/P99，拆分 CPU 绘制与传输，记录传输字节、固件 Flash、峰值 RAM（静态区、堆、栈）。这不是光学显示延迟。
- 首个目标：进度条场景 P95 比 LVGL 低至少 20%，峰值 RAM 不增加；所有场景单独公布，不以单项推断全面领先。

当前已完成内存回放帧一致性验证（见 `tests/render_equivalence.rs`）：ST7789 284×240 RGB565 4 行单缓冲（2272 B）整屏传输 136320 B（60 strips），252×32 进度条 ±1 px 增量刷新传输 64 B（1 flush），静止帧 0 B；128×64 OLED 分页（128 B 缓冲）整屏 1024 B、静止帧 0 B。板级 SPI 驱动与 LVGL 真机对测尚未进行。
