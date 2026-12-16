# Mio

源自 [CPUI](https://cpui.io/zh-cn/)（`v0.3.0`, Apache-2.0）的独立嵌入式图形引擎。核心位于 `crates/mio-embedded`，为裸机 MCU 和 Linux MPU 提供 `#![no_std]`、零堆分配的渲染路径。工作区保留桌面 CPUI 源码供参考，不要求 API 跟随上游，也不依赖 RavomIO。

- 无 FPU 设备可使用 `motion::FixedTransition` 和 `FixedEasing`，将每帧采样的 Q16 进度传给 `Color::lerp_q16`。
- 中文页面可用 `frame::Frame::<N, B>::record` 布局一次，再逐条带 `replay`。N 是命令数，B 是掩码字节预算；容量不足会返回错误。内存紧张时可继续使用即时绘制。见 [RV32 实测](docs/G5-rv32.md)。

核心层零平台 `#[cfg]`，面向**纯 CPU 分页/条带直绘 + 零堆动画引擎 + 脏矩形局部刷新**，同一套即时模式（Immediate-Mode）组件与动画代码同时覆盖：

- **u8g2 级极小单色屏 MCU**（`Mono1` 1-bit 垂直字节分页缓冲，`PageIter` + `MonoPageBuffer`，128×64 SSD1306 / SH1106 / CH1116 OLED 仅需 **128 B 栈缓冲**，支持 `thumbv7m-none-eabi` / `thumbv8m.main-none-eabi` / `riscv32imc-unknown-none-elf`）
- **彩屏 SPI TFT MCU**（`Rgb565` 条带缓冲，`StripIter` + `StripBuffer<Rgb565>`，284×240 ST7789 4 行单缓冲仅需 **2,272 B 栈缓冲**）
- **Linux MPU**（`feature = "linux-fb"`：零第三方依赖的 `/dev/fb0` 脏区直写 + `evdev` 触摸/按键解码 `EvdevMapper`，免 X11/Wayland，支持树莓派等 `aarch64-unknown-linux-musl`）
- **桌面 OS 实时仿真宿主**（`feature = "os"`：`winit` + `softbuffer` 原生窗口 `OsPal`，支持三端分辨率一键热切换、`D` 键脏矩形线框透视、`crates/mio-embedded/examples/live_ui.cfg` 零重编译热更新，以及 `--sync-serial /dev/ttyACM0` 与真实开发板联机实时同步）

> **开源协议与商标声明**：本项目基于 Apache-2.0 协议开源（见 `LICENSE`、`NOTICE`、`TRADEMARKS.md`）。Apache-2.0 不授予 `CPUI` 名称或 Logo 的商标许可，公开发布至 crates.io 前请使用独立包名。

## Workspace 目录结构

| 路径 | 说明 |
| :--- | :--- |
| `crates/mio-embedded` | `#![no_std]` 零堆核心引擎：几何、脏矩形、条带/分页/裁剪表面、零堆动画器 `Animator`、`cpui-icons` 矢量光栅化、27 种嵌入式动画 UI 组件、PAL 与驱动 |
| `crates/cpui-icons` | `#![no_std]` 零依赖 298 个 CPUI 矢量图标库（已做每图标独立静态切片改造，MCU 端 `--gc-sections` + LTO 自动剔除未引用图标，立省 ~55 KB Flash） |
| `crates/cpui` / `crates/cpui-render` | 上游 CPUI `v0.3.0` 桌面框架与渲染层源码（同 Workspace 内可直接参考与维护） |
| `crates/cpui-desktop` / `cpui-notify` / `cpui-test` | 上游系统托盘、通知与无头测试套件 |
| `tools/mio-ui` | 独立主机 CLI（`mio-ui`）：交互式界面向导、字形子集与静态缓冲预算检查（`check`）、无窗口像素与业务回归回放（`replay`）及本地桌面预览（`preview`） |
| `tools/cpui-fontconv` | 离线 TTF/OTF/TTC 转 `#![no_std]` `PackedFont` 字库工具 |
| `firmware/stm32c532-oled` | 波特律动 STM32C532CCT6（144 MHz Cortex-M33）+ 1.3" SH1106 I2C OLED 4 标签页全套动画组件真机固件 |
| `firmware/riscv32-qemu` | `riscv32imc-unknown-none-elf` 裸机 ST7789 + SH1106 + `Animator` + `cpui-icons` QEMU 自动化回归固件 |
| `docs/` | 完整中英文 CPUI 设计、布局、主题与组件文档（`docs/zh-CN/`） |

## 快速体验：独立 CLI（`mio-ui`）

无需连接开发板或相邻仓库，即可在任意空目录创建自包含 UI 工程、检查中文字形覆盖与静态缓冲预算，并在无窗口环境执行固定输入回放：

```sh
cargo build --locked -p mio-ui
MIO_UI="$PWD/target/debug/mio-ui"

cd "$(mktemp -d)"
"$MIO_UI" new                                                 # 交互终端：逐步选择目录、模板与显示档位
"$MIO_UI" new panel --template dashboard --display rgb565     # 参数/CI 模式：直接生成自包含工程
cd panel
"$MIO_UI" check --json           # 静态检查内置字形覆盖、许可清单与条带/分页缓冲预算
"$MIO_UI" replay dashboard       # 无窗口运行 6 帧控制面板业务与像素基线回归（不覆写 tests/baseline.toml）
"$MIO_UI" preview                # 在桌面图形会话中启动实时预览窗口
```

## Cargo Features 设计（`crates/mio-embedded`，纯加法语义）

| Feature | 作用与适用端 | 第三方依赖 |
| :--- | :--- | :--- |
| *(无 / 默认)* | `#![no_std]` 零堆核心（几何、脏矩形、条带/分页/裁剪表面、5×7 字库与 `PackedFont` 1/2/4/8-bpp 中文字库、`HwAccel2d` / DMA 乒乓流水线、`FixedText`、PAL、`Motion`/`Animator`、`cpui-icons` 光栅化、27 种 CPUI 组件） | `cpui-icons`, `libm` |
| `embedded` | `embedded-hal` 1.0 硬件驱动（`St7789` SPI、`Ssd1306I2c`/`Ssd1306Spi` 含 SH1106/CH1116、`BitBangI2c`、`GpioKeypad`） | `embedded-hal` |
| `defmt` | 为核心几何、像素、帧统计与错误枚举派生 `defmt::Format` 裸机日志 | `defmt` |
| `std` | 为自定义错误枚举补充 `std::error::Error` 并启用 `cpui-icons/std` SVG 导出 | 无 |
| `linux-fb` | Linux MPU `/dev/fb0` 脏区输出 + `evdev` 输入映射 | 无（纯 `std`） |
| `os` | 桌面窗口仿真宿主 `OsPal` / `OsFramebuffer` + PNG 截图导出 | `winit`, `softbuffer` |

下游调用写法：

```toml
# 裸机端（STM32 / ESP32-C3 / CH32）
mio-embedded = { path = "crates/mio-embedded", default-features = false, features = ["embedded"] }

# Linux MPU（树莓派 /dev/fb0）
mio-embedded = { path = "crates/mio-embedded", default-features = false, features = ["linux-fb"] }

# 桌面开发仿真宿主
mio-embedded = { path = "crates/mio-embedded", default-features = false, features = ["os"] }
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

## 中文字库、硬件 2D 加速与可视化设计器（对标 LVGL）

### 1. 中文字库与多字号抗锯齿排版

- **`tools/cpui-fontconv`**（对标 `lv_font_conv`）：离线把 TTF/OTF/TTC 子集化为 `#![no_std]` 零堆 `PackedFont`，支持 `1 / 2 / 4 / 8 bpp`。
  - `--bitmap-strike`：直接拷贝字体内嵌的手工调校 `EBDT` 1-bit 点阵（如 Fusion Pixel Font 的 `*.ms.bitmap.ttf`），避免 12 px 矢量光栅化的断笔；`--face-index` 选 TTC 子字体，`--fallback-font` 为点阵缺失的字形（如拉丁字母）改用另一字体的矢量光栅化。
- **内置字库**（[cjk_fonts.rs](crates/mio-embedded/src/cjk_fonts.rs)，各 344 字形：ASCII + 工作区内所有 UI 中文字符）：
  - `FONT_CJK_12_1BPP`：[Fusion Pixel Font](https://github.com/TakWolf/fusion-pixel-font) 12 px 比例宽度简体中文点阵（OFL-1.1，许可证见 [font-licenses](crates/mio-embedded/font-licenses/fusion-pixel-font/OFL.txt)），`4,252 B` 点阵数据，行高 12 px，用于 128×64 单色 OLED。
  - `FONT_CJK_15_4BPP` / `FONT_CJK_20_4BPP`：HarmonyOS Sans SC Bold 4-bpp 抗锯齿，`22,811 B` / `38,751 B`，用于彩屏与桌面。
- **排版**：`TextFont` trait、`WrappedLineIter` / `draw_text_wrapped` 零堆中英混排自动换行，`Ui::with_font` / `set_font` / `with_scoped_font` / `text_sized` / `paragraph`。
- **回归保护**：[cjk_glyph_coverage.rs](crates/mio-embedded/tests/cjk_glyph_coverage.rs) 扫描 `examples/`、`tests/`、`src/` 与 `firmware/` 里所有字符串字面量，任何中文字符缺字形即失败。

重新生成字库（`chars.txt` 为需要的中文字符集）：

```sh
HF=~/.local/share/fonts/HarmonyOS-Sans; O=crates/mio-embedded/src/cjk_fonts.rs
# fusion-pixel-font-12px-proportional-ms.bitmap.ttf 发布包: https://github.com/TakWolf/fusion-pixel-font/releases
cargo run --release -p cpui-fontconv -- --font fusion-pixel-12px-proportional-zh_hans.ms.bitmap.ttf \
  --size 12 --bpp 1 --bitmap-strike --name FONT_CJK_12_1BPP --ascii --chars-file chars.txt --out $O
cargo run --release -p cpui-fontconv -- --font $HF/HarmonyOS_Sans_SC_Bold.ttf --size 15 --bpp 4 \
  --name FONT_CJK_15_4BPP --ascii --chars-file chars.txt --out $O --append
cargo run --release -p cpui-fontconv -- --font $HF/HarmonyOS_Sans_SC_Bold.ttf --size 20 --bpp 4 \
  --name FONT_CJK_20_4BPP --ascii --chars-file chars.txt --out $O --append
```

### 2. 硬件 2D 加速与 DMA 双缓冲流水线

- **`HwAccel2d`** trait + `AcceleratedStripBuffer`：矩形填充、块拷贝与 A4/A8 字形混合可卸载到 2D 硬件（STM32 DMA2D / NXP PXP / ESP32 PPA 等），不支持的操作自动回落 CPU。`ChromArt2dSim` 为 DMA2D `R2M` / `M2M` / `M2M_BLEND` 的纯软件参考模型，测试中与 CPU 路径逐像素一致。
- **`AsyncDisplaySink`** + `render_strips_dma_ping_pong` / `render_strips_accelerated_dma`：两块条带缓冲乒乓交替，DMA 发送上一条带时 CPU 渲染下一条带。
- **`St7789Dma`** + `AsyncSpiDma`：非阻塞 SPI DMA 的 ST7789 驱动。

> 当前仓库只有 `ChromArt2dSim` 软件模型与 QEMU / 测试中的 mock DMA，尚未在带 DMA2D 的实体芯片上实测（STM32C532 无 DMA2D，当前 OLED 为 I2C）。

### 3. 可视化拖拽设计器

```sh
cargo run --release -p mio-embedded --features os --example designer
```

[designer.rs](crates/mio-embedded/examples/designer.rs)（对标 SquareLine Studio / GUI Guider）：左侧组件库点击添加；中间画布可切换 128×64 OLED（3 倍像素放大）/ 284×240 ST7789 / 480×320，支持鼠标拖拽、右下角缩放、网格对齐与实时交互预览；右侧属性面板。`[导出源码]` 生成 `#![no_std]` 零堆 Rust 模块（仅导入实际用到的符号），默认写入 `examples/generated_ui.rs`，可用 `--export <路径>` 指定。[designer_codegen.rs](crates/mio-embedded/tests/designer_codegen.rs) 以 `#[deny(warnings)]` 编译导出样例并校验渲染与按钮交互。

## 桌面 Linux 实时仿真、热更新与真机联调

```sh
# 1. 启动 Linux 桌面三端交互仿真器（窗口内按 1=128x64 OLED, 2=284x240 ST7789, 3=480x320 Desktop, D=脏矩形透视）
cargo run --locked --release -p mio-embedded --features os --example simulator

# 2. 桌面 + STM32C532 真机串口实时热同步（修改 crates/mio-embedded/examples/live_ui.cfg 即 0ms 同步双端）
cargo run --locked --release -p mio-embedded --features os --example simulator -- --sync-serial /dev/ttyACM0

# 3. 源码 + 配置双监听自动热重载脚本
./scripts/hot_reload.sh /dev/ttyACM0
```

## 真机与 QEMU 裸机实测数据

### 1. 波特律动 STM32C532CCT6（Cortex-M33 @ 144 MHz + ICACHE）+ 1.3 寸 OLED（CH1116/SH1106 `0x3D`）

固件位于 `firmware/stm32c532-oled`（搭载 `主页` / `控制` / `树形` / `表盘` 4 大动画标签页，默认中文界面（`FONT_CJK_12_1BPP`），串口 `z` 或屏幕 `[EN]` / `[中文]` 按钮实时切换中英文；矢量图标、240° 弹簧仪表盘、折叠抽屉、平滑滚动列表、弹簧 Toast 与模态弹窗）。串口 `p` 输出 2×2 字符镜像，`P` 输出无损显存页（每页 128 字节十六进制），可在主机端还原为精确 PNG：

- **接线说明**：律动小板 `H2`（`BOOT-PH2`）经板载 `C11 (0.47μF) + Q1` 耦合至 `NRST`，不可接 `SCL`；使用 `GND -> GND`、`VCC -> 3V3`、`SDA -> PB2`、**`SCL -> PA7`**、`UP -> PB10`、`DN -> PB1`、`OK -> PB0`。
- **资源占用**：RAM 页缓冲 **128 B**（栈），静态 `.data + .bss` 仅 **4 B / 64 KB**（**0 Heap**）；开启 `-O3` + LTO 的全套组件库 + 矢量图标 + 12 px 中文字库固件 Flash 为 **111.6 KB（114,244 B）/ 256 KB**。
- **板级端到端实测极限吞吐帧率**（中文界面，CPU 渲染 + I2C 总线写入显存至最后一字节 ACK 完成，串口 `b` 触发）：

| I2C 速率档位 | 整屏含图标与多组件重绘 (`1,024 B`, 8 页) | 局部状态栏刷新 | 单页对齐进度条 `±1 px` 增量 (`1 B`) | 动画收口后静止帧 (`0 B`) |
| :--- | :--- | :--- | :--- | :--- |
| **400 kHz 标准 Fast-Mode** | **25 FPS** (`38.8 ms`) | **78 FPS** | **2,933 FPS** (`340 μs`) | 0 总线传输 |
| **Max Zero-NACK Turbo (`half=100ns`)** | **63 FPS** (`15.7 ms`) | **161 FPS** | **6,285 FPS** (`159 μs`) | 0 总线传输 |

*(注：`6,285 FPS` / `159 μs` 为单页对齐 + 跨页裁剪剔除下的 CPU 渲染与 I2C 显存写入端到端吞吐速率，100 Hz 局部动画约占 1.6% MCU 算力；OLED 玻璃面板物理扫描刷新率在 `0xF0` 晶振档位下约为 180–220 Hz。中文界面每帧要光栅化的字形比英文 5×7 更多；上一版纯英文固件（`8e56e07`）在 Turbo 档实测为整屏 71 FPS / 状态栏 284 FPS / 进度条 6,519 FPS。)*

### 2. RISC-V32（`riscv32imc-unknown-none-elf`，ESP32-C3 / CH32 同架构）QEMU 裸机实测

固件位于 `firmware/riscv32-qemu`，同时运行 `St7789`（284×240 RGB565，**2,272 B** 栈缓冲）、`Ssd1306I2c`（128×64 SH1106，**128 B** 栈缓冲）、`Animator` 过渡收口校验、`cpui-icons` 矢量图标，以及 12/15/20 px 中文字库 + `ChromArt2dSim` + `St7789Dma` 乒乓 DMA 流水线：

- **链接后 `.elf` 体积（`-Oz` + LTO）**：`.text` = **56,484 B**，`.rodata` = **85,584 B**（含三套中文字库），`.data` = **0 B**，`.bss` = **0 B**，**0 Heap**。`memory.x` 按 ESP32-C3 / CH32V 类芯片划分 1 MB FLASH 与 128 KB SRAM。
- **`qemu-system-riscv32` 裸机运行校验**：ST7789 整屏 `136,320 B`（60 strips）、`±1 px` 增量 **`64 B`**（1 flush）、动画收口后静止帧 **`0 B`**；中文页面经 `render_strips_accelerated_dma` 输出 60 条带、其中 59 条与 DMA 传输重叠，`ChromArt2dSim` 卸载 130 次填充 + 109 次 A4/A8 字形混合。

```sh
(cd firmware/riscv32-qemu && cargo build --release)
qemu-system-riscv32 -machine virt -bios none -display none -monitor none -serial stdio \
  -kernel firmware/riscv32-qemu/target/riscv32imc-unknown-none-elf/release/mio-riscv32-qemu
```

## 构建与全量测试命令

```sh
# 单元测试、集成测试与文档测试（mio-embedded + cpui-icons + mio-ui）
cargo test --locked -p mio-embedded --all-features
cargo test --locked -p cpui-icons --all-features
cargo test --locked -p mio-ui

# Clippy 严格零警告检查
cargo clippy --locked -p mio-embedded -p cpui-fontconv -p mio-ui --all-targets --all-features -- -D warnings

# 跨架构交叉编译（Cortex-M3 / Cortex-M33 / RISC-V32 / ARM64 Linux musl）
cargo check --locked -p mio-embedded --features "embedded,defmt" --target thumbv7m-none-eabi
cargo check --locked -p mio-embedded --features "embedded,defmt" --target thumbv8m.main-none-eabi
cargo check --locked -p mio-embedded --features "embedded,defmt" --target riscv32imc-unknown-none-elf
cargo check --locked -p mio-embedded --features linux-fb --target aarch64-unknown-linux-musl

# 裸机固件构建（已内置 .cargo/config.toml 默认架构）
(cd firmware/stm32c532-oled && cargo build --release)
(cd firmware/riscv32-qemu && cargo build --release)
```
