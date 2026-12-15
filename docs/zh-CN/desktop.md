# 桌面集成

[English](../desktop.md) | 简体中文

可选的 `cpui-desktop` crate 提供系统在窗口之外给桌面程序的能力。它适合“无论启动多少次都只有一个窗口”的应用：比如把第二个文件打开在已有窗口里的编辑器，或者再次启动时自己回到前台的工具，或者在托盘里等一个按键或一次点击的工具。

| 功能 | 作用 |
|---|---|
| `SingleInstance` | 让应用只有一个运行中的进程，并把之后启动的参数交给它 |
| `GlobalShortcuts` | 注册无论哪个应用拿着键盘都有效的按键 |
| `Tray` | 菜单栏或通知区域里的图标，带提示文字和菜单 |

| 平台 | 如何找到运行中的实例 | 要求 |
|---|---|---|
| macOS、Linux 和 BSD | 文件锁，加上用户自己目录里的 Unix 套接字 | 无 |
| Windows | 其他用户不能写入的命名管道 | 无 |
| Android、iOS、网页 | 不需要：系统本来只运行一个实例，`acquire` 总是持有它 | 无 |

| 平台 | 如何注册快捷键 | 要求 |
|---|---|---|
| macOS | Carbon 热键 | 无；在主线程创建 |
| Windows | `RegisterHotKey` | 交互式桌面会话 |
| Linux 和 BSD，X11 | 在 X 服务器上抓取按键 | 无 |
| Linux 和 BSD，Wayland | 桌面 portal 的全局快捷键 | 桌面的 portal 支持全局快捷键 |
| Android、iOS、网页 | 不可用：`GlobalShortcuts::new` 返回 `Error::Unavailable` | |

| 平台 | 图标在哪里 | 要求 |
|---|---|---|
| macOS | 菜单栏里的 `NSStatusItem`，带 `NSMenu` | 无；在主线程创建 |
| Windows | 通知区域 | 交互式桌面会话 |
| Linux 和 BSD | 会话总线上的 `StatusNotifierItem` 和 `dbusmenu` | 能承载状态图标的面板；GNOME 需要扩展 |
| Android、iOS、网页 | 不可用：`Tray::new` 返回 `Error::Unavailable` | |

## 1. 准备

```toml
[dependencies]
cpui = "0.3.0"
cpui-desktop = "0.3.0"
```

## 2. 单实例

在 `main` 里最先调用 `SingleInstance::acquire`，传入应用的名字。它要么让当前进程成为实例，要么把这次启动的参数交给已有的实例，并告诉你是哪一种：

```rust,no_run
use cpui::{App, AppControl, Options, Ui, Window};
use cpui_desktop::{Acquired, SingleInstance};

struct Notes {
    instance: SingleInstance,
    opened: Vec<String>,
}

impl App for Notes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        for path in &self.opened {
            ui.text(path);
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.instance.wake_with(app.waker());
        for activation in self.instance.activations() {
            let paths = activation.args().iter().map(|arg| arg.to_string_lossy());
            self.opened.extend(paths.map(String::from));
            app.focus_window(Window::MAIN);
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    let instance = match SingleInstance::acquire("com.example.notes") {
        Ok(Acquired::Held(instance)) => instance,
        // 已有实例在运行并拿到了参数：这里没有别的事要做。
        Ok(Acquired::Forwarded) => return Ok(()),
        Err(error) => panic!("cannot tell whether another instance runs: {error}"),
    };
    cpui::run(Options::new("Notes"), Notes { instance, opened: Vec::new() })
}
```

- 名字用来标识应用，所以应用的每次启动都必须用同一个，也不能与其他应用重名。用你拥有的域名反写，如 `com.example.notes`。名字是按用户区分的：另一个用户运行同一个应用，是另一个实例。
- 在任何窗口打开之前调用 `acquire`，这样被拒绝的那次启动不会留下痕迹。`SingleInstance` 要在程序运行期间一直保存：丢弃它，下一次启动就会取代它。
- 要重启应用，先丢弃 `SingleInstance`，再启动新进程。启动得太早，新进程会发现旧进程还占着名字，把参数交给它然后退出，等旧进程退出后应用就消失了。
- 进程无论如何结束，系统都会收回这个占用。崩溃不会留下妨碍下一次启动的东西。

重启的写法：

```rust,no_run
use cpui::AppControl;
use cpui_desktop::SingleInstance;

fn restart(app: &mut AppControl<'_>, instance: &mut Option<SingleInstance>) -> std::io::Result<()> {
    // Let go of the name first: the new process would hand its arguments to this one and exit.
    drop(instance.take());
    let program = std::env::current_exe()?;
    std::process::Command::new(program).args(std::env::args_os().skip(1)).spawn()?;
    app.quit();
    Ok(())
}
```

## 3. 之后的启动交来什么

发现已有实例的那次启动，会把自己启动时的参数（不含程序自己的名字）和启动时所在的目录发给它。实例在 `App::update` 里读取，`update` 会在 `wake_with` 的唤醒器被唤醒时运行：

- `instance.wake_with(app.waker())` 可以在每次运行 `update` 时调用：只保留第一个唤醒器。不调用它，启动到来时没有东西唤醒 `update`，只有别的原因运行它时才会读到。
- `instance.activations()` 按先后返回上次调用以来的启动，每个是带 `args()` 和 `cwd()` 的 `Activation`。在第一次 `wake_with` 之前到达的也会返回。
- 参数里的路径相对于 `cwd()`：打开前先拼接，如 `activation.cwd().join(arg)`，绝对路径会保持原样。
- 参数按系统保存的样子原样传递，所以不是 UTF-8 的文件名也能完整到达。

除了文件还接受选项的应用，可以只交出文件：用 `SingleInstance::acquire_with(name, files)` 代替 `acquire(name)`。

让窗口回到前台由应用自己负责：像上面那样调用 `app.focus_window(Window::MAIN)`，它也会显示应用隐藏起来的窗口，比如收在托盘里的。在 Windows 上，这次启动会允许实例回到前台，否则系统会拒绝没有拿到用户最近一次输入的进程这么做。

## 4. 无法判断实例时

`acquire` 在两种情况下返回错误，应用自己决定是否仍然运行：

- `Error::Unavailable`：系统没有可以放置占用的地方，比如没有用户可写的目录，或者系统拒绝了管道。
- `Error::Unreachable`：有实例占着名字，但没有接收参数：几秒内没有应答（比如它卡住了），或者在 Windows 上它以管理员权限（提权）运行，而这次启动没有。

继续运行会失去“只有一个实例”的保证，对多数应用来说比不启动更好。把错误显示在窗口里或写进日志。

## 5. 全局快捷键

`GlobalShortcuts` 注册无论哪个应用拿着键盘都有效的按键，比如从托盘把窗口带到前面。只创建一次，在程序运行期间一直保存，并像单实例那样在 `App::update` 里读取它报告的事件：

```rust,no_run
use cpui::{App, AppControl, Options, Shortcut, Ui, Window};
use cpui_desktop::{Event, GlobalShortcuts};

struct Launcher(GlobalShortcuts);

impl App for Launcher {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("Press Ctrl+Shift+Space in any application.");
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        self.0.wake_with(app.waker());
        for event in self.0.events() {
            if let Event::Pressed(_) = event {
                app.focus_window(Window::MAIN);
            }
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shortcuts = GlobalShortcuts::new("com.example.Launcher")?;
    let summon = Shortcut::parse("mod-shift-space").unwrap();
    shortcuts.register(summon, "Bring the launcher forward")?;
    cpui::run(Options::new("Launcher").app_id("com.example.Launcher"), Launcher(shortcuts))?;
    Ok(())
}
```

- 快捷键就是 `cpui` 给菜单用的 `Shortcut`，如 `Shortcut::parse("mod-shift-space")`。`mod` 在 macOS 上是 Command，其他平台是 Control；`cmd` 只用于 macOS。
- 按键可以是字母、数字、`` `-=[]\;',./ `` 之一，或 Backspace、Delete、Insert、方向键、Home、End、Enter、Tab、Space、Escape、PageUp、PageDown、F1 到 F12。字母和数字指当前键盘布局下不加修饰键就能输入它的那个键。其他按键返回 `Error::Unsupported`。
- `register(shortcut, description)` 在其他应用或本应用已经占用这个快捷键时返回 `Error::Taken`。`description` 说明它的作用，只有 Wayland 会把它显示给用户。
- `events()` 对每次按下返回一个 `Event::Pressed(shortcut)`，无论当时哪个应用拿着键盘。按住不放不会重复触发，也没有松开事件，因为 Windows 没有。
- `unregister(shortcut)` 释放一个快捷键，丢弃 `GlobalShortcuts` 释放全部。
- 系统会在应用看到之前先处理一些快捷键，`register` 可能接受它们却永远收不到，比如 Linux 上切换到控制台的 Ctrl+Alt+F1 到 F12。

在系统没有办法注册快捷键的地方，`GlobalShortcuts::new` 返回带原因的 `Error::Unavailable`：portal 不支持全局快捷键的 Wayland 桌面、没有显示服务、macOS 上不是主线程，以及 Android、iOS 和网页。

### 在 Wayland 上

按键由桌面掌管。它通过 portal 绑定快捷键，可能询问用户，用户可以选别的键或不选，而且这些在 `register` 返回时还不知道。被它拒绝的快捷键以 `Event::Rejected(shortcut)` 到达，可以重新注册。用户选的键不一定是应用要的那个，所以显示快捷键的应用应当引导用户去桌面的设置里查看。

portal 通过应用 id 认识应用。这个 id 就是传给 `GlobalShortcuts::new` 和 `Options::app_id` 的 `app_id`，并且必须是应用 desktop 文件去掉 `.desktop` 后的名字，如 `com.example.Launcher.desktop`。不在沙箱里的程序，这个文件要装在桌面能找到的地方，即 `~/.local/share/applications` 或 `/usr/share/applications`。没有它，较新的 portal 会拒绝这个应用，每个快捷键都以 `Event::Rejected` 到达。

## 6. 托盘图标

`Tray` 是菜单栏或通知区域里的图标，适合没有窗口也继续运行、或者把窗口藏起来的程序。在事件循环运行的 `App::update` 里创建它，图标要留多久就保留多久，并在那里读取用户对它的操作。一开始没有窗口的程序用 `cpui::run_in_background` 启动，再从图标打开窗口：

```rust,no_run
use cpui::{App, AppControl, Bitmap, Options, Ui, Window};
use cpui_desktop::{Tray, TrayEvent, TrayItem, TrayMenu};

fn icon() -> Bitmap {
    // 一个蓝色方块：应用用 `Bitmap::from_png` 加载自己的图标。
    Bitmap::from_rgba(32, 32, [37, 99, 235, 255].repeat(32 * 32)).expect("32 × 32 pixels")
}

#[derive(Default)]
struct Notes {
    tray: Option<Tray>,
    tried: bool,
}

impl App for Notes {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.text("Notes");
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        if !self.tried {
            self.tried = true;
            match Tray::new("com.example.Notes", &icon()) {
                Ok(tray) => {
                    tray.wake_with(app.waker());
                    tray.set_tooltip("Notes");
                    tray.set_menu(
                        &TrayMenu::new()
                            .item(TrayItem::new("open", "Open Notes"))
                            .separator()
                            .item(TrayItem::new("quit", "Quit")),
                    );
                    self.tray = Some(tray);
                }
                // 没有放图标的地方：改为显示窗口。
                Err(_) => app.open_window(Window::MAIN, Options::new("Notes")),
            }
        }
        let events: Vec<_> = self.tray.iter().flat_map(Tray::events).collect();
        for event in events {
            match event {
                TrayEvent::Clicked => app.open_window(Window::MAIN, Options::new("Notes")),
                TrayEvent::Menu(id) if id == "open" => {
                    app.open_window(Window::MAIN, Options::new("Notes"));
                }
                TrayEvent::Menu(id) if id == "quit" => app.quit(),
                _ => {}
            }
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run_in_background(Options::new("Notes"), Notes::default())
}
```

- 图标是 `Bitmap`，和 `Options::icon` 一样。它按系统要求的大小绘制，是 16 到 32 像素，所以至少给 32 × 32。`tray.set_icon(&bitmap)` 可以更换。
- 在 macOS 上，只含黑色和透明像素的图标是模板图像，菜单栏会按需要的颜色绘制它：深色菜单栏上是白色。其他图标按原样绘制。
- `set_tooltip(text)` 设置指针停在图标上时显示的文字。
- `set_menu(&menu)` 设置由系统绘制的菜单。`TrayMenu` 里有菜单项、分隔线和子菜单，菜单项带一个 id，用户选中时它以 `TrayEvent::Menu(id)` 回来。菜单项可以用 `.checked(bool)` 带勾选标记，用 `.disabled(true)` 变灰。选中并不会自己切换什么：要改变菜单项显示的内容，就设置一个新菜单。
- `events()` 返回每一个 `TrayEvent::Clicked` 和 `TrayEvent::Menu(id)`，`wake_with` 让它们到来时运行 `App::update`，和其他功能一样。
- 丢弃 `Tray` 会移除图标。

在没有地方放图标时，`Tray::new` 返回带原因的 `Error::Unavailable`：Windows 上没有交互式桌面的进程、没有承载状态图标的面板的 Linux 桌面、macOS 上不是主线程，以及 Android、iOS 和网页。没有图标就什么都做不了的程序，比如一开始没有窗口的程序，应当在这时显示窗口或者告诉用户。

### 点击会做什么

各个系统对点击图标有自己的想法，`Tray` 遵循它：

| 平台 | 点击 | 右键点击 |
|---|---|---|
| macOS | 打开菜单，不产生 `Clicked`；没有菜单时才是 `Clicked` | 打开菜单 |
| Windows | `Clicked`，用键盘选中图标时也是 | 打开菜单 |
| Linux，Plasma 和其他面板 | `Clicked` | 打开菜单 |
| Linux，GNOME | 打开菜单；双击是 `Clicked` | 打开菜单 |

所以用 `Clicked` 打开窗口的程序，在菜单里也要有同样的菜单项：它是 macOS 和 GNOME 上唯一的入口，也不会让用户在点击另有作用的地方找不到入口。

## 7. 各平台

### macOS

从 Finder 或 Dock 再次打开应用，会让运行中的那个回到前台，不会启动第二个进程，所以 `SingleInstance` 主要针对从终端、脚本或直接运行可执行文件的文件管理器启动的程序。用“打开方式”打开的文件，或拖到 Dock 图标上的文件，会作为系统事件而不是参数到达应用，这里不会报告。

快捷键用的是系统的热键，不需要用户授权。快捷键跟随当前的键盘布局：一个键输入的字母随布局而变，每次 `register` 都会重新查找这个键。`GlobalShortcuts::new` 必须在主线程调用，`cpui::run` 也是如此。

图标是 `NSStatusItem`，`Tray::new` 在事件循环运行之后于主线程创建它，也就是在 `App::update` 里。菜单栏在放不下时会把它藏起来，比如在刘海下面，用户也可以在系统设置里把它关掉，而且没有办法查询它是否显示。没有其他入口的应用应当保留一个容易找到的入口，比如 Dock 菜单里的一项。

### Windows

管道的名字里包含用户名，并且拒绝其他机器。它使用系统的默认访问权限：其他用户可以读它，但不能写入；管理员和系统本身可以写入。

提权运行的实例不接收未提权的启动，即使是同一个用户：这次启动得到 `Error::Unreachable`，需要用户关掉其中一个。反过来可以，提权的启动可以把参数交给普通实例。让普通进程向提权进程发送参数，等于越过提权本身要守住的边界。

管道名在整台机器上共享。在多人同时使用的机器上，其他用户可以打开这个管道，让一次启动被拖住几秒；也可以在应用启动前抢先创建同名管道，之后的启动会把参数交给它。单实例防的是自己启动两次，不是同一台机器上的其他用户。

快捷键用的是热键，系统把它留给用户的桌面。在没有交互式窗口站的进程里，比如服务，`GlobalShortcuts::new` 返回 `Error::Unavailable`。

图标在通知区域里，Windows 起初可能把新图标放进溢出区，由用户把它移到可见处。应用既不能代为操作，也无法得知是否已经移动，所以不要指望图标一定被看到。Explorer 重启后图标会被重新添加。菜单是系统自己的，使用系统给菜单的颜色。

### Linux 和 BSD

文件放在系统为每个用户创建的 `$XDG_RUNTIME_DIR` 里；没有它时，放在临时目录下的 `cpui-<用户 id>` 目录里，该目录只有用户本人可进入。不是本人的目录，或别人能进入的目录，都会被拒绝。进程结束后锁文件会留下，它是空的，下一次启动会继续使用。

在 Wayland 上，窗口只能因为用户自己的操作而获得焦点，所以 `app.focus_window` 在那里只会请求注意（比如任务栏闪烁），不会把窗口带到前面。

快捷键在 X11 上向 X 服务器抓取，因此只要桌面运行着它就能用；在 Wayland 上如上所述走 portal，只有桌面的 portal 支持全局快捷键才可用，wlroots 的 portal 不支持。抓取会忽略 Caps Lock、Num Lock 和 Scroll Lock，所以它们开着时快捷键照样有效。

图标是带 `dbusmenu` 的 `StatusNotifierItem`，由桌面的面板绘制，Wayland 和 X11 上都一样。承载状态图标的面板都会显示它，比如 KDE Plasma、Cinnamon、XFCE 和 Waybar 的面板。GNOME 没有 AppIndicator 扩展就没有这样的面板，`Tray::new` 会返回 `Error::Unavailable`。面板重启时，比如 shell 重启，会再次被告知这个图标。菜单由面板绘制，所以外观和按键都是桌面的。提示文字也由面板显示，并不是每个面板都显示。
