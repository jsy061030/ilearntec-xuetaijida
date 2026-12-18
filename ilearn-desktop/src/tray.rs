//! 系统托盘与主事件循环。
//!
//! 托盘事件必须回到主线程的 winit 事件循环处理；检查更新放到后台线程，
//! 完成后通过 EventLoopProxy 唤醒主线程更新菜单文案。

use std::thread;
use std::time::{Duration, Instant};

use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::window::WindowId;

pub(crate) use crate::server::UpdateInfo;

const MENU_OPEN: &str = "open";
const MENU_CHECK_UPDATE: &str = "check-update";
const MENU_QUIT: &str = "quit";

#[derive(Debug, Clone, Copy)]
pub(crate) enum Action {
    Open,
    CheckUpdate,
    Quit,
}

pub(crate) enum UserEvent {
    Action(Action),
    UpdateFinished {
        generation: u64,
        result: Result<UpdateInfo, String>,
    },
    ResetUpdateLabel {
        generation: u64,
    },
}

struct App {
    runtime: tokio::runtime::Handle,
    url: String,
    proxy: EventLoopProxy<UserEvent>,
    tray: Option<TrayIcon>,
    update_item: Option<MenuItem>,
    checking: bool,
    update_generation: u64,
    pending_update_url: Option<String>,
    last_open: Option<Instant>,
}

impl App {
    fn open_url(&mut self, url: &str) {
        if let Err(e) = open::that_detached(url) {
            log::warn!("打开浏览器失败 {url}: {e:#}");
        }
    }

    fn open_app(&mut self) {
        // 双击托盘图标时 Windows 可能连续发送两次 Click，短暂节流避免重复开标签页。
        if let Some(last) = self.last_open {
            if last.elapsed() < Duration::from_millis(800) {
                return;
            }
        }
        self.last_open = Some(Instant::now());
        self.open_url(&self.url.clone());
    }

    fn reset_update_item(&mut self) {
        if let Some(item) = &self.update_item {
            item.set_enabled(true);
            item.set_text("检查更新");
        }
        self.pending_update_url = None;
    }

    fn schedule_update_reset(&mut self) {
        let generation = self.update_generation;
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(3));
            let _ = proxy.send_event(UserEvent::ResetUpdateLabel { generation });
        });
    }

    fn start_update_check(&mut self) {
        if self.checking {
            return;
        }
        if let Some(url) = self.pending_update_url.take() {
            // 使“发现新版本”时安排的自动复位失效，改为打开下载页后重新计时。
            self.update_generation += 1;
            self.open_url(&url);
            if let Some(item) = &self.update_item {
                item.set_enabled(false);
                item.set_text("正在打开下载页...");
            }
            self.schedule_update_reset();
            return;
        }

        self.checking = true;
        self.update_generation += 1;
        let generation = self.update_generation;
        if let Some(item) = &self.update_item {
            item.set_enabled(false);
            item.set_text("正在检查更新...");
        }

        let runtime = self.runtime.clone();
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = runtime
                .block_on(crate::server::fetch_update())
                .map_err(|e| format!("{e:#}"));
            let _ = proxy.send_event(UserEvent::UpdateFinished { generation, result });
        });
    }

    fn handle_update_finished(&mut self, generation: u64, result: Result<UpdateInfo, String>) {
        if generation != self.update_generation {
            return;
        }
        self.checking = false;

        match result {
            Ok(info) if info.has_update => {
                self.pending_update_url = Some(info.url.clone());
                if let Some(item) = &self.update_item {
                    item.set_enabled(true);
                    item.set_text(format!(
                        "发现新版本 v{}，点击前往下载",
                        info.latest_version
                    ));
                }
                self.schedule_update_reset();
            }
            Ok(info) => {
                if let Some(item) = &self.update_item {
                    item.set_enabled(false);
                    item.set_text(format!("已是最新版本 v{}", info.current_version));
                }
                self.schedule_update_reset();
            }
            Err(e) => {
                log::warn!("检查更新失败: {e}");
                if let Some(item) = &self.update_item {
                    item.set_enabled(true);
                    item.set_text("检查更新失败，点击重试");
                }
                self.schedule_update_reset();
            }
        }
    }
}

fn load_tray_icon() -> anyhow::Result<Icon> {
    let bytes = include_bytes!("../../ilearn-gui/icons/64x64.png");
    let image = image::load_from_memory(bytes)?.to_rgba8();
    let (width, height) = image.dimensions();
    let icon = Icon::from_rgba(image.into_raw(), width, height)?;
    Ok(icon)
}

fn build_tray() -> anyhow::Result<(TrayIcon, MenuItem)> {
    let open_item = MenuItem::with_id(MENU_OPEN, "打开学在吉大", true, None);
    let update_item = MenuItem::with_id(MENU_CHECK_UPDATE, "检查更新", true, None);
    let separator = PredefinedMenuItem::separator();
    let quit_item = MenuItem::with_id(MENU_QUIT, "退出", true, None);
    let menu = Menu::with_items(&[&open_item, &update_item, &separator, &quit_item])?;

    let tray = TrayIconBuilder::new()
        .with_tooltip("学在吉大")
        .with_menu(Box::new(menu))
        .with_icon(load_tray_icon()?)
        // 左键直接打开 WebUI，右键弹出菜单。
        .with_menu_on_left_click(false)
        .build()?;
    Ok((tray, update_item))
}

struct TrayApplication {
    app: App,
    initialized: bool,
}

impl ApplicationHandler<UserEvent> for TrayApplication {
    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {
        // macOS 要求在事件循环已运行后创建托盘图标；resumed 可能被调用多次。
        if self.initialized {
            return;
        }
        self.initialized = true;
        match build_tray() {
            Ok((tray, update_item)) => {
                self.app.tray = Some(tray);
                self.app.update_item = Some(update_item);
            }
            Err(e) => {
                // 托盘不可用时仍保持本地服务运行，浏览器里的 WebUI 可以正常使用。
                log::error!("创建托盘图标失败，服务继续在后台运行: {e:#}");
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Action(Action::Open) => self.app.open_app(),
            UserEvent::Action(Action::CheckUpdate) => self.app.start_update_check(),
            UserEvent::Action(Action::Quit) => event_loop.exit(),
            UserEvent::UpdateFinished { generation, result } => {
                self.app.handle_update_finished(generation, result)
            }
            UserEvent::ResetUpdateLabel { generation } => {
                if generation == self.app.update_generation {
                    self.app.reset_update_item();
                }
            }
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        _event: WindowEvent,
    ) {
    }
}

pub(crate) fn run(runtime: tokio::runtime::Handle, url: String) -> anyhow::Result<()> {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        // 托盘应用不显示 Dock 图标。
        builder.with_activation_policy(ActivationPolicy::Accessory);
    }
    let event_loop = builder.build()?;

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let action = match event.id.as_ref() {
            MENU_OPEN => Some(Action::Open),
            MENU_CHECK_UPDATE => Some(Action::CheckUpdate),
            MENU_QUIT => Some(Action::Quit),
            _ => None,
        };
        if let Some(action) = action {
            let _ = proxy.send_event(UserEvent::Action(action));
        }
    }));

    let proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: tray_icon::MouseButton::Left,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } = event
        {
            let _ = proxy.send_event(UserEvent::Action(Action::Open));
        }
    }));

    let app = App {
        runtime,
        url,
        proxy: event_loop.create_proxy(),
        tray: None,
        update_item: None,
        checking: false,
        update_generation: 0,
        pending_update_url: None,
        last_open: None,
    };
    let mut application = TrayApplication {
        app,
        initialized: false,
    };
    event_loop.run_app(&mut application)?;
    Ok(())
}
