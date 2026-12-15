# 测试

[English](../testing.md) | 简体中文

可选的 `cpui-test` crate 用来在不打开窗口的情况下测试界面。测试把应用放进一个测试台（harness）里运行，像辅助技术那样按角色和名称查找组件，像用户那样用指针和键盘操作，并把画出的内容与参考图对比。它不需要显示器，所以同一套测试在开发者的机器上和 CI 里都能运行。

| 部分 | 作用 |
|---|---|
| 查找组件 | `get` 要求恰好有一个组件符合角色和名称，否则失败；其余情况用 `find`、`only` 和 `all` |
| 指针 | 按名称 `click`、`double_click`、`secondary_click` 和 `hover`；按坐标按下、拖动和滚动 |
| 键盘 | `key`、`shortcut`、`type_text` 和 `compose`，与窗口送来的输入一致 |
| 时间 | 测试台自己的时钟：`advance` 让时间流逝，`settle` 让正在变化的内容走到终点 |
| 参考图 | `assert_snapshot` 把每个像素与测试旁保存的 PNG 文件对比 |

## 1. 准备

```toml
[dev-dependencies]
cpui-test = "0.3.0"
```

测试写在 Rust 测试通常所在的位置：`tests/` 下的文件，或 `#[cfg(test)]` 模块里。

```rust,test_harness
use cpui::{App, Ui};
use cpui_test::{Harness, Role};

struct Counter(u32);

impl App for Counter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("加一").clicked() {
            self.0 += 1;
        }
        ui.text(format!("计数 {}", self.0));
    }
}

#[test]
fn the_button_counts() {
    let mut harness = Harness::new(Counter(0));
    harness.click(Role::Button, "加一");
    assert_eq!(harness.app.0, 1);
    assert!(harness.find(Role::Label, "计数 1").is_some());
}
```

`Harness::new` 在一个 800 × 600 逻辑像素、缩放为 1 的窗口里以浅色主题运行应用，并已画好第一帧。需要别的尺寸、缩放、主题或字体时，用 `Harness::with` 传入 `Setup`，例如 `Harness::with(Setup::new().size(360, 640).scale(2.0), app)`；之后要改变尺寸用 `harness.resize`，相当于用户拖动窗口边缘。

`harness.app` 是应用本身，用来读取界面对它做了什么。`harness.ctx` 是界面的 `Context`，测试台没有提供方法的操作通过它完成。

测试在每台机器上、每次运行的结果都相同：文字用内置在测试程序里的字体绘制，不使用系统可能开启的次像素渲染；时间只在测试要求时才流逝；过渡动画关闭，变化在发生的那一帧就显示出来。

## 2. 查找组件

组件按角色和名称查找，名称就是屏幕阅读器读出的内容：能被测试找到，也就说明辅助技术能访问到它。

| 组件 | 角色 | 名称 |
|---|---|---|
| `ui.button` | `Button` | 它的文字 |
| `ui.checkbox`、`ui.switch` | `CheckBox`、`Switch` | 它的文字 |
| `ui.text_input` | `TextInput` | 所在 `ui.field` 的标签，或它的 `aria_label` |
| `ui.slider` | `Slider` | 它的 `aria_label` |
| `ui.text` | `Label` | 文字内容 |
| `ui.heading` | `Heading` | 文字内容 |

| 查询 | 返回 |
|---|---|
| `get(role, name)` | 该组件；没有或多于一个时失败 |
| `find(role, name)` | 没有时返回 `None`；多于一个时失败 |
| `only(role)` | 该角色唯一的组件，不看名称 |
| `all(role)` | 该角色的全部组件，按声明顺序 |
| `focused()` | 拥有键盘焦点的组件 |

查询有意做得严格。如果测试只是碰巧操作了几个同名按钮中的第一个，界面变了它仍会通过，所以 `get` 在这种情况下直接失败，并列出当前该角色的组件。同名的几个用 `all` 区分。名称必须完整匹配。

辅助技术看不到的内容也查不到，例如打开的对话框后面的界面。

每个查询返回一个 `Element`：`name()`，以逻辑像素表示的 `rect()` 和 `center()`，以及 `node` 中组件报告的其余信息，如 `value()`、`toggled()`、`is_disabled()`、`is_expanded()` 和 `numeric_value()`。它是查找那一刻的副本，操作之后要重新查找：

```rust,test_harness
use cpui::accesskit::Toggled;
use cpui::{App, Ui};
use cpui_test::{Harness, Role};

struct Settings {
    wifi: bool,
    name: String,
}

impl App for Settings {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.switch(&mut self.wifi, "无线网络");
        ui.field("名称").children(|ui| {
            ui.text_input(&mut self.name);
        });
    }
}

#[test]
fn settings_tell_their_state() {
    let app = Settings { wifi: false, name: "Ada".into() };
    let mut harness = Harness::new(app);
    harness.click(Role::Switch, "无线网络");

    let wifi = harness.get(Role::Switch, "无线网络");
    assert_eq!(wifi.node.toggled(), Some(Toggled::True));
    assert_eq!(harness.get(Role::TextInput, "名称").node.value(), Some("Ada"));
    assert!(harness.find(Role::Dialog, "登录").is_none());
}
```

## 3. 指针和键盘

`click(role, name)` 像 `get` 那样找到组件，把指针移到它的中心，在一帧里按下，在下一帧松开。点击像用户的点击一样经过界面：盖在组件中心上面的东西会接到它，禁用的组件不会响应。中心在窗口之外的组件无法点击，要先把它滚动到可见位置。

`double_click`、`secondary_click` 和 `hover` 以同样的方式查找组件。其余操作使用逻辑像素坐标，坐标可以从 `Element` 的 `center()` 和 `rect()` 取得：

| 方法 | 指针做什么 |
|---|---|
| `click_at`、`secondary_click_at`、`middle_click_at` | 用对应的按键点击 |
| `drag_at(from, to)` | 按下、移动再松开 |
| `press_at`、`move_to`、`release_at` | 拖动的各个步骤，便于在中途查看界面 |
| `press`、`release` | 同上，在指针当前的位置 |
| `scroll_at(at, dx, dy)` | 在某一点上滚动滚轮 |
| `leave` | 离开窗口 |

`key` 按下一个键，`shortcut` 按下带修饰键的键，`type_text` 向拥有键盘焦点的组件输入文字。`Shortcut::command` 在 macOS 上是 Command，在其他系统上是 Control，同一个测试适用于所有系统。`hold_shift` 和 `hold_command` 按住一个修饰键，之后的点击和按键都带着它，直到松开：

```rust,test_harness
use std::collections::BTreeSet;

use cpui::{App, TableColumn, Ui};
use cpui_test::{Harness, Role};

struct Files(BTreeSet<usize>);

impl App for Files {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let columns = [TableColumn::new("Name")];
        ui.table(&columns, 4).selection(&mut self.0).show(|row, i| {
            row.text(format!("File {i}"));
        });
    }
}

#[test]
fn shift_selects_the_rows_between() {
    let mut harness = Harness::new(Files(BTreeSet::new()));
    let rows = harness.all(Role::Row);
    harness.click_at(rows[0].center());
    harness.hold_shift(true);
    harness.click_at(rows[2].center());
    harness.hold_shift(false);
    assert_eq!(harness.app.0, BTreeSet::from([0, 1, 2]));
}
```

`compose` 显示输入法正在组合、尚未选定候选词的文字，`type_text` 提交文字。

以上每个方法都是用户做的一件事，各占一帧。窗口会上报、但没有对应方法的输入，直接写进 `harness.ctx.input`，再调用 `harness.frame()`：触摸屏上的手指、拖进窗口的文件，或在同一帧里到达的多个按键。

每个操作都返回最后一帧的 `FrameOutput`，即界面向窗口提出的请求，例如指针形状、新标题或要放进剪贴板的文字。测试里没有剪贴板：复制的内容在返回值里；粘贴的内容要在粘贴快捷键之前放进 `harness.ctx.input.text`：

```rust,test_harness
use cpui::{App, Key, Shortcut, Ui};
use cpui_test::{Harness, Role};

struct Form(String);

impl App for Form {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.field("名称").children(|ui| {
            ui.text_input(&mut self.0);
        });
    }
}

#[test]
fn the_name_is_typed_and_cut() {
    let mut harness = Harness::new(Form(String::new()));
    harness.click(Role::TextInput, "名称");
    harness.type_text("Adaa");
    harness.key(Key::Backspace);
    assert_eq!(harness.app.0, "Ada");

    harness.shortcut(Shortcut::command('a'));
    let output = harness.shortcut(Shortcut::command('x'));
    assert_eq!(output.clipboard.as_deref(), Some("Ada"));
    assert_eq!(harness.app.0, "");
}
```

## 4. 帧和时间

每个操作只画它的输入所需的帧：按键一帧，点击两帧。一帧会反复重建界面直到稳定，所以操作返回时，它引起的结果已经在界面上。在测试里直接修改 `harness.app` 之后，用 `harness.frame()` 画一帧。`harness.output()` 是最近一帧向窗口提出的请求，也包括创建测试台时画的第一帧。

时间属于测试台。它的时钟从测试台创建时开始，在测试推动之前保持不动：

| 方法 | 流逝的时间 |
|---|---|
| `advance(time)` | 指定的时长，期间画出窗口会画的帧：有内容在变化时每次刷新一帧，界面等待的时刻到来时一帧 |
| `settle()` | 直到界面不再要求下一帧：过渡结束，或滚动停下 |

因此无论机器多快，提示都在指针停留够延迟之后才出现，通知到时间才消失。在同一位置连续点击两次、中间没有时间流逝，就是一次双击，这与用户的操作一致：想要两次单击，就在中间让时间流逝。

过渡动画默认关闭；要测试某个内容如何运动，用 `Setup::new().motion(true)` 保留它们。保留之后，操作返回时它引发的变化还没有出现，因为时间没有流逝：淡入的浮层要等 `advance` 或 `settle` 运行后才显示。如果 10 秒后界面仍在要求新的帧，`settle` 会失败，屏幕上有一直转动的加载指示器时就是这样。这种情况用 `advance`。

```rust,test_harness
use std::time::Duration;

use cpui::{App, Ui};
use cpui_test::{Harness, Role};

struct Toolbar;

impl App for Toolbar {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.button("保存").tooltip("写入文件");
    }
}

#[test]
fn the_tooltip_shows_after_a_moment() {
    let mut harness = Harness::new(Toolbar);
    harness.hover(Role::Button, "保存");
    assert!(harness.find(Role::Label, "写入文件").is_none());

    harness.advance(Duration::from_secs(1));
    assert!(harness.find(Role::Label, "写入文件").is_some());
}
```

## 5. 参考图

`harness.assert_snapshot("settings")` 把最后一帧画出的内容与被测包里的 PNG 文件对比：

```text
tests/snapshots/macos/settings.png
tests/snapshots/windows/settings.png
tests/snapshots/linux/settings.png
```

每个像素都必须相同。每个系统有自己的一套图，因为 CPUI 按各系统的方式绘制文字，字号和字形对齐像素的方式都不同。在同一个系统上，每台机器、每种处理器画出的图都相同，所以在开发者机器上录制的图在 CI 里同样成立：字体随测试台提供，时钟是测试台自己的，绘制结果不随处理器而变。

```rust,no_run
use cpui::{App, Ui};
use cpui_test::{Harness, Role, Setup};

struct Settings(bool);

impl App for Settings {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.switch(&mut self.0, "Wi-Fi");
    }
}

let mut harness = Harness::with(Setup::new().size(240, 80), Settings(false));
harness.assert_snapshot("settings");
harness.click(Role::Switch, "Wi-Fi");
harness.assert_snapshot("settings-wifi-on");
```

新写的测试，或者有意改动了界面时，带上 `CPUI_UPDATE_SNAPSHOTS=1` 运行测试，把画出的内容录制为参考图：

```bash
CPUI_UPDATE_SNAPSHOTS=1 cargo test
```

把图和测试一起提交之前先看一眼：录制下来的图，就是此后测试要求界面保持的样子。

对比失败或找不到参考图时，会在参考图旁边留下两个文件：`settings.new.png` 是这次画出的内容，`settings.diff.png` 用红色标出不同的像素。测试再次通过时它们会被删除。不要把它们纳入版本控制：

```text
*.new.png
*.diff.png
```

测试台的字体 Inter 和 Geist Mono 覆盖拉丁、希腊和西里尔字母。它们没有的字符会用机器上的字体绘制，各台机器因此不同，中文就是这样：需要其他文字时，从 `cpui_test::fonts()` 出发，用 `Setup::fonts` 把应用自己的字体交给测试台。

## 6. 不用测试台

测试台由 `cpui` 的两个公开类型组成：保存界面状态的 `Context`，和承接绘制的 `Offscreen`。测试需要测试台没有提供的能力时，例如透明的绘制目标，可以直接驱动它们，见[入门指南](guide.md#11-测试)。

界面向窗口提出的请求只会返回，不会执行。文件对话框通过把选中的路径放进 `harness.ctx.input.file_dialog` 来应答，应用打开的其他窗口不会运行：要测试它显示的内容，用 `harness.ctx.set_windows(window, &[Window::MAIN, window])` 告诉界面它就是那个窗口，再画一帧。只有界面的时间归测试台管：自己读取系统时钟的应用拿到的仍是系统时间。
