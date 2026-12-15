# 系统通知

[English](../notifications.md) | 简体中文

可选的 `cpui-notify` crate 用来显示系统通知：系统在所有应用旁边弹出、并保留在通知中心里的横幅。当应用在等待用户、而用户正在别处工作时使用它，例如智能体需要批准，或者有人请求审阅。用户点击通知即可回到窗口。

| 平台 | 服务 | 要求 |
|---|---|---|
| macOS 13 及以上 | `UNUserNotificationCenter` | 应用包；用户授权 |
| iOS 16 及以上 | `UNUserNotificationCenter` | 用户授权 |
| Windows 10 及以上 | Toast 通知 | 无；会为当前用户注册应用 ID |
| Linux 和 BSD | `org.freedesktop.Notifications` | 会话总线和通知服务 |
| Android、网页 | 无 | `Notifications::new` 返回 `Error::Unsupported` |

## 1. 准备

```toml
[dependencies]
cpui = "0.3.0"
cpui-notify = "0.3.0"
```

用 `ui.waker()` 返回的唤醒器创建一个 `Notifications`，保存在应用中。用户点击通知时，唤醒器会请求新的一帧。创建可能失败，例如 Linux 上没有通知服务时，因此保留这个错误，用来说明为什么没有通知：

```rust,no_run
use cpui::{App, Options, Ui};
use cpui_notify::{Error, Notification, Notifications};

#[derive(Default)]
struct Console {
    notifications: Option<Result<Notifications, Error>>,
}

impl App for Console {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        let waker = ui.waker();
        let notifications =
            self.notifications.get_or_insert_with(|| Notifications::new("Console", waker));
        let Ok(notifications) = notifications else {
            return;
        };
        if ui.button("请求批准").clicked() {
            let notification = Notification::new("需要批准").body("要执行数据库迁移吗？");
            let _ = notifications.send("task-42", notification);
        }
        for _key in notifications.clicked() {
            ui.focus_window();
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    cpui::run(Options::new("Console"), Console::default())
}
```

`Notifications::new` 的第一个参数是应用名称，Windows 和 Linux 会在每条通知上显示它。macOS 和 iOS 显示的是应用包的名称。

`Notifications` 可以用 `Arc` 在线程之间共享，后台任务开始等待时可以自己发送通知。

## 2. 发送、替换和移除

通知有一个标题和一段可选的正文，以应用选定的键发送，例如正在等待的任务的 ID：

```rust,no_run
# use cpui_notify::{Notification, Notifications};
# let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
let notification = Notification::new("请求审阅").body("src/main.rs，12 行");
notifications.send("review-7", notification)?;

// 用同一个键发送会替换正在显示的通知。
let notification = Notification::new("请求审阅").body("src/main.rs，30 行");
notifications.send("review-7", notification)?;

// 已在窗口中处理，通知不再需要。
notifications.remove("review-7");
# Ok::<(), cpui_notify::Error>(())
```

- 键是字符串，因为它要经过系统、随通知一起保存，`clicked()` 会原样返回它。键要简短：Windows 会把超过 64 个字符的键换成哈希值。
- `notifications.clear()` 移除应用的所有通知。在 Linux 上只能移除通过这个 `Notifications` 发送的通知。
- 应用退出后通知仍会保留，直到用户或系统移除它们。需要收回时，在退出前调用 `clear()`。
- `Notification::silent(true)` 让通知不播放系统提示音。

## 3. 点击

`notifications.clicked()` 返回上次调用以来被点击的通知的键。每一帧都调用它，并用 `ui.focus_window()` 把窗口带到前面：

```rust,no_run
# use cpui_notify::Notifications;
# let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
# let mut open_task: Option<String> = None;
# cpui::doctest::show(move |ui| {
for key in notifications.clicked() {
    ui.focus_window();
    open_task = Some(key);
}
# });
```

应用运行时才能收到点击。应用退出后：

- macOS 和 iOS 上，点击通知会启动应用，但不一定能报告这次点击。
- Windows 上，点击没有效果：没有 COM 激活器的应用不能由通知启动。
- Linux 上，点击没有效果。

## 4. 授权

`notifications.permission()` 返回 `Permission::Granted`、`Permission::Denied` 或 `Permission::Undetermined`：

- macOS 和 iOS 只询问用户一次。`notifications.request_permission()` 发起询问；答复稍后到达，届时唤醒器请求新的一帧，`permission()` 返回结果。如果没有调用它，第一次 `send` 会先询问，得到允许后再显示通知。在 macOS 上，询问一出现状态就显示为拒绝，直到用户在询问中或系统设置里允许通知。
- Windows 上，用户可以在设置中关闭应用的通知，此时状态为拒绝。Windows 不会询问。
- Linux 没有授权，状态总是允许。

通知被拒绝时，`send` 返回 `Error::Denied`，应用可以显示它，并提示用户到系统设置中开启。不会发生 panic。

```rust,no_run
# use cpui_notify::{Notifications, Permission};
# let notifications = Notifications::new("Console", cpui::Waker::new(|| {})).unwrap();
# cpui::doctest::show(move |ui| {
match notifications.permission() {
    Permission::Undetermined => {
        if ui.button("需要批准时通知我").clicked() {
            notifications.request_permission();
        }
    }
    Permission::Denied => {
        ui.text("通知已关闭，请在系统设置中开启。").muted();
    }
    _ => {}
}
# });
```

## 5. 应用在前台时

默认情况下，应用在前台时不显示通知：窗口已经显示了通知要说的内容，横幅只会打断用户、重复一遍。`Notification::show_in_front(true)` 让通知照常显示，适合窗口里看不到的消息。

- macOS 和 iOS 每次都会询问应用；没有 `show_in_front` 时，通知既不显示，也不保留在通知中心。
- Windows 上，进程的某个窗口在前台时不发送通知。
- Linux 的通知服务自行决定是否显示。

## 6. 各平台

### macOS

通知需要带有 Bundle ID 的应用包：macOS 用它识别应用，并以它保存授权。用 `cargo run` 启动的程序没有应用包，`Notifications::new` 返回 `Error::NotBundled`。打包后的应用有应用包，见[分发](distribution.md#3-macos)，cargo-packager 配置中的 `identifier` 就是 Bundle ID。

开发时一个最小的应用包就够了。下面运行本 crate 的示例：

```sh
cargo build -p cpui-notify --example notify
mkdir -p target/Notify.app/Contents/MacOS
cp target/debug/examples/notify target/Notify.app/Contents/MacOS/
cat > target/Notify.app/Contents/Info.plist <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key>
    <string>dev.example.notify</string>
    <key>CFBundleName</key>
    <string>Notify</string>
    <key>CFBundleExecutable</key>
    <string>notify</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
</dict>
</plist>
EOF
codesign --force --sign - target/Notify.app
open target/Notify.app
```

`codesign --sign -` 不用证书签名，在构建它的机器上就够用。不要把应用包放在 `/tmp` 这类临时目录：系统拒绝 Launch Services 不认识的应用包发送通知，此时 `send` 返回带有系统消息的 `Error::System`。

### iOS

iOS 应用总是从应用包运行，只需要用户授权。通知的行为与 macOS 相同。

### Windows

Toast 通知需要 AppUserModelID，Windows 用这个 ID 把应用的窗口和通知归为一组。如果应用在 `main` 中、`cpui::run` 之前为进程设置了 ID，通知就使用它；否则 ID 由可执行文件名生成。`Notifications::new` 在当前用户的 `HKCU\Software\Classes\AppUserModelId\<id>` 下注册这个 ID，并以传入的名称作为显示名称，因此不需要开始菜单快捷方式。应用卸载后这一项仍会保留，可由安装程序删除。

### Linux

通知发送到会话总线上的通知服务。桌面环境都提供该服务；只用窗口管理器时，需要另外安装一个独立的通知服务。没有会话总线或通知服务时，`Notifications::new` 返回 `Error::Unavailable`。各个服务显示通知的时长不同，过期后是否保留也不同。

会话总线通过 `zbus` 访问；Linux 上的每个 CPUI 程序本来就为无障碍功能带有它。发送不会等待总线，由后台线程依次发出调用。文字中的 NUL 字符会被去掉（总线不允许），超过 64 KiB 的部分会被截断。只有来自通知服务当前所有者的点击才会被接受。与总线的连接断开后，`send` 返回 `Error::Unavailable`。

### Android 和网页

`Notifications::new` 返回 `Error::Unsupported`。这两个平台的应用可以不使用这项功能。

## 7. 示例

本 crate 的示例在点击后五秒发送通知，留出切换到其他应用的时间；点击通知时把窗口带到前面：

```sh
cargo run -p cpui-notify --example notify
```

在 macOS 上，按上文的方法从应用包运行。
