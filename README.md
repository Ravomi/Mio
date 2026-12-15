# cpui-embedded

自维护的 [CPUI](https://cpui.io/zh-cn/)（`v0.3.0`, Apache-2.0）**嵌入式与跨端融合 Cargo Workspace**（“嵌入式 Qt 前端”）：仓库内同时融合上游 `cpui`、`cpui-render`、`cpui-icons`、`cpui-desktop`、`cpui-notify`、`cpui-test` 与专为裸机 MCU / Linux MPU 打造的 `#![no_std]` **零堆分配（0 Heap）** 引擎 `crates/cpui-embedded`。

核心层零平台 `#[cfg]`，面向**纯 CPU 分页/条带直绘 + 零堆动画引擎 + 脏矩形局部刷新**，同一套即时模式（Immediate-Mode）组件与动画代码同时覆盖：

- **u8g2 级极小单色屏 MCU**（`Mono1` 1-bit 垂直字节分页缓冲，`PageIter` + `MonoPageBuffer`，128×64 SSD1306 / SH1106 / CH1116 OLED 仅需 **128 B 栈缓冲**，支持 `thumbv7m-none-eabi` / `thumbv8m.main-none-eabi` / `riscv32imc-unknown-none-elf`）
- **彩屏 SPI TFT MCU**（`Rgb565` 条带缓冲，`StripIter` + `StripBuffer<Rgb565>`，284×240 ST7789 4 行单缓冲仅需 **2,272 B 栈缓冲**）
- **Linux MPU**（`feature = "linux-fb"`：零第三方依赖的 `/dev/fb0` 脏区直写 + `evdev` 触摸/按键解码 `EvdevMapper`，免 X11/Wayland，支持树莓派等 `aarch64-unknown-linux-musl`）
- **桌面 OS 实时仿真宿主**（`feature = "os"`：`winit` + `softbuffer` 原生窗口 `OsPal`，支持三端分辨率一键热切换、`D` 键脏矩形线框透视、`crates/cpui-embedded/examples/live_ui.cfg` 零重编译热更新，以及 `--sync-serial /dev/ttyACM0` 与真实开发板联机实时同步）

> **开源协议与商标声明**：本项目基于 Apache-2.0 协议开源（见 `LICENSE`、`NOTICE`、`TRADEMARKS.md`）。Apache-2.0 不授予 `CPUI` 名称或 Logo 的商标许可，公开发布至 crates.io 前请使用独立包名。

## Workspace 目录结构

| 路径 | 说明 |
| :--- | :--- |
| `crates/cpui-embedded` | `#![no_std]` 零堆核心引擎：几何、脏矩形、条带/分页/裁剪表面、零堆动画器 `Animator`、`cpui-icons` 矢量光栅化、27 种嵌入式动画 UI 组件、PAL 与驱动 |
| `crates/cpui-icons` | `#![no_std]` 零依赖 298 个 CPUI 矢量图标库（已做每图标独立静态切片改造，MCU 端 `--gc-sections` + LTO 自动剔除未引用图标，立省 ~55 KB Flash） |
| `crates/cpui` / `crates/cpui-render` | 上游 CPUI `v0.3.0` 桌面框架与渲染层源码（同 Workspace 内可直接参考与维护） |
| `crates/cpui-desktop` / `cpui-notify` / `cpui-test` | 上游系统托盘、通知与无头测试套件 |
| `firmware/stm32c532-oled` | 波特律动 STM32C532CCT6（144 MHz Cortex-M33）+ 1.3" SH1106 I2C OLED 4 标签页全套动画组件真机固件 |
| `firmware/riscv32-qemu` | `riscv32imc-unknown-none-elf` 裸机 ST7789 + SH1106 + `Animator` + `cpui-icons` QEMU 自动化回归固件 |
| `docs/` | 完整中英文 CPUI 设计、布局、主题与组件文档（`docs/zh-CN/`） |

## Cargo Features 设计（`crates/cpui-embedded`，纯加法语义）

| Feature | 作用与适用端 | 第三方依赖 |
| :--- | :--- | :--- |
| *(无 / 默认)* | `#![no_std]` 零堆核心（几何、脏矩形、条带/分页/裁剪表面、5×7 字库、`FixedText`、PAL、`Motion`/`Animator`、`cpui-icons` 光栅化、27 种 CPUI 组件） | `cpui-icons`, `libm` |
| `embedded` | `embedded-hal` 1.0 硬件驱动（`St7789` SPI、`Ssd1306I2c`/`Ssd1306Spi` 含 SH1106/CH1116、`BitBangI2c`、`GpioKeypad`） | `embedded-hal` |
| `defmt` | 为核心几何、像素、帧统计与错误枚举派生 `defmt::Format` 裸机日志 | `defmt` |
| `std` | 为自定义错误枚举补充 `std::error::Error` 并启用 `cpui-icons/std` SVG 导出 | 无 |
| `linux-fb` | Linux MPU `/dev/fb0` 脏区输出 + `evdev` 输入映射 | 无（纯 `std`） |
| `os` | 桌面窗口仿真宿主 `OsPal` / `OsFramebuffer` + PNG 截图导出 | `winit`, `softbuffer` |

下游调用写法：

```toml
# 裸机端（STM32 / ESP32-C3 / CH32）
cpui-embedded = { path = "crates/cpui-embedded", default-features = false, features = ["embedded"] }

# Linux MPU（树莓派 /dev/fb0）
cpui-embedded = { path = "crates/cpui-embedded", default-features = false, features = ["linux-fb"] }

# 桌面开发仿真宿主
cpui-embedded = { path = "crates/cpui-embedded", default-features = false, features = ["os"] }
```

## `#![no_std]` 零堆动画引擎与 27 种嵌入式 CPUI 组件

### 1. 零堆动画引擎（`src/motion.rs`）
- **曲线与过渡**：完整移植上游 `Motion`、`Easing`（`Linear`、`EaseIn`、`EaseOut`、`EaseInOut`、`CubicBezier(x1, y1, x2, y2)` 牛顿迭代 + 二分求解，含 `Motion::DEFAULT` / `Motion::REVEAL` / `Motion::SPRING` 回弹预设）、无跳变中途改向 `Transition` 与五次方缓出滚动 `Glide`。
- **多分页/多条带安全 + 自动脏矩形收口**：固定容量 `Animator<SLOTS, DIRTY>` 在同一帧的 8 个 OLED 页或 60 个 ST7789 条带遍历中严格只推进一次 `dt`；过渡期间自动记录运动控件的最小脏矩形，过渡结束后 `is_animating() == false`，MCU 自动回到 **`0 B/frame` 零总线空闲**。
- **自定义动画 API**：`ui.animate(key, target)`、`ui.animate_with(key, target, motion)`、`ui.animate_bool(key, on, motion)`、`ui.animate_length(key, target, motion)`、`Color::lerp`。

### 2. 已迁移的嵌入式组件与矢量图标（`src/ui.rs`, `src/icon.rs`）
- **矢量图标（298 个）**：`icon`、`icon_rotated`（支持任意角度旋转动画）、`icon_button`（小尺寸整数中点圆 + 二维旋转递推 + 跨页提前裁剪剔除，适配无 FPU 单片机）。
- **布局与容器**：`App`、`Style::column()` / `Style::row()`、`container`、`col`、`row`、`card`、`divider`、`spacer`、`ClippedCanvas`。
- **排版与状态**：`heading`、`label`、`muted`、`badge`（`Tone`）、`avatar`（带 `StatusState` 在线状态点）、`skeleton`（扫光占位条）、`kbd`、`alert`。
- **带过渡动画的表单与导航**：`button` / `button_variant`、`toggle`、`switch`（滑块平滑滑动+色彩渐变）、`checkbox`（勾选框中心缩放生长）、`radio`（圆点缩放）、`slider`（滑块缓动）、`number_input`、`select`（`< 选项 >` 切换微滑入）、`tabs`（底部指示条跨标签平滑滑动）、`segmented`（胶囊滑块平滑滑动+逐字符反色对比度）、`pagination`（页码滑块平滑滑动）、`steps`。
- **折叠抽屉、树、仪表与浮层**：`collapsible`（旋转箭头 `0° -> 90°` + `ClippedCanvas` 高度平滑展开并推开下方兄弟节点）、`accordion_item`（手风琴联动收展）、`tree_item`（层级缩进+文件夹开合图标）、`progress` / `bar` / `bar_framed`、`spinner`、`gauge`（240° 圆弧回弹指针仪表盘）、`list`（像素级平滑滚动 + 滚动条滑块）、`table`（自动列宽字符裁剪）、`canvas_area`、`toast`（底部弹簧滑入通知浮层）、`dialog`（居中模态确认弹窗）。

## 桌面 Linux 实时仿真、热更新与真机联调

```sh
# 1. 启动 Linux 桌面三端交互仿真器（窗口内按 1=128x64 OLED, 2=284x240 ST7789, 3=480x320 Desktop, D=脏矩形透视）
cargo run --locked --release -p cpui-embedded --features os --example simulator

# 2. 桌面 + STM32C532 真机串口实时热同步（修改 crates/cpui-embedded/examples/live_ui.cfg 即 0ms 同步双端）
cargo run --locked --release -p cpui-embedded --features os --example simulator -- --sync-serial /dev/ttyACM0

# 3. 源码 + 配置双监听自动热重载脚本
./scripts/hot_reload.sh /dev/ttyACM0
```

## 真机与 QEMU 裸机实测数据

### 1. 波特律动 STM32C532CCT6（Cortex-M33 @ 144 MHz + ICACHE）+ 1.3 寸 OLED（CH1116/SH1106 `0x3D`）

固件位于 `firmware/stm32c532-oled`（搭载 `DASH` / `CTRL` / `TREE` / `DIAL` 4 大动画标签页、矢量图标、240° 弹簧仪表盘、折叠抽屉、平滑滚动列表、弹簧 Toast 与模态弹窗）：

- **接线说明**：律动小板 `H2`（`BOOT-PH2`）经板载 `C11 (0.47μF) + Q1` 耦合至 `NRST`，不可接 `SCL`；使用 `GND -> GND`、`VCC -> 3V3`、`SDA -> PB2`、**`SCL -> PA7`**、`UP -> PB10`、`DN -> PB1`、`OK -> PB0`。
- **资源占用**：RAM 页缓冲 **128 B**（栈），静态 `.data + .bss` 仅 **4 B / 64 KB**（**0 Heap**）；开启 `-O3` + LTO 全套 4 页动画组件库+矢量图标固件 Flash 为 **93.36 KB（95,600 B）/ 256 KB**。
- **板级端到端实测极限吞吐帧率**（CPU 渲染 + I2C 总线写入显存至最后一字节 ACK 完成）：

| I2C 速率档位 | 整屏含图标与多组件重绘 (`1,024 B`, 8 页) | 局部状态栏刷新 | 单页对齐进度条 `±1 px` 增量 (`1 B`) | 动画收口后静止帧 (`0 B`) |
| :--- | :--- | :--- | :--- | :--- |
| **400 kHz 标准 Fast-Mode** | **27 FPS** (`37.0 ms`) | **126 FPS** | **2,984 FPS** (`335 μs`) | 0 总线传输 |
| **Max Zero-NACK Turbo (`half=100ns`)** | **71 FPS** (`13.99 ms`) | **284 FPS** | **6,519 FPS** (`153 μs`) | 0 总线传输 |

*(注：`6,519 FPS` / `153 μs` 为单页对齐 + 跨页裁剪剔除下的 CPU 渲染与 I2C 显存写入端到端吞吐速率，意味着 100 Hz 局部动画仅占用约 1.5% MCU 算力；OLED 玻璃面板物理扫描刷新率在 `0xF0` 晶振档位下约为 180–220 Hz。)*

### 2. RISC-V32（`riscv32imc-unknown-none-elf`，ESP32-C3 / CH32 同架构）QEMU 裸机实测

固件位于 `firmware/riscv32-qemu`，同时运行 `St7789`（284×240 RGB565，**2,272 B** 栈缓冲）、`Ssd1306I2c`（128×64 SH1106，**128 B** 栈缓冲）、`Animator` 过渡收口校验与 `cpui-icons` 矢量图标：

- **链接后 `.elf` 体积（`-Oz` + LTO）**：`.text + .rodata` = **50,310 B（49.13 KB）**，`.data` = **0 B**，`.bss` = **0 B**，**0 Heap**。
- **`qemu-system-riscv32` 裸机运行校验**：ST7789 整屏 `136,320 B`（60 strips）、`±1 px` 增量 **`64 B`**（1 flush）、动画收口后静止帧 **`0 B`**。

## 构建与全量测试命令

```sh
# 单元测试、集成测试与文档测试（cpui-embedded + cpui-icons 共 49 项测试）
cargo test --locked -p cpui-embedded --all-features
cargo test --locked -p cpui-icons --all-features

# Clippy 严格零警告检查
cargo clippy --locked -p cpui-embedded --all-targets --all-features -- -D warnings

# 跨架构交叉编译（Cortex-M3 / Cortex-M33 / RISC-V32 / ARM64 Linux musl）
cargo check --locked -p cpui-embedded --features "embedded,defmt" --target thumbv7m-none-eabi
cargo check --locked -p cpui-embedded --features "embedded,defmt" --target thumbv8m.main-none-eabi
cargo check --locked -p cpui-embedded --features "embedded,defmt" --target riscv32imc-unknown-none-elf
cargo check --locked -p cpui-embedded --features linux-fb --target aarch64-unknown-linux-musl

# 裸机固件构建（已内置 .cargo/config.toml 默认架构）
(cd firmware/stm32c532-oled && cargo build --release)
(cd firmware/riscv32-qemu && cargo build --release)
```
