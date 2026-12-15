# cpui-embedded

非官方 [CPUI](https://cpui.io/zh-cn/) 嵌入式与跨端移植，独立于 RavomIO，直接使用 Cargo。核心 crate 默认 `#![no_std]`、**零堆分配（0 Heap）**、核心层零平台 `#[cfg]`，面向**纯 CPU 直接渲染**，通过加法式 Cargo Features 与 `Pal` 抽象层让同一套即时模式（Immediate-Mode）组件代码同时覆盖：

- **u8g2 级极小单色屏 MCU**（`Mono1` 1-bit 垂直字节分页缓冲，`PageIter` + `MonoPageBuffer`，128×64 SSD1306 / SH1106 / CH1116 OLED 仅需 **128 B 栈缓冲**，支持 `thumbv7m-none-eabi` / `thumbv8m.main-none-eabi` / `riscv32imc-unknown-none-elf`）
- **彩屏 SPI TFT MCU**（`Rgb565` 条带缓冲，`StripIter` + `StripBuffer<Rgb565>`，284×240 ST7789 4 行单缓冲仅需 **2,272 B 栈缓冲**）
- **Linux MPU**（`feature = "linux-fb"`：零第三方依赖的 `/dev/fb0` 脏区直写 + `evdev` 触摸/按键解码 `EvdevMapper`，免 X11/Wayland，支持树莓派等 `aarch64-unknown-linux-musl`）
- **桌面 OS 实时仿真宿主**（`feature = "os"`：`winit` + `softbuffer` 原生窗口 `OsPal`，支持三端分辨率一键热切换、脏矩形线框透视、`examples/live_ui.cfg` 零重编译热更新，以及 `--sync-serial /dev/ttyACM0` 与真实开发板联机实时同步）

> **开源协议与商标声明**：本项目基于 Apache-2.0 协议开源（见 `LICENSE`、`NOTICE`）；几何取整移植自 `cpui-render 0.3.0`。注意 Apache-2.0 不授予 `CPUI` 名称或 Logo 的商标许可（见 `NOTICE`），公开发布至 crates.io 前请使用独立包名（当前 `publish = false`）。

## Cargo Features 设计（纯加法语义，零 Workspace 冲突）

Cargo feature 采用纯加法能力开关（核心默认 `default = []` 即 `#![no_std]`），避免 `compile_error!` 互斥写法在多包 Workspace 下因 Feature Unification 报错：

| Feature | 作用与适用端 | 第三方依赖 |
| :--- | :--- | :--- |
| *(无 / 默认)* | `#![no_std]` 零堆核心（几何、脏矩形、条带/分页表面、5×7 字库、零 `core::fmt` 文本、PAL Trait、18 种 CPUI 组件） | `libm` |
| `embedded` | `embedded-hal` 1.0 硬件驱动（`St7789` SPI、`Ssd1306I2c`/`Ssd1306Spi` 含 SH1106/CH1116、`BitBangI2c`、`GpioKeypad`） | `embedded-hal` |
| `defmt` | 为核心几何、像素、帧统计与错误枚举派生 `defmt::Format` 裸机日志 | `defmt` |
| `std` | 为自定义错误枚举补充 `std::error::Error` 实现 | 无 |
| `linux-fb` | Linux MPU `/dev/fb0` 脏区输出 + `evdev` 输入映射 | 无（纯 `std`） |
| `os` | 桌面窗口仿真宿主 `OsPal` / `OsFramebuffer` + PNG 截图导出 | `winit`, `softbuffer` |

下游调用写法：

```toml
# 裸机端（STM32 / ESP32-C3 / CH32）
cpui-embedded = { path = "...", default-features = false, features = ["embedded"] }

# Linux MPU（树莓派 /dev/fb0）
cpui-embedded = { path = "...", default-features = false, features = ["linux-fb"] }

# 桌面开发仿真宿主
cpui-embedded = { path = "...", default-features = false, features = ["os"] }
```

## 已移植的 `#![no_std]` CPUI 组件库（`src/ui.rs`）

为什么不能直接 `cargo add cpui` 到单片机：上游桌面版 `cpui 0.3.0` 强依赖 `std`、`winit`、`accesskit`、`icu_segmenter` 字典表与整屏 ARGB8888 矢量字体光栅缓冲。`cpui-embedded` 将 [CPUI 组件体系](https://cpui.io/zh-cn/components/) 重写为零堆分配、条带/分页直绘实现（未使用组件在 LTO 下自动裁剪为 0 字节）：

- **布局与容器**：`App`、`Style::column()` / `Style::row()`（链式 `.p().px().py().gap().w().h().bg().border().fg().rounded()`）、`container`、`col`、`row`、`card`、`divider`、`spacer`
- **排版与反馈**：`heading`、`label`、`muted`、`badge`（`Tone`）、`kbd`、`alert`、`progress`、`bar`、`bar_framed`、`spinner`、`steps`
- **表单与交互**：`button`、`button_variant`（`Primary` / `Secondary` / `Outline` / `Ghost` / `Danger`）、`toggle`、`switch`、`checkbox`、`radio`、`tabs`、`segmented`、`slider`、`number_input`
- **数据与自定义绘制**：虚拟化滚动 `list`、`table`、条带裁剪 `canvas_area`
- **零 `core::fmt` 动态文本**（`src/text.rs`）：`FixedText<N>` 在栈上直接格式化整数、定点数（`42.5`）与十六进制，避免引入 `core::fmt` 造成的 4–10 KB Flash 膨胀。

`IRect::bar_damage` 仅适合位置和样式固定的不透明直角进度条；首次绘制、移动或换色必须另行刷新。

## 桌面 Linux 实时仿真、热更新与真机联调

```sh
# 1. 启动 Linux 桌面多端交互仿真器（窗口内按 1=128x64 OLED, 2=284x240 ST7789, 3=480x320 Desktop, D=脏矩形透视）
cargo run --locked --release --features os --example simulator

# 2. 桌面 + STM32C532 真机串口实时热同步（修改 examples/live_ui.cfg 保存即 0ms 同时热更新桌面窗口与手头 1.3" OLED！）
cargo run --locked --release --features os --example simulator -- --sync-serial /dev/ttyACM0

# 3. 源码 + 配置双监听自动热重载脚本
./scripts/hot_reload.sh /dev/ttyACM0
```

## 真机与 QEMU 裸机实测数据

### 1. 波特律动 STM32C532CCT6（Cortex-M33 @ 144 MHz + ICACHE）+ 1.3 寸 OLED（CH1116/SH1106 I2C）

固件位于 `firmware/stm32c532-oled`（包含 3 个标签页完整 CPUI 组件演示、板载微秒级帧率基准测试与串口热同步）：

- **接线注意**：律动小板 `H2`（`BOOT-PH2`）经板载 `C11 (0.47μF) + Q1 (MMBT3904T)` 硬件耦合至 `NRST` 复位脚，不可接 `SCL` 时钟；推荐 `GND -> GND`、`VCC -> 3V3`、`SDA -> PB2`、**`SCL -> PA7`**、`UP -> PB10`、`DN -> PB1`、`OK -> PB0`（固件支持多引脚组合热插拔自动探测）。
- **资源占用**：RAM 页缓冲 **128 B**（栈）、静态 `.data + .bss` 仅 **4 B / 64 KB**（0 Heap）；开启 `-O3` + LTO 完整演示固件 Flash 为 **44.86 KB / 256 KB**（`-Oz` 基础版 **16.75 KB**）。
- **板级端到端实测极限帧率**（CPU 绘制 + I2C 总线传输至最后一字节 ACK 完成）：

| I2C 速率档位 | 整屏 UI 重绘 (`1,024 B`, 8 页) | 单行状态文本 (`96 B`) | 进度条 `±1 px` 增量 (`2 B`) | 静止帧 (`0 B`) |
| :--- | :--- | :--- | :--- | :--- |
| **400 kHz 标准 Fast-Mode** | **29 FPS** (`33.6 ms`) | **154 FPS** | **1,511 FPS** (`661 μs`) | 0 总线传输 |
| **Max Zero-NACK Turbo (`half=100ns`)** | **94 FPS** (`10.5 ms`) | **487 FPS** | **3,358 FPS** (`297 μs`) | 0 总线传输 |

### 2. RISC-V32（`riscv32imc-unknown-none-elf`，ESP32-C3 / CH32 同架构）QEMU 裸机实测

固件位于 `firmware/riscv32-qemu`，同时实例化 `St7789`（284×240 RGB565，4 行 **2,272 B** 栈缓冲）与 `Ssd1306I2c`（128×64 SH1106，**128 B** 栈缓冲）及多项 CPUI 组件：

- **链接后 `.elf` 体积（`-Oz` + LTO）**：`.text + .rodata` = **15,586 B（15.22 KB）**，`.data` = **0 B**，`.bss` = **0 B**，**0 Heap**。
- **`qemu-system-riscv32` 裸机运行校验**：ST7789 整屏传输 `136,320 B`（60 strips）、进度条 `±1 px` 局部刷新传输 **`64 B`**（1 flush）、静止帧 **`0 B`**；SH1106 整屏 `1,024 B`。

## 构建与全量测试命令

```sh
# 单元测试、集成测试与文档测试（覆盖默认 no_std、embedded+defmt、linux-fb、os 全特性并集）
cargo test --locked --release
cargo test --locked --release --features "embedded,defmt"
cargo test --locked --release --features linux-fb
cargo test --locked --release --all-features

# Clippy 严格零警告检查
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --all-targets --all-features -- -D warnings

# 跨架构交叉编译（Cortex-M3 / Cortex-M33 / RISC-V32 / ARM64 Linux musl）
cargo build --locked --release --features "embedded,defmt" --target thumbv7m-none-eabi
cargo build --locked --release --features "embedded,defmt" --target thumbv8m.main-none-eabi
cargo build --locked --release --features "embedded,defmt" --target riscv32imc-unknown-none-elf
cargo build --locked --release --features linux-fb --target aarch64-unknown-linux-musl

# 裸机固件构建与 RISC-V32 QEMU 实机执行
cargo build --release --manifest-path firmware/stm32c532-oled/Cargo.toml --target thumbv8m.main-none-eabi
cargo build --release --manifest-path firmware/riscv32-qemu/Cargo.toml --target riscv32imc-unknown-none-elf
qemu-system-riscv32 -machine virt -bios none -nographic \
  -kernel firmware/riscv32-qemu/target/riscv32imc-unknown-none-elf/release/cpui-riscv32-qemu
```

## 后续目标：在 CATCAT（ESP32-C3 + ST7789）上与 LVGL 真机对测

当前已完成 `St7789` SPI `embedded-hal` 驱动、QEMU RISC-V32 裸机验证及内存回放帧一致性验证（`tests/render_equivalence.rs`、`tests/pal_hal_components.rs`）；待在 ESP32-C3 + ST7789 284×240 20 MHz SPI 板上与 LVGL 进行相同事件序列 P50/P95/P99 对测。
