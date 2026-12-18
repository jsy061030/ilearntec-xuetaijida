fn main() {
    // 前端构建产物由 rust-embed 嵌入 release 二进制；产物变化时触发重新编译。
    println!("cargo:rerun-if-changed=../ilearn-gui/build");
}
