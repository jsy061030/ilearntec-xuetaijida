fn main() {
    // 前端构建产物由 rust-embed 嵌入 release 二进制；产物变化时触发重新编译。
    println!("cargo:rerun-if-changed=../ilearn-gui/build");

    // Windows 可执行文件资源：写入 exe 图标，资源管理器/任务栏/快捷方式都能显示。
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../ilearn-gui/icons/icon.ico");
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../ilearn-gui/icons/icon.ico");
        resource
            .compile()
            .expect("failed to compile Windows resource (icon.ico)");
    }
}
