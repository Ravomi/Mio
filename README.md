# cpui-embedded

非官方 CPUI 嵌入式移植，独立于 RavomIO，直接使用 Cargo。当前是 no_std 几何和局部刷新原型，不是完整 GUI。

`src/geometry.rs` 移植自 cpui-render 0.3.0 (`6987c46fff839ce23111bcb3754d167e0b4d6978`, `crates/cpui-render/src/geometry.rs`)，保留 Rect/Corners，以 libm 处理取整。见 LICENSE、NOTICE。布局转换后用整数像素计算 `IRect::bar_damage`，仅适合位置和样式固定的不透明直角进度条。首次绘制、移动或换色必须另行刷新。

```sh
cargo test --locked --release
cargo clippy --locked --all-targets -- -D warnings
rustup target add riscv32imc-unknown-none-elf
cargo build --locked --release --target riscv32imc-unknown-none-elf
```

## 性能目标：在 CATCAT 上与 LVGL 对测（未实测）

- ESP32-C3 同一块板，固定 CPU 频率，ST7789 284×240，RGB565，20 MHz SPI，统一阻塞驱动，单缓冲 4 行（2272 字节）。两边均允许局部刷新。记录 LVGL 精确版本、lv_conf.h、两边工具链、优化参数、代码提交和板级设置。
- 分别测静止、252×32 进度条每次增减 1 px、相同字形的文本更新、列表滚动、整屏切换。使用相同事件序列，先回放到内存检查每帧输出一致。每场景预热 100 次，再采集 1000 次，交替运行 5 轮。静止场景单独统计 60 秒空闲 CPU 和总线写入。
- 报告事件注入到最后一笔 SPI 完成的 P50/P95/P99，拆分 CPU 绘制与传输，记录传输字节、固件 Flash、峰值 RAM（静态区、堆、栈）。这不是光学显示延迟。
- 首个目标：进度条场景 P95 比 LVGL 低至少 20%，峰值 RAM 不增加；所有场景单独公布，不以单项推断全面领先。

理论像素负载：整屏 136320 B，整条 16128 B，1 px 变化 64 B。未计命令与驱动开销，不是相对 LVGL 的加速倍数。当前尚无显示驱动和 LVGL 测量结果。
