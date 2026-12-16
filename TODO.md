# cpui-embedded TODO

本仓库是面向裸机 MCU、Linux `/dev/fb0` MPU 与桌面仿真宿主的 `#![no_std]` 零堆（0 Heap）图形引擎母本。相邻仓库 `../RavomIO` 已将本仓 `crates/cpui-embedded` 与 `crates/cpui-icons` 拆分为 `ravomio-ui`、`ravomio-hal`、`ravomio-host` 三个解耦 crate（`RavomIO` 提交 `ac84fe8`），并在 ESP32-C3 + ST7789 RGB565（`CATCAT` 284×240）场景下持续演进。

以下为待推进事项，不代表已实现或已获实板加速收益。

## 1. 与 `RavomIO` 同源架构收敛

- [ ] 消除双仓源码分叉：确定单一主干方案——将本仓 `crates/cpui-embedded` 按职责同步拆为 `ui`（纯 `#![no_std]` 核心与图标）、`hal`（`embedded-hal` 1.0 驱动）、`host`（`winit`/`softbuffer` 与 Linux `fbdev`/`evdev`）供 `RavomIO` 统一复用，或以 `RavomIO/crates/{ui,hal,host}` 为上游定期单向回迁。
- [ ] 回迁 `RavomIO` 已验证的光栅动效原语：同步 `mix_rgb565`、`RasterFade<B>` 与 `CircularReveal`（纯整数 RGB565 渐变与圆环揭示差分，零内部分配，调用方自带缓存预算）及配套 38 项单测/文档测试，并继续跟进可中断时间驱动转场。
- [ ] 发布包名与商标合规收口：按 `TRADEMARKS.md` 与 `NOTICE` 要求，在公开发布至 crates.io 前确定不占用 `CPUI` 商标的独立 crate 名称，清理 `publish = false` 临时门控。

## 2. 借 `RavomIO`（无 FPU RISC-V + RGB565 彩屏）基准反哺的性能优化

本仓此前真机数据主要来自 STM32C532（144 MHz Cortex-M33，含硬件 FPU）+ 128×64 1-bit I2C OLED；无 FPU 的 `riscv32imc`（ESP32-C3 / CH32）与 RGB565 抗锯齿彩屏能暴露被 1-bit 单色屏和硬件 FPU 掩盖的热路径瓶颈。每项优化均需对照改动前后的 `.elf` 体积、峰值栈/静态 RAM、帧耗时与像素回归测试：

- [ ] 固件分包编译优化策略：当前根 `Cargo.toml` 的 `[profile.firmware]` 全局使用 `opt-level = "z"`。实测在全局保持 `-Oz`/`-Os` 控制固件体积的前提下，单独为图形核心 crate 覆盖 `opt-level = 3` 对 STM32C532 与 `riscv32-qemu` Flash 体积和渲染吞吐的影响。
- [ ] `StripBuffer<Rgb565>::blend_alpha_mask` 原地混色特化：当前 `PackedFont`（4-bpp/8-bpp 中文字库）经 `&mut dyn Canvas` 进入 `Canvas::blend_alpha_mask` 默认实现，逐像素调用 `unpack_alpha_sample` 与虚分派 `blend_pixel`，且每像素经历 `Rgb565 -> Color -> Color::blend_over -> Rgb565` 转换。改为在 `StripBuffer<Rgb565>` 上按字节批量解包 nibble 并直接做 RGB565 整数位掩码混色。
- [ ] 无 FPU 芯片动画与插值去 `f32` 化：`pixel::Color::lerp` 与 `motion`（`Animator`、`Transition`、`CubicBezier` 牛顿迭代）当前依赖 `f32`，在 `riscv32imc` 与 Cortex-M0+/M3 上走软浮点。评估 `Q8`/`Q16` 定点插值与缓动路径在 QEMU RISC-V32 与 ESP32-C3 上的指令数与精度差异。
- [ ] 多条带遍历的布局预计算分离：`render_strips` 刷新 284×240（4 行/条带，共 60 条带）时，即时模式 `draw` 闭包每帧重跑 60 次控件布局、`WrappedLineIter` 分行与字距二分查找。探索“每帧 1 次布局生成扁平图元/控件边界 + 各条带仅裁剪光栅化”的两阶段模式。
- [ ] `St7789::flush` SPI 批处理与硬件加速实板补测：对比 `hal::St7789::flush` 当前 `[u8; 256]` 栈块分段 `spi.write`（2,272 B 条带切 9 次）与更大缓冲或大端像素零拷贝单次写入的耗时；在具备真实 DMA2D / PPA / SPI DMA 的开发板上补齐 `HwAccel2d` 与 `St7789Dma` 的物理硬件实测（当前仅有 `ChromArt2dSim` 软件参考模型与 QEMU mock DMA）。

## 3. 工具链与设计器演进

- [ ] 可复现字库与图标资源流水线：与 `RavomIO` G1 对齐，将 `tools/cpui-fontconv` 字体子集生成（含 `--bitmap-strike` 与 `--fallback-font`）和 `cpui-icons` 按需裁剪整理为声明式脚本，固化字体来源与许可证校验。
- [ ] 可视化设计器 `examples/designer.rs` 增强：扩展嵌套容器（`row`/`col`/`card`）、中文字号选择与动画属性导出，保持生成代码 `#![no_std]` 零堆且通过 `tests/designer_codegen.rs` `#[deny(warnings)]` 编译校验。
