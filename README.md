# 学在吉大工具集

![icon](./ilearn-gui/icons/icon.png)

吉林大学“学在吉大”课程录播的非官方桌面工具，包含：

| 目录 | 内容 |
|------|------|
| [`ilearn-cli`](./ilearn-cli) | Rust 核心库 + 命令行：登录、导出课程/录播/视频/字幕信息 |
| [`ilearn-desktop`](./ilearn-desktop) | Rust 托盘程序 + 本地 Axum 服务：打开系统默认浏览器使用 WebUI |
| [`ilearn-gui`](./ilearn-gui) | Svelte 5 WebUI：登录、浏览、双路视频 + VTT 字幕，构建后嵌入托盘程序 |

## CLI

```powershell
cd ilearn-cli
cargo run --release -- --qr
```

或构建后：

```powershell
cargo build --release
.\target\release\ilearn-cli.exe --qr
```

常用：

```powershell
# 扫码登录，交互选择
.\ilearn-cli.exe --qr

# 密码 + 双验证码
.\ilearn-cli.exe --username 你的学号

# 导出某学期全部课程、录播、视频和字幕 URL
.\ilearn-cli.exe --term-year 2026-2027 --term 1 --all --out dump.json

# 导出并下载字幕
.\ilearn-cli.exe --course-id <lessonId> --all --download-subtitle --out dump.json
```

## 桌面端（托盘 + 浏览器）

`ilearn-desktop` 启动后会：

1. 只监听 `127.0.0.1:17890`（被占用时顺延到 `17920`）。
2. 嵌入并托管 `ilearn-gui` 构建产物，同时提供 `/api/*` 与 `/media` 代理。
3. 用系统默认浏览器打开 WebUI。
4. 常驻系统托盘：左键打开 WebUI，右键菜单可“检查更新”和“退出”。
5. 重复启动时检测已有实例，直接打开已有页面，不再启动第二个服务。

不再依赖 Tauri / WebView2 / WebKitGTK，视频解码、全屏和硬解都交给浏览器。

### 开发

先构建一次前端（`ilearn-desktop` 的 debug 构建会从 `ilearn-gui/build` 读取静态文件）：

```powershell
cd ilearn-gui
npm install
npm run build
cd ..\ilearn-desktop
cargo run
```

调试前端时可以不自动弹浏览器，再单独启动 Vite：

```powershell
# 终端 1：只跑本地服务
cd ilearn-desktop
$env:ILEARN_NO_BROWSER = "1"
cargo run

# 终端 2：Vite 开发服务器（/api 和 /media 已代理到 127.0.0.1:17890）
cd ilearn-gui
npm run dev
```

然后访问 `http://127.0.0.1:1420`。

### 发布构建

```powershell
cd ilearn-gui
npm run build
cd ..\ilearn-desktop
cargo build --release
```

产物：`ilearn-desktop/target/release/ilearn-desktop.exe`（Linux/macOS 无 `.exe`）。

### 功能

- 扫码 / 密码 + 双验证码登录
- 学期、课程、录播浏览
- 可收缩、固定的课程侧边栏
- 教师机位 + HDMI 双路 MP4 播放
- 本地媒体代理：复用登录 Cookie、补 Referer、转发 Range（206）
- VTT 字幕在视频下方滚动展示，当前句高亮并跟随播放
- 字幕签名地址复制
- 已禁用视频下载和视频地址查看
- 缓冲状态提示，HDMI 改为手动对齐
- 顶部版本按钮和托盘菜单都可检查 GitHub Release 更新

## 自动构建与发布

每次合并到 `main` 后，GitHub Actions 会自动构建并发布：

- Windows x86_64 / ARM64 可执行文件
- macOS Universal（DMG，内含 Universal `.app`）
- Linux x86_64 / ARM64（AppImage）

工作流：`.github/workflows/release.yml`

## 数据与安全

- 会话 Cookie 默认保存在系统缓存目录的 `session.json`，等同登录凭据，不要分享。
- 本地服务只监听 `127.0.0.1`，局域网其他设备无法访问。
- 视频和字幕是 `jwcmedia.jlu.edu.cn` 的预签名 URL，通常 24 小时有效。
- 学校 Cookie 只保存在 Rust 服务端，浏览器只访问本地接口和代理。
- 不要把 `session.json`、抓包文件、签名 URL 提交到 Git 或公开分享。
- 仅限个人学习使用，请遵守吉林大学账号和课程资源使用规定。

## 许可

BSD-3-Clause
