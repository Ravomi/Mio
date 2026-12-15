# CPUI 入门指南

[English](../guide.md) | 简体中文

本文介绍如何从空项目开始构建 CPUI 应用，以及编写界面时需要遵循的规则。各组件的说明和示例见接口文档（`cargo doc -p cpui --open`）。布局见 [`layout.md`](layout.md)，主题见 [`theming.md`](theming.md)，自定义组件见 [`widgets.md`](widgets.md)。

## 1. 准备

CPUI 需要 Rust 1.89 或更高版本。在项目的依赖中加入 CPUI：

```toml
[dependencies]
cpui = "0.3.0"
```

可选功能提供并非每个应用都需要的能力：

| 功能 | 提供 | 体积 |
|---|---|---|
| `jpeg` | `Bitmap::from_jpeg`，解码 JPEG 图片 | 较小 |
| `webp` | `Bitmap::from_webp`，解码 WebP 图片 | 较小 |
| `i18n` | 用 `t!` 使用 Fluent 译文，见[国际化](i18n.md) | 约 0.1 MB |
| `word-break` | 泰文、老挝文、高棉文和缅甸文按词断行 | 约 1.1 MB |

```toml
[dependencies]
cpui = { version = "0.3.0", features = ["jpeg", "i18n"] }
```

## 2. 第一个窗口

应用是一个实现了 `App` 的类型。字段保存应用的数据，`ui` 方法描述界面。

```rust,no_run
use cpui::{App, Options, Ui};

#[derive(Default)]
struct Counter {
    count: u32,
}

impl App for Counter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.column().p(24).gap(12).children(|ui| {
            ui.heading(format_args!("已点击 {} 次", self.count));
            if ui.button("加一").primary().clicked() {
                self.count += 1;
            }
        });
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("计数器").size(360, 200), Counter::default())
}
```

`cpui::run` 打开窗口，并持续运行直到窗口关闭。`Options` 设置窗口的标题、大小、最小尺寸、图标、深浅色和字体。

## 3. 界面怎样更新

CPUI 没有需要创建、保存和销毁的组件对象。每次调用 `ui` 都描述完整的界面。框架负责布局，并只重绘与上一帧不同的部分。这种模型称为立即模式。

界面更新遵循以下三条规则：

1. **状态归应用所有。** 输入框的文字、开关的状态都是应用结构体的字段，以 `&mut` 传给组件。字段改变后，下一帧即显示新值。
2. **只在需要时绘制。** 仅在以下情况调用 `ui`：收到输入、窗口大小改变、过渡动画进行中、延时显示的提示文字到期。应用空闲时不绘制。如需从后台线程请求新的一帧，使用 `Waker`（见第 8 节）；如需持续动画，调用 `ui.request_repaint()`；如需在一段时间后再绘制一帧，例如时钟，调用 `ui.request_repaint_after(时长)`。
3. **一帧内 `ui` 可能运行两次。** 如果一帧处理了输入或布局发生变化，框架会在呈现之前再运行一次 `ui`，使画面与最新状态一致。交互结果只在第一次运行时返回，因此 `if ui.button(…).clicked() { … }` 中的代码只执行一次。`ui` 中的其他代码可能执行两次，因此不要在其中进行与交互无关的计数或累加。

## 4. 声明组件

每个组件由 `ui` 上的一个方法创建，后接链式设置。读取组件的结果或语句结束时，组件被放入界面：

```rust
use cpui::{IconName, Ui};

fn toolbar(ui: &mut Ui<'_>, name: &mut String, saved: &mut bool) {
    ui.text("名称").muted();
    ui.text_input(name).placeholder("未命名");
    let save = ui.button("保存").icon(IconName::Check).primary();
    if save.disabled(name.is_empty()).clicked() {
        *saved = true;
    }
    ui.button("帮助").ghost().tooltip("打开使用手册");
}
```

以下结果可以在组件及其 `Response` 上读取：

| 方法 | 含义 |
|---|---|
| `clicked()` | 本帧完成了一次点击，或在组件有焦点时按下了空格或回车 |
| `double_clicked()` | 本帧完成的点击是双击 |
| `clicks()` | 本帧完成的点击是连续的第几次点击，例如三击为 3；没有点击时为 0 |
| `secondary_clicked()` | 本帧在组件上按下了次键（右键）；触屏上是长按 |
| `middle_clicked()` | 本帧在组件上完成了一次中键点击：在组件上按下并松开 |
| `hovered()`、`pressed()` | 鼠标指针位于组件上方，触摸不算悬停；主键在组件上保持按下，或手指停在组件上（`pressed` 只在 `Response` 上） |
| `changed()` | 组件的值在本帧发生变化（输入框、复选框、滑块等） |
| `submitted()` | 在单行输入框中按下了回车 |
| `lost_focus()` | 键盘焦点在本帧离开了组件，适合在此时校验或保存输入 |
| `released()` | 在组件上开始的按下在本帧结束，无论指针停在何处，例如拖动滑块后松手 |
| `response()` | 放入组件并返回其 `Response`，用于读取多项结果或 `rect()`（组件在上一帧布局后的位置） |

这种放置方式带来三点影响：

- 组件在放入界面之前一直借用 `ui`，因此应在一条语句中完成声明。如需在之后使用，将 `.response()` 存入变量。
- 只声明组件的闭包必须写成语句块：`|ui| { ui.text("…"); }`。闭包不能返回借用自身参数的组件。`match` 各分支声明不同类型的组件时同理。
- 所有接受文字的位置都可以使用 `format_args!`。文字在创建组件时复制。

### 多种样式的文字

`ui.rich_text` 排版由若干片段组成的一段文字，每个片段有自己的样式：`text`、`bold`、`italic`、`code`、链接 `link` 或标签 `tag`，样式可以叠加，例如 `t.bold("现在").italic()`。各片段像普通文字一样一起折行，加上 `selectable()` 后可以跨片段选中，复制得到纯文本。Markdown 等标记由应用自己解析成片段。

链接和标签带有应用指定的键。它们可以用 Tab 到达，用回车或空格激活，读屏软件把它们列为链接。`clicked_key()` 返回被点击的那一个的键：

```rust
use cpui::Ui;

#[derive(Clone, Copy)]
enum Target {
    User(u32),
    Plan,
}

fn message(ui: &mut Ui<'_>) -> Option<Target> {
    ui.rich_text(|t| {
        t.text("指派给 ");
        t.tag("@alice", Target::User(7));
        t.text("，见");
        t.link("计划", Target::Plan);
        t.text("，并运行 ");
        t.code("cargo test");
        t.text("。");
    })
    .selectable()
    .clicked_key()
}
```

`middle_clicked_key()` 返回用中键点击的那一个的键，例如用来在新标签页中打开。`key_with_response()` 返回这两种点击之一的键和段落的 `Response`，由 `clicked()` 区分普通点击和中键点击。触控板没有中键，因此按住 `ui.input().command`（macOS 上是 ⌘，其他平台是 Ctrl）点击时也应在新标签页中打开，和浏览器一致。

没有链接和标签的段落也要写明键的类型，例如 `ui.rich_text::<()>(…)`。同一段里的片段字号相同，用 `text_size` 或 `text_sm` 设置。

## 5. 值和组件

表单组件以 `&mut` 接收所编辑的值。用户修改后，组件在返回之前写入新值。需要响应变化时使用 `changed()`：

```rust
use cpui::{Appearance, Ui};

fn settings(ui: &mut Ui<'_>, volume: &mut f32, muted: &mut bool, look: &mut Appearance) {
    ui.checkbox(muted, "静音");
    if ui.slider(volume, 0.0..=1.0).disabled(*muted).changed() {
        // 把新的音量交给播放器。
    }
    let looks = [
        (Appearance::System, "跟随系统"),
        (Appearance::Light, "浅色"),
        (Appearance::Dark, "深色"),
    ];
    if ui.select(look, &looks).changed() {
        ui.set_appearance(*look);
    }
}
```

| 组件 | 方法 |
|---|---|
| 文字 | `text`、`heading`、`title`；一段里有多种样式、链接和标签时用 `rich_text` |
| 按钮 | `button`，可设置 `primary`、`outline`、`ghost`、`danger`、`link`、`small`、`large`、`icon`、`loading` |
| 复选框、单选框、开关、切换按钮 | `checkbox(&mut bool, …)`、`radio(&mut V, 值, …)`、把一组单选框作为带名称整体的 `radio_group(&mut V)`、`switch(&mut bool, …)`、`toggle(&mut bool, …)`、`toggle_group(&mut Option<V>)`、必须且只能选一项的 `segmented(&mut V)` |
| 输入框 | `text_input(&mut String)`，可设置 `placeholder`、`multiline`、`autofocus`；`max_rows` 让多行输入框随内容增高，`h_fill` 让它占满剩余高度（编辑器就这样用），`no_wrap` 让每行不折行，`mono` 使用等宽字体，适合代码和日志 |
| 数字框、滑块 | `number_input(&mut N, 范围)`、`slider(&mut N, 范围)`、`range_slider(&mut N, &mut N, 范围)`，`N` 可以是任意整数类型、`f32` 或 `f64` |
| 选择框、标签页 | `select(&mut V, &[(值, 文字)])`、输入时筛选的 `combobox(&mut V, &[(值, 文字)])`、支持多选的 `multi_combobox(&mut Vec<V>, &[(值, 文字)])`、两者都可用 `creatable(&mut Option<String>)` 让用户输入新选项、`tabs(&mut V, &[(值, 文字)])`，打开的文件可用 `closable`，放不下时横向滚动 |
| 日期和时间 | `calendar(&mut Option<Date>)`、`date_picker(&mut Option<Date>)`；选择日期范围用 `calendar_range(&mut Option<(Date, Date)>)`、`date_range_picker(&mut Option<(Date, Date)>)`；时间用 `time_input(&mut Option<Time>)`，支持 `min`、`max` 和以分钟计的 `step`，语言使用 12 小时制时按 12 小时输入 |
| 导航 | `sidebar_item(&mut V, 值, …)`、`sidebar_label` |
| 表格 | `table(&columns, 行数)`，在 `show` 中逐行声明 |
| 分页 | `pagination(&mut page, 页数)`，`siblings(n)` 设置当前页两侧显示几页，`simple()` 只显示当前页和总数 |
| 步骤条 | `steps(current).children(…)` 里用 `item("账户")` 声明每一步，可设置 `description`、`icon`、`failed`；`current` 之前的步骤显示对勾，`vertical()` 让步骤竖排 |
| 面包屑 | `breadcrumb().children(…)` 里用 `item("主页")` 声明返回上级的链接（用 `.clicked()` 读取点击），用 `current("收件箱")` 声明当前页面，放在最后 |
| 可重排列表 | `reorderable(&mut [T], key)`，可设置 `row`、`gap`、`w_fill`：拖动或按 Alt 加方向键移动项 |
| 状态 | `progress`（工作量未知时传 `None`）、`badge` 和 `alert`（二者都可用 `closable` 添加关闭按钮，`closed` 报告它被按下）、`spinner`、`kbd`、`empty`、`toast` |
| 表单 | `field`，可设置 `description`、`error`、`required`；`form` |
| 弹出层 | `popover`、`hover_card`、`dropdown_menu`、`context_menu`、`menu_item`、`submenu`、`dialog`、`drawer`、`alert_dialog` |
| 浮动面板 | `floating_panel(&mut (x, y))`，用户拖动标题栏移动的面板；`resizable` 加上拖动边缘调整大小，`closable` 加上关闭按钮 |
| 菜单栏 | `menu_bar`、`menu`，其中使用 `menu_item`、`submenu`、`menu_separator`、`menu_label` |
| 分组 | `card`、`collapsible`、`accordion`、`separator`、`vertical_separator` |
| 图片、图标 | `image`、`icon`；按钮、菜单项等组件的 `icon` 接受 `IconName` 或 `&Bitmap` |
| 自定义绘制 | `canvas`、`custom_area` |
| 容器 | `row`、`column`、`flow`、`grid`、`scroll`、`container`、`overlay`、`list` |

`disabled(true)` 停用组件。用于容器时，停用容器内的全部组件。单个选项的停用：下拉和组合框用 `disabled_options`，标签页用 `disabled_tabs`，日历和日期选择器用 `disabled_dates` 与 `disabled_weekdays`。

如果要绑定的值同时被其他代码借用，可先绑定一个局部副本，之后再写回：

```rust
use cpui::{TableColumn, Ui};

struct Folder {
    names: Vec<String>,
    selected: Option<usize>,
}

impl Folder {
    fn first(&self) -> Option<&String> {
        self.names.first()
    }

    fn listing(&mut self, ui: &mut Ui<'_>) {
        let mut selected = self.selected;
        let first = self.first();
        ui.text(format_args!("第一项：{}", first.map_or("无", String::as_str)));
        let columns = [TableColumn::new("名称")];
        ui.table(&columns, self.names.len()).selected(&mut selected).show(|row, i| {
            row.text(&self.names[i]);
        });
        self.selected = selected;
    }
}
```

编写自定义组件时，实现 `Widget`，再用 `ui.add` 放入界面。它与内置组件一样支持提示文字和停用状态，并提供相同的结果。详见 [`widgets.md`](widgets.md)：

```rust
use cpui::{Response, Ui, Widget};

struct Tag(&'static str);

impl Widget for Tag {
    fn show(self, ui: &mut Ui<'_>) -> Response {
        ui.button(self.0).outline().small().response()
    }
}

fn tags(ui: &mut Ui<'_>) {
    ui.flow().gap(8).children(|ui| {
        ui.add(Tag("草稿")).tooltip("尚未发布");
        ui.add(Tag("已归档"));
    });
}
```

### 校验表单

值是应用自己的，校验也是：每一帧根据值算出字段的问题，交给 `Field::error`。等用户尝试提交后再显示问题。用户离开字段时冒出的提示会把下面的内容推开，可能把提交按钮从指针下挪走而丢掉这次点击。`Ui::focus` 把键盘送到有问题的字段。

```rust
use cpui::Ui;

fn rename(ui: &mut Ui<'_>, name: &mut String, tried: &mut bool) {
    let problem = name.trim().is_empty().then_some("请输入名称。");
    let field = ui
        .field("名称")
        .required()
        .when_some(problem.filter(|_| *tried), |f, p| f.error(p))
        .children(|ui| ui.text_input(name).response());
    if ui.button("保存").primary().clicked() {
        *tried = true;
        if problem.is_some() {
            ui.focus(&field);
        } else {
            // 保存名称。
        }
    }
}
```

## 6. 列表和标识

每个组件都有一个标识。框架据此将组件与上一帧中的同一组件对应起来，并按标识保存焦点、光标和滚动位置。标识由组件的种类及其在同级同类组件中的位置决定，因此按条件显示一段文字不会影响其后的输入框。

如果列表项会增加、删除或重新排序，应使用 `ui.key` 为每一项指定稳定的键。否则删除一项后，其后各项的焦点和光标会落到相邻的项上：

```rust
use cpui::Ui;

struct Todo {
    id: u64,
    text: String,
}

fn todos(ui: &mut Ui<'_>, todos: &mut Vec<Todo>) {
    let mut removed = None;
    for todo in todos.iter_mut() {
        ui.key(todo.id, |ui| {
            ui.row().gap(8).children(|ui| {
                ui.text_input(&mut todo.text).placeholder("待办");
                if ui.button("删除").clicked() {
                    removed = Some(todo.id);
                }
            });
        });
    }
    if let Some(id) = removed {
        todos.retain(|todo| todo.id != id);
    }
}
```

行数很多时，使用 `ui.list`。它只构建、布局和绘制可见的行，因此十万行与一百行的开销相同。各行默认等高，设置 `estimated_row_height` 后按各自内容撑高。

```rust
use cpui::Ui;

fn log(ui: &mut Ui<'_>, lines: &[String]) {
    ui.list(lines.len()).row_height(24).fill().show(|ui, row| {
        ui.text(&lines[row]).mono();
    });
}
```

列表和表格只显示交给它们的行，所以筛选由应用来做：留下匹配的行，再声明这些行。查询或数据变化时重新算一遍，开始时也算一次。

```rust
use cpui::{TableColumn, Ui};

struct Files {
    names: Vec<String>,
    query: String,
    /// 匹配查询的行。
    shown: Vec<usize>,
}

impl Files {
    /// 查询或名称变化时调用，开始时也调用一次。
    fn filter(&mut self) {
        let matches = |row: &usize| self.names[*row].contains(&self.query);
        self.shown.clear();
        self.shown.extend((0..self.names.len()).filter(matches));
    }

    fn listing(&mut self, ui: &mut Ui<'_>) {
        if ui.text_input(&mut self.query).placeholder("筛选").changed() {
            self.filter();
        }
        if self.shown.is_empty() {
            ui.empty("没有匹配的文件");
            return;
        }
        let columns = [TableColumn::new("名称")];
        ui.table(&columns, self.shown.len()).show(|row, i| {
            row.text(&self.names[self.shown[i]]);
        });
    }
}
```

要让用户调整条目顺序，把每个条目同时设为拖动源和放置目标。按住鼠标键移动几个像素，或在触屏上长按，就开始拖动。按 Esc 取消，`ui.drag_preview` 在指针旁显示内容，拖到滚动区域边缘时会自动滚动。放置只会落到拖动开始时所在窗口的目标上；拖到窗口外放下的，用 `ui.take_dropped_outside` 取得，可用于把拖出的标签页放进一个新窗口。

```rust
use cpui::Ui;

fn tabs(ui: &mut Ui<'_>, tabs: &mut Vec<String>) {
    let mut moved = None;
    ui.row().gap(4).children(|ui| {
        for (i, title) in tabs.iter().enumerate() {
            let tab = ui.key(title, |ui| ui.button(title).ghost().response());
            ui.drag_source(&tab, || i);
            if let Some(from) = ui.drop_target::<usize>(&tab).drop() {
                moved = Some((from, i));
            }
        }
    });
    if let Some((from, to)) = moved {
        let tab = tabs.remove(from);
        tabs.insert(to, tab);
    }
}
```

## 7. 弹出层

弹出层是否打开由框架而非应用记录，因此声明弹出层内容的闭包可以自由使用 `self`。弹出框和右键菜单从其所属的组件打开。对话框通过应用指定的键打开：

```rust
use cpui::Ui;

fn clear(ui: &mut Ui<'_>, items: &mut Vec<String>) {
    if ui.button("清空").danger().clicked() {
        ui.open_dialog("clear");
    }
    let confirmed = ui
        .alert_dialog("clear", "清空列表？")
        .description("清空后无法恢复。")
        .confirm("清空")
        .danger()
        .confirmed();
    if confirmed {
        items.clear();
    }
}
```

| 弹出层 | 打开 | 关闭 |
|---|---|---|
| `popover(&trigger)`，用 `.side(Side::Top)` 和 `.align(Align::Center)` 设置位置 | 点击触发组件 | 在外部按下、Esc、选中菜单项、`close_popover()` |
| `hover_card(&trigger)`，位置设置同弹出框 | 指针停留在触发组件上，或键盘焦点移到触发组件 | 指针离开触发组件和卡片、Esc、在外部按下 |
| `dropdown_menu(&trigger)` | 按下触发组件；按住后在某一项上松开即选中 | 选中一项、再次按下触发组件、在外部按下、Esc |
| `context_menu(&target)` | 在目标上按次键 | 选中一项、在外部按下、Esc |
| `dialog(key)` | `open_dialog(key)` | `close_dialog(key)`、Esc、点击遮罩 |
| `alert_dialog(key, 标题)` | `open_dialog(key)` | 按下任一按钮、Esc |

在菜单或弹出框中，`ui.submenu("Export").children(|ui| …)` 声明一行，在它旁边打开下一级菜单：悬停、点击，或按 →、回车、空格时打开。按 ← 或 Esc 关闭它，选中一项会关闭它所在的每一级菜单。指针经过其他行移向已打开的子菜单时，子菜单保持打开；在某一行上停留片刻，才会换成那一行。

弹出层绘制在浮层中，位于界面其他内容之上，因此不会被所在容器裁剪。`ui.is_dialog_open(key)` 返回对话框是否打开，`ui.dialog_dismissed(key)` 返回用户是否在这一帧关闭了它（按 Esc、点击遮罩或点取消），区别于应用自己调用的 `close_dialog`。提示文字是每个组件都有的设置：`.tooltip("…")`。指针停留在组件上或键盘焦点在组件上时显示，按 Esc 关闭。它默认显示在组件下方，指针停留 100 毫秒后出现；`ui.tooltip_with(&response, "…").side(Side::Top).align(Align::Center).delay(Duration::from_millis(600))` 可以改到其他方位，并让它等得更久。在后面接 `.children(|ui| …)` 可以用自己声明的内容代替文字，例如标题下面加一行说明；文字仍然是辅助技术读到的内容。

提示消息显示在窗口边缘。事件发生时调用一次 `ui.toast`，框架会使消息保持显示数秒。提示消息可以带一个触发动作的按钮（见第 10 节）：

```rust
use cpui::Ui;

cpui::actions! {
    enum Command {
        Undo = "undo",
    }
}

fn delete(ui: &mut Ui<'_>, items: &mut Vec<String>, trash: &mut Vec<String>) {
    if ui.button("删除").danger().clicked() {
        trash.extend(items.drain(..));
        ui.toast("已删除").action("撤销", Command::Undo);
    }
    if ui.action(Command::Undo) {
        items.extend(trash.drain(..));
    }
}
```

如需提示消息持续显示到某项工作结束，添加 `.persistent()` 并指定 `.key(…)`，工作结束时调用 `ui.close_toast(key)` 关闭。

提示消息显示在右下角，最新一条在最前，其后露出前两条。指针悬停在堆叠上时，堆叠展开并完整显示每一条。`ui.set_toast_position(ToastPosition::TopCenter)` 将提示消息移到六个位置中的另一个。提示消息会自动避开安全区和集成标题栏；如果应用自己绘制了边栏，例如无边框窗口中的标题栏，用 `ui.set_toast_insets(edges)` 让提示消息也避开它，`edges` 表示它从窗口各边向内延伸多远。

## 8. 后台任务

耗时的工作应在其他线程执行，结果通过通道传回。工作完成后调用 `Waker::wake`，框架随即运行 `ui` 绘制新的一帧。

```rust
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use cpui::{App, Ui};

#[derive(Default)]
struct Loader {
    pending: Option<Receiver<String>>,
    text: Option<String>,
}

impl App for Loader {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if let Some(text) = self.pending.as_ref().and_then(|r| r.try_recv().ok()) {
            self.text = Some(text);
            self.pending = None;
        }
        let loading = self.pending.is_some();
        if ui.button("加载").loading(loading).clicked() {
            let (sender, receiver) = channel();
            let waker = ui.waker();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(1));
                let _ = sender.send(String::from("加载完成"));
                waker.wake();
            });
            self.pending = Some(receiver);
        }
        match &self.text {
            Some(text) => ui.text(text),
            None => ui.text(if loading { "正在加载…" } else { "尚未加载" }),
        };
    }
}
```

## 9. 自定义绘制

`ui.canvas` 提供一个 `Painter`，用于绘制矩形、线、圆、图标、文字和路径（`Path`，可填充或描边）。矩形可以统一圆角或分角圆角，矩形和路径可以用任意多个 `ColorStop` 的渐变填充。闭包立即执行并记录绘制命令。如果命令与上一帧相同，画布不会重绘。

```rust
use cpui::{Sizing, Ui};

fn sparkline(ui: &mut Ui<'_>, values: &[f32]) {
    ui.canvas(Sizing::FILL, 48).paint(|p| {
        let (w, h) = p.size();
        let accent = p.theme().accent;
        let step = w / (values.len().max(2) - 1) as f32;
        for (i, pair) in values.windows(2).enumerate() {
            let from = (i as f32 * step, h * (1.0 - pair[0]));
            let to = ((i + 1) as f32 * step, h * (1.0 - pair[1]));
            p.line(from, to, 2.0, accent);
        }
    });
}
```

如需完整的绘制接口（位图、多边形、裁剪），或内容规模较大，使用 `ui.custom_area`。其内容由 `App::paint` 通过 `Frame` 直接绘制。示例见 `Ui::custom_area`。
只有该区域的某部分需要重绘时才会调用它，一帧内可能调用多次，所以其中只做绘制。

自行排版的文字（例如编辑器中的文字）在 `ui` 中用 `ui.font_system()` 测量，得到的宽度、光标位置和字体度量与绘制它的 `Frame` 一致。`ui.scale_factor()` 给出每个逻辑像素对应的物理像素数，可用来按绘制时的尺寸准备图片。

## 10. 窗口

- `ui.set_title(…)` 设置标题，`ui.set_fullscreen(true)` 进入全屏，`ui.quit()` 关闭所有窗口并退出。
- `Options::min_size` 和 `Options::max_size` 限制用户能把窗口缩放到多小和多大。`Options::always_on_top(true)` 让窗口保持在其他窗口之上，之后可以用 `ui.set_always_on_top(…)` 切换，例如做一个固定按钮。Wayland、网页和移动端不支持置顶。
- `ui.focus_window()` 把窗口带到最前面，例如用户点了关于它的通知时。`ui.request_attention(Attention::Critical)` 在不抢焦点的情况下提醒用户：macOS 上 Dock 图标跳动，Windows 上任务栏按钮闪烁，直到窗口获得焦点或调用 `ui.cancel_attention()`。`ui.set_badge(3)` 在应用图标上显示一个数字：macOS 在 Dock 图标上，Windows 在任务栏按钮上；`ui.clear_badge()` 去掉它。提醒和角标都可以每帧调用，例如写成 `if waiting { … }`：没有变化的提醒或角标不产生任何开销。网页和移动端都不支持这三项，Linux 不支持角标。
- 系统通知由可选的 `cpui-notify` crate 提供，见[系统通知](notifications.md)。让应用只运行一个实例、在任何应用中都有效的快捷键和托盘图标，由可选的 `cpui-desktop` crate 提供，见[桌面集成](desktop.md)。
- `Options::integrated_title_bar(true)` 在 macOS 上让内容延伸到标题栏，标题栏只保留窗口按钮。用 `ui.title_bar_insets()` 让自己的顶栏避开这些按钮，并给顶栏加上 `.drag_window()`：拖动其中的空白处会移动窗口，双击空白处的效果与双击标题栏相同。其他平台保留系统标题栏。
- `Options::decorations(false)` 打开没有系统标题栏和边框的窗口，用于自绘顶栏或浮层。给界面的某一部分加上 `.drag_window()` 来移动窗口；可缩放的窗口仍然可以拖动边缘来缩放，但这部分里控件所在的地方除外，所以关闭按钮连角落也能按到。在 Windows 上，除透明窗口外，左、右、下边的缩放区在窗口外侧，贴边的滚动条可以正常点按；窗口带系统阴影，Windows 11 上还有圆角。顶栏上的按钮调用 `ui.minimize_window()`、`ui.set_window_maximized(…)` 和 `ui.request_close()`，后者像系统的关闭按钮一样先询问 `App::close_requested`；`ui.window_maximized()` 告诉最大化按钮是否该显示为还原，`ui.window_focused()` 告诉窗口是否处于激活状态，顶栏可以像系统标题栏一样在窗口未激活时变淡。在 Windows 上，右键顶栏空白处或按 Alt + 空格会弹出窗口菜单，`ui.show_window_menu(x, y)` 可以从顶栏里的应用图标弹出它。给最大化按钮加上 `.maximize_button()`，指针停留在它上面时 Windows 11 会显示贴靠布局。只需要移动窗口、点击和右键都由自己处理的部分，比如小悬浮窗的主体，在它被按住时调用 `ui.drag_window()`：指针移动超出点击的范围后窗口才跟着移动，没有移动就松开仍然算一次点击，右键也不会弹出窗口菜单。
- `Options::transparent(true)` 让窗口在界面没有绘制的地方露出后面的内容，例如圆角浮层的四周。这样的窗口没有自己的背景，需要背景的部分要自己加，例如 `.bg_surface()`。和不透明窗口一样，它只重绘有变化的部分，开销也基本相同。在 Windows 上这样的窗口没有标题栏和边框。X11 需要合成管理器；没有合成管理器时，窗口保持不透明。
- `Options::click_through(true)` 让指针穿过窗口，落到后面的内容上，之后可以用 `ui.set_click_through(…)` 切换。这样的窗口收不到点击，所以要在别的窗口里通过共用的状态把它关掉。`Options::focused(false)` 打开窗口时不抢键盘焦点（Windows、macOS），`Options::skip_taskbar(true)` 让窗口不出现在任务栏上（Windows）。`overlay` 示例把这些组合在一起。
- `ui.window_size()` 返回内容区的大小，可用于在窄窗口中切换布局。`ui.window_position()` 返回窗口在屏幕上的位置，`ui.set_window_position(x, y)` 和 `ui.set_window_size(宽, 高)` 移动窗口和改变窗口大小，例如让窗口在上次的位置打开。在第一帧里请求时，窗口直接在那里出现。`Options::centered()` 让窗口在主屏幕工作区的中间打开，有父窗口时在父窗口的中间打开。`Options::maximized(true)` 让窗口以最大化打开，`size` 和 `position` 是还原时回到的位置和大小：把 `ui.window_maximized()` 与它们一起保存，就能按上次的样子打开。Wayland 不提供窗口位置，也不允许窗口自己定位。
- `ui.monitors()` 列出各块屏幕，`ui.window_monitor()` 返回窗口所在的屏幕，包含屏幕范围、去掉菜单栏、Dock 或任务栏后的可用区域和缩放比，坐标与窗口位置相同，都是逻辑像素：可用于让恢复的窗口落在已连接的屏幕上，或把面板贴着屏幕边缘放。Wayland 上可用区域就是整块屏幕。
- `Ui` 提供 `raw-window-handle` 中的原生窗口句柄和显示句柄（重新导出为 `cpui::raw_window_handle`），供需要窗口的平台接口和库使用，例如给系统对话框指定父窗口。
- `ui.dropped_files()` 返回本帧拖放到窗口上的文件。`ui.files_hovering()` 返回是否有文件正被拖过窗口上方，可用于显示拖放提示。在 Windows 和 macOS 上，从其他程序拖入的文字和链接由 `ui.dropped_text()` 返回，`ui.text_hovering()` 用于拖放提示；此时指针就在拖放的位置，所以用控件的 `response.hovered()` 就能知道放在了哪个控件上，`text_input` 会把文字插入放下的位置。Linux 只报告文件。Windows 上以管理员身份运行的程序收不到普通权限程序拖来的内容，这是 Windows 对两者的隔离。
- `ui.drag_out(&response, || DragOut::text(..))` 让控件成为其他程序的文字或文件来源（Windows 和 macOS）。它和 `drag_source` 一样在按住并移动几个像素后开始，之后由系统接管拖动，并在指针旁显示带标签的小图；放下或取消后的下一帧，调用返回 `DragEnd::Dropped` 或 `DragEnd::Cancelled`。对方拿到的是副本，也可以放回本窗口。`DragOut::files` 按路径拖出文件。
- 文件对话框不阻塞界面。`ui.show_file_dialog(键, 对话框)` 在本帧结束后打开对话框。用户选择后，`ui.file_dialog_result(键)` 在之后的某一帧返回路径。用户取消时不返回结果；`ui.file_dialog_outcome(键)` 还能区分用户取消和系统无法显示对话框。

```rust
use std::path::PathBuf;

use cpui::{FileDialog, Ui};

fn open_button(ui: &mut Ui<'_>, files: &mut Vec<PathBuf>) {
    if ui.button("打开…").clicked() {
        let dialog = FileDialog::open_files().filter("图片", &["png", "jpg"]);
        ui.show_file_dialog("open", dialog);
    }
    if let Some(paths) = ui.file_dialog_result("open") {
        files.extend_from_slice(paths);
    }
}
```

- `ui.key_pressed(Key::Escape)` 和 `ui.shortcut_pressed(Shortcut::command('s'))` 用于检测按键。已由有焦点的组件或打开的弹出层处理的键不会再报告。例如，在输入框中按退格键只删除一个字符，不会同时触发应用自身的退格处理。实现命令时优先使用动作（见下文）。`ui.take_key(Key::Enter)` 让这个键不再交给其后声明的组件（包括有焦点的组件）：补全菜单可以接管 Enter 和方向键，下面的输入框继续接收输入。
- `ui.text_selection(&input)` 读取输入框的光标、选区以及光标在屏幕上的位置。`ui.replace_text(&input, 范围, 文字)` 和 `ui.select_text(&input, 范围)` 由应用修改输入框，用于工具栏、补全或插入上传结果，每次替换都是一个独立的撤销步骤。
- `ui.back_pressed()` 和 `ui.forward_pressed()` 报告鼠标或键盘上的后退键和前进键，用于在浏览历史中后退和前进。
- `ui.focus(&response)` 将键盘焦点移到指定组件，例如按 ⌘F 时移到搜索框。`.tab_stop(false)` 让组件不参与 Tab 切换，例如自绘标题栏上的窗口按钮：点击或 `ui.focus` 仍能聚焦它，按 Tab 会从它继续向后。`ui.clear_focus()` 从有焦点的组件收回键盘，供应用自己用 `ui.input()` 读取；点击、Tab 或对话框关闭会重新聚焦组件，所以在应用占用键盘期间要每帧调用。此时输入法无法组字。`ui.copy_text(文字)` 将文字写入系统剪贴板，`ui.clipboard_text()` 读取剪贴板中的文字。只在用户要求时读取，例如点击“粘贴”按钮时，不要每帧读取。`ui.clipboard_image()` 以 PNG 格式读取剪贴板中的图片（例如截图）及其尺寸，`ui.copy_image(图片)` 写入图片，图片可用 `ClipboardImage::from_png` 或 `ClipboardImage::from_bitmap` 创建；`response.pasted()` 报告用户在输入框中粘贴了内容，即使剪贴板中只有图片、没有文字。
- 如需在用户关闭窗口时保持窗口打开（例如先询问是否保存），在 `App::close_requested(窗口)` 中返回 false。示例见 `App`。在 macOS 上，通过“退出”菜单项、⌘Q 或程序坞退出时，也会这样逐个询问每个窗口，全部同意才退出。

### 动作和键位

同时对应快捷键、按钮和菜单项的命令，只需作为一个动作声明一次。键位表将按键绑定到动作。用 `.action(…)` 绑定的按钮和菜单项会触发该动作并显示其快捷键，动作停用时随之停用。动作每触发一次，`ui.action(…)` 返回一次 true，因此命令只需在一处处理。

```rust,no_run
use cpui::{App, Keymap, Options, Ui};

cpui::actions! {
    /// 编辑器的命令；名字用于键位文本。
    enum Command {
        Save = "save",
        Rescan = "rescan",
    }
}

struct Editor {
    busy: bool,
}

impl App for Editor {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.set_action_enabled(Command::Rescan, !self.busy);
        if ui.action(Command::Save) {
            // 保存。
        }
        if ui.action(Command::Rescan) {
            self.busy = true;
        }
        ui.row().gap(8).children(|ui| {
            ui.button("保存").primary().action(Command::Save);
            ui.button("重新扫描").outline().action(Command::Rescan);
        });
    }
}

fn main() -> Result<(), cpui::Error> {
    let keymap = Keymap::new()
        .bind("mod-s", Command::Save)
        .bind("f5", Command::Rescan)
        .bind("mod-r", Command::Rescan);
    cpui::run(Options::new("编辑器").keymap(keymap), Editor { busy: false })
}
```

- 按键写作修饰键加按键，以 `-` 连接。`mod` 在 macOS 和 iOS 上表示 Command，在其他平台上表示 Ctrl。`cmd` 只存在于 Apple 平台，因此同一张键位表可以包含各平台各自的键。`ctrl`、`alt`、`shift` 在所有平台上含义相同。键名见 `Shortcut::parse`。`shortcut.to_text()` 将快捷键写成这种形式，供注册系统级快捷键或菜单快捷键的库使用。
- 由有焦点的组件处理的键不会触发动作，例如输入框中的 ⌘A 和字符键、焦点在按钮上时的回车。模态对话框打开时，按键只触发在对话框内部查询的动作。
- `ui.trigger(a)` 触发动作，例如从命令面板触发。`ui.key_for(a)` 返回动作的第一个快捷键，用于显示提示。`Command::all()` 列出全部动作。
- 用户可以重新配置快捷键。`defaults.with_overrides::<Command>(&text)` 解析形如 `rescan = f5, mod-r` 的文本（每行一个动作，`#` 表示注释），并报告无法使用的行。`keymap.to_text::<Command>()` 将键位表写成相同格式的文本。文件的存放位置由应用决定。`ui.set_keymap(keymap)` 使修改后的键位表立即生效。
- 框架提供的文字（例如警告对话框的按钮和编辑菜单）来自 `Locale`，用 `Options::locale` 或 `ui.set_locale` 设置。内置语言以及如何翻译应用，见[国际化](i18n.md)。

菜单栏列出相同的动作。每个菜单项显示动作的快捷键，动作停用时随之停用：

```rust
use cpui::Ui;

cpui::actions! {
    enum Command {
        Save = "save",
        Quit = "quit",
    }
}

fn menus(ui: &mut Ui<'_>) {
    ui.menu_bar().children(|ui| {
        ui.menu("文件").children(|ui| {
            ui.menu_label("文档");
            ui.menu_item("保存").action(Command::Save);
            ui.menu_separator();
            ui.menu_item("退出").action(Command::Quit);
        });
    });
}
```

### 多窗口

一个应用可以打开多个窗口，它们共用同一个 `App`。每个窗口绘制一帧时调用 `ui`，`ui.window()` 返回当前正在构建的窗口。每个窗口有各自的焦点、滚动位置和过渡动画。一个窗口处理输入后，其他窗口随之重新构建，使共用的状态在各窗口中保持一致。主题和深浅色对所有窗口生效。

```rust
use cpui::{App, Options, Ui, Window};

#[derive(Default)]
struct Viewer {
    zoom: f64,
}

impl App for Viewer {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let inspector = Window::named("inspector");
        if ui.window() == inspector {
            ui.slider(&mut self.zoom, 0.5..=4.0);
            if ui.button("关闭").clicked() {
                ui.close_window();
            }
            return;
        }
        ui.text(format_args!("缩放 {:.0}%", self.zoom * 100.0));
        if !ui.is_window_open(inspector) && ui.button("检查器…").clicked() {
            ui.open_window(inspector, Options::new("检查器").size(280, 160));
        }
    }
}
```

- `ui.open_window(窗口, 选项)` 在本帧结束后打开窗口；窗口已打开时将其移到最前，最小化时先恢复；用 `Options::focused(false)` 打开的窗口只恢复，不抢键盘焦点。`Window::named(键)` 按名字区分窗口。同一种窗口打开多个时，使用 `Window::named(("文档", 编号))`。
- `ui.close_window()` 关闭正在构建的窗口。最后一个窗口关闭后程序退出，除非 `App::update` 让它继续运行（见下文）。主窗口可以先于其他窗口关闭。
- `Options::parent(窗口)` 打开从属于另一个窗口的窗口，例如它的设置窗口或工具面板：始终位于那个窗口上方，随它一起最小化和隐藏、不能单独最小化，并在它之前关闭。用户关闭父窗口时，先对它上方的窗口询问 `App::close_requested`。需要让用户在某个窗口里先作答时，请改用该窗口内的对话框。
- `ui.hide_window()` 隐藏窗口但不关闭它，例如托盘应用：滚动位置、正在编辑的文字等状态都保留，隐藏期间不绘制。`Options::visible(false)` 让窗口以隐藏状态打开。再次打开它、`app.show_window(窗口)` 和 `app.focus_window(窗口)` 会显示它，`app.is_window_visible(窗口)` 返回它是否显示。Wayland 上窗口显示后不能再隐藏。
- 字体和字形缓存由所有窗口共用，因此每个新增窗口的开销主要是其自身的呈现缓冲区。
- iOS 和 Android 只支持一个窗口，打开更多窗口的请求会被忽略。完整程序见 `windows` 示例。

### 不开窗口运行

托盘或菜单栏应用用 `cpui::run_in_background` 代替 `run` 启动，不打开窗口。`App::update` 在应用启动时、被 `Waker` 唤醒时和有窗口关闭后运行，没有窗口打开时也会运行。应用在这里读取其他线程发来的消息，例如托盘图标的点击，并打开或关闭窗口。其他线程只发送消息并唤醒应用：

```rust,no_run
use std::sync::mpsc::{Receiver, channel};

use cpui::{App, AppControl, Options, Ui, Window};

enum Message {
    ShowHistory,
    Quit,
}

#[derive(Default)]
struct Messages {
    inbox: Option<Receiver<Message>>,
}

impl App for Messages {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("最近的消息");
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        let inbox = self.inbox.get_or_insert_with(|| {
            let (sender, inbox) = channel();
            let waker = app.waker();
            // 把发送端和唤醒器交给托盘图标的点击处理，或监听套接字的线程。
            std::thread::spawn(move || {
                let _ = sender.send(Message::ShowHistory);
                waker.wake();
            });
            inbox
        });
        for message in inbox.try_iter() {
            match message {
                Message::ShowHistory => {
                    let options = Options::new("历史").size(360, 480);
                    app.open_window(Window::named("history"), options);
                }
                Message::Quit => app.quit(),
            }
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run_in_background(Options::new("消息"), Messages::default())
}
```

- `update` 默认在没有窗口打开时退出，所以最后一个窗口关闭后应用结束。改写了它的应用会一直运行，直到调用 `app.quit()` 或 `ui.quit()`。
- `app.open_window(窗口, 选项)` 打开窗口，或将已打开的窗口移到最前，也可以重新打开 `Window::MAIN`。`app.close_window(窗口)` 关闭指定窗口，`app.request_close(窗口)` 先询问 `App::close_requested` 再关闭，`app.hide_window(窗口)` 和 `app.show_window(窗口)` 隐藏和显示窗口，`app.focus_window(窗口)` 将已打开的窗口带到最前，隐藏或最小化时也会先显示或恢复。
- 窗口关闭后，其窗口、渲染器和缓冲区随之释放；最后一个窗口关闭时，字形缓存也会释放。第一个窗口查到的系统字体信息会保留给之后的窗口。
- 在 macOS 上，用户点击正在运行的应用的程序坞图标时，`app.reopened()` 为真，这时通常在没有窗口时打开一个。在应用包的 `Info.plist` 中设置 `LSUIElement` 可以隐藏程序坞图标。iOS、Android 和网页不提供 `run_in_background`。

## 11. 测试

可选的 `cpui-test` crate 把应用放进测试台里运行：按角色和名称查找组件，像用户那样点击和输入，使用自己的时钟，并把画出的内容与参考图对比。见[测试](testing.md)。

测试台建立在两个公开类型之上，需要更多能力的测试，或把界面画到窗口以外的宿主，可以直接使用它们。界面可以在不打开窗口的情况下逐帧驱动：`Offscreen` 是绘制目标，`Context` 保存界面状态并接收输入。

```rust
use cpui::{App, Context, Offscreen, Theme, Ui};

struct Counter(u32);

impl App for Counter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if ui.button("加一").clicked() {
            self.0 += 1;
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    let mut target = Offscreen::new(200.0, 100.0, 1.0)?;
    let mut ctx = Context::new(Theme::light());
    let mut app = Counter(0);
    ctx.frame(&mut target, &mut app);

    ctx.input.pointer = Some((10.0, 10.0));
    ctx.input.pressed = true;
    ctx.frame(&mut target, &mut app);
    ctx.input.released = true;
    ctx.frame(&mut target, &mut app);
    assert_eq!(app.0, 1);
    Ok(())
}
```

`target.snapshot()` 返回最近一帧的像素，用于截图对比。`ctx.accessibility()` 返回无障碍树，可在其中按角色和名称查找组件。

`Offscreen::new_transparent` 创建不画窗口背景、保留逐像素透明度的目标，供自行合成界面的宿主使用，例如叠加在游戏画面上的纹理。它的快照是预乘透明度的像素；与上一帧画出内容相同的帧不会重画，其 `FrameOutput::damaged` 为 0，宿主无需重新上传。

`Offscreen::new` 使用系统字体。`Offscreen::with_fonts` 使用指定的字体，例如嵌入程序、各台机器一致的字体；浏览器没有自带字体，那里的目标要用它创建，需要保留透明度时再接 `transparent(true)`。之后要换字体，新建一个目标即可，界面状态保存在 `Context` 里。

## 12. 接下来

- [`layout.md`](layout.md)：尺寸规则、对齐、换行、滚动和浮层。
- [`theming.md`](theming.md)：设计令牌（主题里有名字的各项取值）、深浅色和自定义主题。
- [`widgets.md`](widgets.md)：自定义组件的三种写法。
- [`distribution.md`](distribution.md)：安装包、代码签名和公证。
- 示例程序：`cargo run --release -p cpui --example gallery` 展示全部组件。其他示例有 `hello`、`list`、`canvas`、`theme` 和 `windows`。
- 接口文档：`cargo doc -p cpui --open`。每个组件和类型都附有可运行的示例。
