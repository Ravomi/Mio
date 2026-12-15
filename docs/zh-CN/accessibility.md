# 无障碍

[English](../accessibility.md) | 简体中文

CPUI 通过 [AccessKit](https://accesskit.dev) 把界面描述给辅助技术（例如屏幕阅读器）：每个组件都会报告自己的角色、名称和状态，辅助技术也能像用户一样点击、聚焦和设置值。大部分内容不需要应用做任何事。本指南讲组件自己已经做到的，以及应用需要补充说明的少数地方。

| 系统 | 屏幕阅读器 | 开启方式 |
|---|---|---|
| macOS | VoiceOver | Command + F5 |
| Windows | Narrator、NVDA | Narrator：Windows + Control + Enter |
| Linux | Orca | Super + Alt + S，或系统的无障碍设置 |

这份描述只在辅助技术开启时才构建，没有开启时应用不付出任何代价。iOS 和 Android 目前是实验性的（见[路线图](roadmap.md)），屏幕阅读器的支持尚未测试。

## 1. 组件自己做到的

带文字的组件以文字为名称：按钮、复选框、开关、单选按钮、标签页、菜单项、链接。标题和文字按它们本来的身份朗读。状态随名称一起报告：已选中、已展开、已禁用、只读。被禁用的组件不接受辅助技术的任何操作，就像它不接受点击一样。

| 组件 | 角色 | 名称 | 辅助技术可以 |
|---|---|---|---|
| `button`、`link`、`checkbox`、`switch`、`radio` | 同名角色 | 它的文字 | 点击、聚焦 |
| `text_input` | 文本输入 | 所在 `field` 的标签，或它的 `aria_label` | 聚焦、设置文字 |
| `slider` | 滑块 | 它的 `aria_label` | 聚焦、加减一步 |
| `number` | 数字输入 | 所在 `field` 的标签，或它的 `aria_label` | 聚焦、设置值、加减一步 |
| `image` | 图像 | 它的 `alt` | |
| 对话框、侧边面板 | 对话框 | 它的标题 | |
| 轻提示 | 状态 | 它的标题 | 出现时被播报 |

轻提示以礼貌方式播报，危险色调的则以强制方式播报，会打断正在读的内容。打开的对话框后面的内容不会呈现给辅助技术。

指针能到达的地方，键盘也都能到达。Tab 和 Shift + Tab 在组件之间移动，Enter 或空格激活获得焦点的组件。单选按钮和切换组是一个 Tab 停靠点，用方向键在其中移动。Esc 关闭弹出层，对话框或侧边面板关闭后焦点回到打开它的组件。焦点环只在使用键盘时显示。

## 2. 给没有文字的组件命名

自己没有文字的组件需要一个名称，只有应用知道它该叫什么。可以在这些地方设置：

```rust
use cpui::{IconName, Ui};

fn toolbar(ui: &mut Ui<'_>, volume: &mut f32, name: &mut String, name_taken: bool) {
    ui.row().gap(8).children(|ui| {
        // 只显示图标，文字仍然是名称。
        ui.button("Refresh").icon(IconName::Refresh).ghost().icon_only().tooltip("Refresh");
        // 标签是另一段文字，所以要告诉滑块它叫什么。
        ui.text("Volume");
        ui.slider(volume, 0.0..=100.0).aria_label("Volume");
    });
    // field 给它的控件命名，帮助文字和错误提示也随之朗读。
    ui.field("Name").description("Shown to the others").when(name_taken, |field| {
        field.error("Already taken")
    }).children(|ui| {
        ui.text_input(name);
    });
}
```

- `aria_label(text)` 给任何组件命名，不绘制任何东西。`ui.field` 里的控件已经由它命名；旁边另有一段文字做标签的控件则没有。
- `alt(text)` 描述一张图片。只起装饰作用的图片不需要。
- `aria_description(text)` 补充名称没有说的内容，例如某项设置会改变什么。对辅助技术来说它取代提示文字，字段的错误又取代它。
- 只有图标的按钮仍以它的文字为名称；也给它加上提示文字，供只看到图标的人使用。调试构建会检查这一点。

名称是用户会听到的文字，要和界面的其他文字一起翻译，见[国际化](i18n.md)。

## 3. 自定义组件

画在画布上的组件，对辅助技术来说什么都不是，直到它被描述。给它角色、名称和值：

```rust
use cpui::Ui;
use cpui::accesskit::Role;

fn disk(ui: &mut Ui<'_>, used: f64) {
    ui.canvas(120, 12)
        .aria_role(Role::Meter)
        .aria_label("Disk")
        .aria_range(used, 0.0, 1.0)
        .paint(|_| {});
}
```

- `aria_role(role)` 说明它是什么，角色取自 `cpui::accesskit::Role`。给了名称或值却没给角色的画布，按图像描述。
- `aria_value(text)` 是朗读出来的值：“3 of 5 stars”“Monday 4 March”。
- `aria_range(value, min, max)` 是两个界限之间的数，用于滑块、仪表和进度。
- 由别的组件组成的组件也有同样的设置，写作 `ui.add(widget).aria_role(…)`。

画布默认不接收键盘。可以操作的组件需要 `focusable()` 才能用 Tab 到达，还要用 `keys(&[…])` 声明它处理的按键。辅助技术通过向滑块发送上、下方向键来加减一步，所以自定义滑块在获得焦点时要处理这两个键。完整示例见[自定义组件](widgets.md)。

## 4. 键盘

- `ui.focus(&response)` 把键盘交给某个组件，例如表单的第一个字段或有错误的字段；输入框的 `autofocus` 让它在第一次出现时获得焦点。
- `tab_stop(false)` 让组件不在 Tab 顺序中，点按或 `ui.focus` 仍能到达它。要谨慎使用：Tab 跳过的内容必须另有办法到达，例如快捷键。
- 不需要焦点的快捷键放在应用的按键绑定里，见[入门指南](guide.md#动作和键位)。

## 5. 测试

用 `cpui-test` 写的测试按角色和名称查找组件，这正是屏幕阅读器朗读的内容。在测试里找不到的组件，要么没有名称，要么名称不对，辅助技术的用户同样找不到它：

```rust,test_harness
use cpui::{App, IconName, Ui};
use cpui_test::{Harness, Role};

struct Toolbar {
    refreshed: bool,
}

impl App for Toolbar {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let refresh = ui.button("Refresh").icon(IconName::Refresh).icon_only().tooltip("Refresh");
        self.refreshed |= refresh.clicked();
    }
}

#[test]
fn the_icon_button_is_named() {
    let mut harness = Harness::new(Toolbar { refreshed: false });
    harness.click(Role::Button, "Refresh");
    assert!(harness.app.refreshed);
}
```

查询是严格的，所以两个组件重名时测试也会指出。其余内容见[测试](testing.md)。最后还要用系统的屏幕阅读器把应用试一遍：朗读的顺序就是组件声明的顺序，顺序是否合理，测试无法判断。
