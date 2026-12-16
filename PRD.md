# cpui-embedded 产品需求文档（PRD）

> **同一套 `#![no_std]` 零堆 Rust 界面与动画代码，从 128 字节栈缓冲的 1-bit 单色 OLED 单片机，一路跑到 RGB565 SPI 彩屏、Linux `/dev/fb0` 与桌面实时仿真器。**

关联文档：[README.md](./README.md) · [TODO.md](./TODO.md) · [TRADEMARKS.md](./TRADEMARKS.md) · 配套工具链仓库 `../RavomIO`

---

## 1. 产品背景与核心定位

### 1.1 要解决的痛点

在无 GPU、RAM 仅有数十 KB 的裸机 MCU（STM32、ESP32-C3、CH32）上做带流畅动画和中文排版的 UI，长期存在三难割裂：

1. **资源门槛与视觉品质割裂**：u8g2 极省内存（128 B 页缓冲）但缺乏现代布局、控件生态与时间驱动动画；LVGL / Slint 功能丰富，但往往依赖静态大显存池、C 宏/DSL 代码生成或堆分配器，在极小 RAM 或纯 Rust `#![no_std]` 工程中集成成本高。
2. **开发调试周期割裂**：每改几个像素的间距、字号或动画曲线，都要经历“交叉编译 $\rightarrow$ 烧录 $\rightarrow$ 肉眼看小屏”，缺少零重编译热更新、脏矩形可视化透视与桌面/真机双端同步联调手段。
3. **跨硬件档位代码割裂**：1-bit 垂直字节分页 OLED（SSD1306/SH1106）、16-bit RGB565 条带彩屏（ST7789）与 32-bit XRGB8888 Linux Framebuffer 底层内存布局完全不同，业务 UI 代码通常推倒重写。

### 1.2 产品定位与在双仓体系中的角色

`cpui-embedded` 是基于上游桌面框架 [CPUI](https://cpui.io/zh-cn/)（`v0.3.0`, Apache-2.0）演化而来的**纯 Rust `#![no_std]` 零堆（0 Heap）嵌入式图形引擎研发母本**，并在整个研发体系中与配套仓库 **`RavomIO`** 形成上下游协同：

| 仓库 | 体系角色 | 核心边界 |
| :--- | :--- | :--- |
| **`cpui-embedded`（本仓）** | **跨架构图形内核与设计器母本** | 聚焦 `#![no_std]` 零堆渲染架构（分页/条带表面、脏矩形局部刷新、零堆动画器、27 种组件、298 个按需裁剪矢量图标、1/2/4/8-bpp 中文字库、2D 加速/DMA 抽象、桌面仿真器与拖拽设计器），保持对 ARM Cortex-M、RISC-V32 与 Linux MPU 的通用中立性 |
| **`RavomIO`（配套仓库）** | **嵌入式 CLI 工具链（`mio`）与运行时分发底座** | 将本仓核心拆解为正交的 `ravomio-ui`、`ravomio-hal`、`ravomio-host` 三包，编译期静态内嵌进 `mio` CLI（`mio new <app> --ui`），驱动 ESP32-C3 + ST7789（如 `CATCAT`）真实产品工程，并以无 FPU RISC-V + RGB565 像素回归基准反向推动本仓热路径优化 |

---

## 2. 目标硬件档位与资源红线

全工作区开启 `unsafe_code = "deny"`，核心层零平台 `#[cfg]`、零堆分配（无需 `alloc`），用同一套 [`Canvas`](./crates/cpui-embedded/src/surface.rs) 抽象覆盖四档目标：

| 目标档位 | 像素与表面模型 | 典型硬件 / Target | 显存缓冲预算 |
| :--- | :--- | :--- | :--- |
| **T0 · 极小单色屏 MCU** | `Mono1` 垂直字节 8 行分页（`MonoPageBuffer` + `PageIter`） | 128×64 SSD1306 / SH1106 / CH1116 OLED；`thumbv7m` / `thumbv8m.main` / `riscv32imc` | **128 B 栈缓冲**（0 Heap） |
| **T1 · SPI 彩屏 MCU** | `Rgb565` 行主序条带（`StripBuffer<Rgb565>` + `StripIter`） | 284×240 ST7789 SPI TFT；ESP32-C3 / STM32 / CH32 | **2,272 B 栈缓冲**（284×4 单缓冲，0 Heap） |
| **T2 · Linux MPU** | `Rgb565` / `Xrgb8888` `/dev/fb0` 脏区直写 + `evdev` 输入 | 树莓派及嵌入式 Linux（`aarch64-unknown-linux-musl`，免 X11/Wayland） | 按脏矩形条带刷写，零第三方 C 依赖 |
| **T3 · 桌面仿真与设计宿主** | `Xrgb8888` 原生窗口（`winit` + `softbuffer`） | Linux / macOS / Windows 开发机 | 整帧宿主窗口缓冲 + PNG 导出 |

---

## 3. 核心架构与功能规格（严格对齐源码状态）

> 以下标记 **已落地** 的能力均对应仓库现有源码与测试断言；软件仿真模型与待办规划明确区分，不混同为实体芯片实测。

### 3.1 脏矩形驱动的分页/条带渲染流水线（已落地）
- **零空闲总线开销**：[`DamageList<N>`](./crates/cpui-embedded/src/damage.rs) 收集脏区；当画面无输入且无活跃过渡动画时，`render_strips` / `render_mono_pages` 产生 **0 像素绘制、0 字节 SPI/I2C 传输**。
- **自适应像素预算切分**：`StripIter::by_pixel_budget` 根据调用方传入的栈切片长度自动决定单次刷屏高度——全屏重绘自动分条，而 `±1 px` 进度条增量等窄脏区在放得下时合并为 **1 次总线 flush**。

### 3.2 `#![no_std]` 零堆动画引擎（已落地）
- **曲线与中途改向**：[`src/motion.rs`](./crates/cpui-embedded/src/motion.rs) 完整提供 `Motion`（`DEFAULT` 120ms / `REVEAL` 180ms / `SPRING` 220ms 回弹 / `GLIDE` 160ms）、`Easing`（含牛顿迭代+二分求解的 `CubicBezier`）与连续按键无跳变转向 `Transition`。
- **多条带/多分页单次推进保护**：固定槽位 `Animator<SLOTS, DIRTY>` 在同一帧遍历 8 个 OLED 页或 60 个 ST7789 条带时，严格按帧号只步进一次 `dt`，过渡结束后 `is_animating() == false` 自动收口回 0 总线开销。

### 3.3 27 种即时模式动画组件与 298 个按需裁剪矢量图标（已落地）
- **矢量图标（[`crates/cpui-icons`](./crates/cpui-icons/Cargo.toml) + [`src/icon.rs`](./crates/cpui-embedded/src/icon.rs)）**：298 个 CPUI 矢量图标拆分为独立静态切片，配合 MCU `--gc-sections` + LTO 自动剔除未引用图标（节省约 55 KB Flash）；支持整数中点圆、任意角度旋转 `icon_rotated` 与跨页提前裁剪剔除。
- **组件矩阵（[`src/ui.rs`](./crates/cpui-embedded/src/ui.rs)）**：覆盖布局容器（`App`、`container`、`col`、`row`、`card`、`divider`、`spacer`、`ClippedCanvas`）、排版状态（`heading`、`label`、`muted`、`badge`、`avatar`、`skeleton`、`kbd`、`alert`）、表单导航（`button`、`toggle`、`switch`、`checkbox`、`radio`、`slider`、`number_input`、`select`、`tabs`、`segmented`、`pagination`、`steps`）及高级复合视图（`collapsible`、`accordion_item`、`tree_item`、`progress`/`bar`、`spinner`、`gauge` 240° 指针表盘、`list` 平滑滚动、`table`、`canvas_area`、`toast`、`dialog`）。

### 3.4 多字号抗锯齿中文字库与离线子集工具（已落地）
- **离线字库编译器 [`tools/cpui-fontconv`](./tools/cpui-fontconv/Cargo.toml)**：将 TTF/OTF/TTC 子集化为 `#![no_std]` 紧凑位打包 `PackedFont`（支持 `1 / 2 / 4 / 8 bpp`、`O(log N)` 二分查找与 `FONT_5X7` 自动回退）；支持 `--bitmap-strike` 直接提取手工点阵 `EBDT` 表（避免 12 px 小字断笔）及 `--fallback-font`。
- **内置三档中文字库（[`src/cjk_fonts.rs`](./crates/cpui-embedded/src/cjk_fonts.rs)，各 344 字形）**：`FONT_CJK_12_1BPP`（Fusion Pixel Font 12px OFL-1.1 点阵，`4,252 B`，面向 128×64 OLED）与 `FONT_CJK_15_4BPP` / `FONT_CJK_20_4BPP`（4-bpp 抗锯齿，面向彩屏与桌面）；由 [`tests/cjk_glyph_coverage.rs`](./crates/cpui-embedded/tests/cjk_glyph_coverage.rs) 自动扫描源码中文字符串防止缺字。
- **零堆混排换行**：`WrappedLineIter` 与 `draw_text_wrapped` 支持 `\n`、英文空格分词与中日韩字符/全角标点断行。

### 3.5 硬件抽象、2D 加速接口与双缓冲流水线（驱动已落地；DMA2D 实体芯片待测）
- **`embedded-hal` 1.0 驱动（`feature = "embedded"`）**：`St7789`（RGB565 SPI）、`Ssd1306I2c` / `Ssd1306Spi`（兼容 SSD1306 / SH1106 / CH1116）、任意引脚开漏 `BitBangI2c`、边沿按键轮询 `GpioKeypad`。
- **2D 硬件卸载与乒乓 DMA 接口（[`src/accel.rs`](./crates/cpui-embedded/src/accel.rs)）**：定义 `HwAccel2d`、`AcceleratedStripBuffer`、`AsyncDisplaySink`、`St7789Dma` 与 `render_strips_dma_ping_pong`。
  - *真实度边界说明*：当前仓库内置 `ChromArt2dSim`（DMA2D `R2M` / `M2M` / `M2M_BLEND` 纯软件参考模型，单测与 QEMU 下与 CPU 路径逐像素一致），**尚未在带物理 DMA2D / PPA 的芯片上实测**（现有实板 STM32C532 无 DMA2D 且接 I2C OLED）。

### 3.6 桌面仿真器、串口双端热同步与可视化拖拽设计器（已落地）
- **三端交互仿真器（`--example simulator`）**：支持窗口内 `1`（128×64 OLED）/ `2`（284×240 ST7789）/ `3`（480×320 Desktop）一键热切换、`D` 键脏矩形线框透视、`examples/live_ui.cfg` 零重编译热更新，以及 `--sync-serial /dev/ttyACM0` 与 STM32C532 真机实时联调。
- **可视化设计器（`--example designer`）**：组件库点击添加、三分辨率画布鼠标拖拽/缩放/网格对齐、属性编辑，一键导出 `#![no_std]` 零堆 Rust 模块，并由 [`tests/designer_codegen.rs`](./crates/cpui-embedded/tests/designer_codegen.rs) 以 `#[deny(warnings)]` 回归校验编译与交互。

---

## 4. Cargo Feature 门控矩阵（纯加法语义）

| Feature | 引入能力 | 外部依赖 | 适用场景 |
| :--- | :--- | :--- | :--- |
| *(默认空)* | `#![no_std]` 零堆渲染、布局、动画、字库、27 组件、298 图标 | `cpui-icons`, `libm` | 任何自定义显示后端的裸机固件 |
| `embedded` | `St7789`、`Ssd1306I2c/Spi`、`BitBangI2c`、`GpioKeypad`、`St7789Dma` | `embedded-hal` 1.0 | STM32 / ESP32-C3 / CH32 裸机 |
| `defmt` | 几何、像素、帧统计与错误类型派生 `defmt::Format` | `defmt` | 裸机 RTT 压缩日志 |
| `std` | 错误类型实现 `std::error::Error`，启用图标 SVG 导出 | 无 | 主机测试与工具 |
| `linux-fb` | `/dev/fb0` 脏区直写 + `evdev` 触摸/按键解码 | 无（纯 `std`） | 树莓派等嵌入式 Linux MPU |
| `os` | `OsPal` 桌面窗口、PNG 截图、`simulator` 与 `designer` | `winit`, `softbuffer` | 桌面开发预览、联调与拖拽设计 |

---

## 5. 已验证基线与质量门禁

### 5.1 实测硬件与裸机基线
1. **STM32C532CCT6 真机（Cortex-M33 @ 144 MHz + ICACHE，1.3" SH1106 I2C OLED，[`firmware/stm32c532-oled`](./firmware/stm32c532-oled/Cargo.toml)）**：
   - 资源：栈页缓冲 **128 B**，`.data + .bss` = **4 B / 64 KB**（**0 Heap**），含全套组件+图标+12px 中文字库 `-O3` + LTO Flash = **111.6 KB（114,244 B）/ 256 KB**。
   - 中文界面端到端实测吞吐（CPU 渲染 + I2C 写至末字节 ACK）：标准 400 kHz 下整屏 **25 FPS** / 状态栏 **78 FPS** / 单页 `±1 px` 进度条 **2,933 FPS**（`340 μs`）；Zero-NACK Turbo 档整屏 **63 FPS** / 状态栏 **161 FPS** / 进度条增量 **6,285 FPS**（`159 μs`）；静止帧 **0 总线传输**。
2. **RISC-V32 QEMU 裸机（`riscv32imc-unknown-none-elf`，[`firmware/riscv32-qemu`](./firmware/riscv32-qemu/Cargo.toml)）**：
   - 资源（`-Oz` + LTO）：`.text` = **56,484 B**，`.rodata` = **85,584 B**（含 12/15/20 px 三套中文字库），`.data` = **0 B**，`.bss` = **0 B**，**0 Heap**。
   - 覆盖 `St7789` 60 条带、`±1 px` 64 B 单次增量刷新、动画收口 0 B 静止帧及 `ChromArt2dSim` + `St7789Dma` 乒乓重叠校验。

### 5.2 持续回归门禁
- `cargo test --locked -p cpui-embedded --all-features` 与 `cargo test --locked -p cpui-icons --all-features` 全绿（含像素等价性、动画收口、中文字形全覆盖、设计器导出编译校验）。
- `cargo clippy --locked -p cpui-embedded -p cpui-fontconv --all-targets --all-features -- -D warnings` 零警告。
- 四架构交叉检查通过：`thumbv7m-none-eabi`、`thumbv8m.main-none-eabi`、`riscv32imc-unknown-none-elf`、`aarch64-unknown-linux-musl`。

---

## 6. 下一阶段演进重点（详见 [`TODO.md`](./TODO.md)）

1. **与 `RavomIO` 同源架构收敛**：统一单包 Feature 模式与 `RavomIO` 的 `ui` / `hal` / `host` 三包拆分模式，回迁 `RavomIO` 新增的整数 RGB565 光栅渐变与圆环揭示原语，完成开源发布前独立包名收口。
2. **无 FPU + RGB565 热路径深度优化**：结合 `RavomIO` 在 ESP32-C3 上的像素回归与拆项计时，落地分包 `-O3` 编译配置、`StripBuffer<Rgb565>::blend_alpha_mask` 原地位掩码混色、动画/颜色定点插值、多条带单次布局预计算及 `St7789::flush` 传输批处理。
