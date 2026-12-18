#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod proxy;
mod server;
mod tray;

use std::time::Duration;

fn main() {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_millis()
        .try_init();

    // 已有实例在运行时，直接打开已有实例的页面，避免重复托盘图标和端口占用。
    if let Some(url) = server::find_existing() {
        log::info!("检测到已运行的实例，打开 {url}");
        if std::env::var_os("ILEARN_NO_BROWSER").is_none() {
            if let Err(e) = open::that_detached(&url) {
                log::warn!("打开浏览器失败: {e:#}");
            }
        }
        return;
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            log::error!("创建异步运行时失败: {e:#}");
            std::process::exit(1);
        }
    };

    let handle = match runtime.block_on(server::start(server::cache_dir())) {
        Ok(handle) => handle,
        Err(e) => {
            log::error!("启动本地服务失败: {e:#}");
            std::process::exit(1);
        }
    };
    let url = handle.url.clone();
    log::info!("学在吉大已启动: {url}");

    // 启动后直接用系统默认浏览器打开 WebUI。设置 ILEARN_NO_BROWSER=1 可用于调试时跳过。
    if std::env::var_os("ILEARN_NO_BROWSER").is_none() {
        if let Err(e) = open::that_detached(&url) {
            log::warn!("自动打开浏览器失败，请从托盘菜单手动打开: {e:#}");
        }
    }

    if let Err(e) = tray::run(runtime.handle().clone(), url) {
        log::error!("托盘事件循环异常退出: {e:#}");
    }

    // 进程退出前清理端口记录并等待本地服务尽量收尾。
    server::clear_port_file();
    runtime.shutdown_timeout(Duration::from_secs(2));
}
