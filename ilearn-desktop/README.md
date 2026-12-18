# ilearn-desktop

学在吉大托盘程序 + 本地 Axum 服务。

- 监听 `127.0.0.1:17890`，被占用时顺延到 `17920`
- 托管 `ilearn-gui/build` 中嵌入的静态页面
- 提供 `/api/*` 接口和 `/media` 媒体代理（Cookie / Referer / Range）
- 系统托盘：左键打开 WebUI，右键菜单打开、检查更新、退出
- 启动时自动用系统默认浏览器打开 WebUI
- 单实例：检测到已有实例时直接打开已有页面

## 运行

需要先构建前端：

```powershell
cd ..\ilearn-gui
npm run build
cd ..\ilearn-desktop
cargo run
```

发布构建：

```powershell
cargo build --release
```

## 环境变量

- `RUST_LOG=debug`：打开更详细的日志
- `ILEARN_NO_BROWSER=1`：启动时不自动打开浏览器（调试用）

## 数据位置

会话 Cookie 保存在 `directories::ProjectDirs::from("com", "jlu", "ilearn")` 的系统缓存目录下的 `desktop/session.json`。
