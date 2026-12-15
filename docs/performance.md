# Performance

What CPUI measures, the budgets it holds itself to, and measurements of other Rust UI frameworks
running the same program. All numbers come from one machine: an Apple M4 Pro with 24 GB of
memory, macOS 27, release builds, at a scale factor of 2.

## Budgets

A budget is an upper limit for a measurement. The items below are measured by `cpui-bench`, the
benchmark in this repository. Exceeding a budget is treated as a bug.

Frame times are measured offscreen, without a window. Each run yields a p95: the time that 95%
of its frames stay under. "Typical" is the median p95 of 20 runs and "worst" is the largest.
Budgets are set per scene, using twice the worst measured p95 as a guideline.

| Frame, p95 | Typical | Worst | Budget |
|---|---|---|---|
| Idle, 800×600 | 0.002 ms | 0.003 ms | 0.01 ms |
| Hover, 800×600 | 0.016 ms | 0.019 ms | 0.05 ms |
| Typing, 800×600 | 0.071 ms | 0.075 ms | 0.20 ms |
| Full frame, 800×600 | 0.093 ms | 0.105 ms | 0.25 ms |
| Full frame of Arabic text, 800×600 | 0.147 ms | 0.152 ms | 0.35 ms |
| Scrolling a 100,000-row list, 800×600 | 0.202 ms | 0.208 ms | 0.50 ms |
| Scrolling a tree of 10,000 items, 800×600 | 1.128 ms | 1.160 ms | 2.30 ms |
| A select of 1,000 options, open, 800×600 | 0.054 ms | 0.063 ms | 0.12 ms |
| Typing in a 10,000-line text input, 800×600 | 0.946 ms | 0.973 ms | 2.25 ms |
| Scrolling the list, 6K full screen | 0.613 ms | 0.643 ms | 1.25 ms |
| Full frame of the list, 6K full screen | 0.603 ms | 0.637 ms | 1.35 ms |
| Full frame of the list with subpixel text, 6K full screen | 0.711 ms | 0.731 ms | 2.00 ms |
| Scrolling cards with shadows, 800×600 | 0.355 ms | 0.371 ms | 0.75 ms |
| Scrolling cards with shadows, 6K full screen | 1.024 ms | 1.048 ms | 2.10 ms |

Items that need a real window are measured on macOS:

| Window | Measured | Budget |
|---|---|---|
| Memory while idle, 800×600 and visible | 28 MB | ≤ 30 MB |
| Frames drawn in 5 idle seconds | 0 | 0 |
| CPU time in 5 idle seconds | 0–10 ms | ≤ 30 ms |
| Peak memory in the first 2 seconds | 28.3–28.8 MB | ≤ 30 MB |
| Time from `run` to the window appearing | 52–69 ms | ≤ 100 ms |
| Size of the `hello` executable | 2.97 MB | ≤ 3.0 MB |

Window measurements are valid only when the window stays in front and receives no pointer or
keyboard input during startup. The benchmark flags runs that were disturbed or covered.

## Where the memory goes

An AppKit program that only opens a system window and draws nothing uses 19 MB. An idle 800×600
CPUI window adds about 9 MB:

- 7.5 MB is one presentation buffer, the image handed to the window (800×600 at 2×, 4 bytes per
  pixel). A CPU renderer needs at least this buffer while the window is visible.
- The rest is heap, of which CPUI allocates about 0.7 MB, including 0.3 MB of glyph cache.

Presentation buffers are returned to the system while the window is idle, unfocused or covered.
While the pointer moves over the window, the window is redrawn continuously and holds two more
buffers; the peak is about 43 MB.

## Compared with other frameworks

Measured on 2026-12-11. Each framework runs the same program: a line of Chinese text, a counter
button and a text input. GPUI ships no text input, so its program uses the one from GPUI's own
examples.

- **Memory** is the `phys_footprint` reported by `footprint`, which is the Memory column of
  Activity Monitor and includes GPU memory. It was sampled once per second for 10 seconds. The
  tables give the median, with the maximum in parentheses.
- **CPU per frame** is the process's CPU time between the 2nd and the 10th second divided by the
  number of frames. The counter changes on every frame during that interval.
- Each configuration ran three times, alternating with the others. The tables give the range of
  the three runs.

800×600 window on the built-in display, at 120 Hz:

| | Rendering | Memory, idle | Memory, redrawing | CPU per frame |
|---|---|---|---|---|
| CPUI, development version | CPU | 28 MB | 42 MB (43) | 0.37–0.48 ms |
| iced 0.14, tiny-skia | CPU | 52 MB | 59–60 MB (67) | 4.0–4.1 ms at 247–252 frames per second, one core saturated |
| Slint 1.19.1, software | CPU | 52 MB (53) | 52 MB (59) | not obtained, 54% CPU |
| Slint 1.19.1, femtovg | GPU | 75–76 MB (192) | 196–199 MB | 0.61–0.63 ms |
| egui 0.38, wgpu | GPU | 70 MB (273) | 266–267 MB | 1.28–1.39 ms |
| Rune, development version | Metal | 42 MB (169) | 183 MB (184) | 1.38–1.43 ms |
| iced 0.14, wgpu | GPU | 44 MB (239) | 239–240 MB | 1.51–1.59 ms |
| GPUI 0.2.2 | Metal | 52–53 MB (167) | 167 MB | 2.01–2.10 ms |

A window of 1835×1162 logical pixels, the largest that Stage Manager allows on the built-in
display, at 120 Hz:

| | Memory, idle | Memory, redrawing | Frames per second | CPU per frame |
|---|---|---|---|---|
| CPUI | 53 MB | 118–119 MB | 120 | 0.40–0.42 ms |
| iced, tiny-skia | 159 MB (160) | 159–192 MB (211) | 57 | 17.6 ms, one core saturated |
| Slint, software | 153–154 MB | 153 MB (178) | not obtained | not obtained, 99% CPU |
| Slint, femtovg | 227–228 MB (344) | 376 MB (377) | 120 | 0.65–0.69 ms |
| Rune | 101 MB (228) | 261 MB | 120 | 1.41–1.46 ms |
| egui, wgpu | 172 MB (379) | 328 MB (330) | 119–120 | 1.45–1.59 ms |
| iced, wgpu | 103 MB (299) | 299 MB | 120 | 1.53–1.62 ms |
| GPUI | 138 MB (252) | 252–253 MB | 120 | 2.13–2.40 ms |

The machine measures about 15% slower than it did in the previous comparison, on 2026-11-28. In
the same run as this one, CPUI 0.1.0 takes 0.37–0.38 ms per frame in the 800×600 window, CPUI
0.2.1 0.37–0.40 ms and the development version 0.38–0.41 ms.

### What the comparison does not show

- The programs are simple and change one piece of text per frame. This favors a framework that
  redraws only what changed, as CPUI does. For the cost of a frame that changes entirely, see the
  budget table above; it is measured offscreen and excludes presentation to the window.
- CPU per frame counts only the application's own process. Work done by the GPU and by the
  window server is not included, which leaves out part of the cost of the GPU renderers.
- iced's tiny-skia backend is not limited to the display's refresh rate, so in the 800×600
  window it drew twice as many frames as the others in the same time. In the larger window it
  could not keep up with the display and drew 57 frames per second.
- Slint's software backend has no render callback, so its frame rate and CPU per frame were not
  obtained; its program changes the counter on a 4 ms timer instead.
- CPUI is the development version after 0.2.1, commit `fb462866`. Rune has no released version;
  the measurement used commit `037b02768` of its development branch. GPUI is at 0.2.2: its 0.3.0
  needs a nightly Rust compiler. GPUI compiled its shaders when the program started, which
  affects only startup.
- One round of three was discarded and run again because the screen locked during it.
- All measurements come from one machine. The measurement scripts and the programs for the other
  frameworks are not in this repository, so the comparison cannot be reproduced from it.

## Large interfaces

Each frame that runs `ui` visits every widget the app declares, so the cost of a frame grows with
what is declared, not with what is visible. A scroll area of plain rows against a list, while
scrolling (`cpui-test`, release build, 800×600; the median of 60 scrolls, each with the frame
that follows it):

| Rows | `ui.scroll()` with a text each | `ui.list` |
|---|---|---|
| 100 | 0.10 ms | 0.01 ms |
| 1,000 | 0.38 ms | 0.01 ms |
| 10,000 | 2.9 ms | 0.01 ms |
| 100,000 | 49 ms | 0.01 ms |

A list of 1,000,000 rows scrolls in 0.01 ms as well.

What follows keeps a large interface within a frame:

- **Declare only what is shown.** `ui.list`, `ui.table` and `ui.tree` build, lay out and draw only
  the rows in view. A scroll area is for a few dozen children. Rows of different heights take
  `estimated_row_height`, and rows that move take `row_key`; see [Layout](layout.md).
- **Keep slow work out of `ui`.** `ui` runs on every input, so sorting, filtering and parsing
  belong where the data changes, with the result kept in the app's state. Work that takes more
  than a frame goes on another thread and calls `Waker::wake` when it is done; see the
  [guide](guide.md).
- **Draw text without allocating.** `ui.text(format_args!("{n} items"))` formats straight into
  the frame, where `format!` allocates a `String` on every frame. A stable interface allocates
  nothing per frame.
- **Decode once.** Make a `Bitmap` when an image loads and show it every frame; decoding in `ui`
  decodes on every frame.
- **Ask for frames only while something moves.** An idle window draws nothing. `request_repaint`
  every frame keeps it drawing, so stop calling it when the animation ends, and use
  `request_repaint_after` for a clock.
- **Spend shadows.** Scrolling cards with shadows takes about 1.7 times as long as scrolling a
  plain list, in the budgets above. Put them on a few large surfaces, not on every row.

To see what a frame costs, set `CPUI_TRACE=1` (see below), or time frames of the app in a test
with `cpui-test`.

## Finding unnecessary redraws

Set `CPUI_TRACE=1` to write window events and every frame to standard error. An idle window
writes nothing.
