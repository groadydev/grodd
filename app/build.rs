//! Gives the program its icon and name in Windows.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return }
    println!("cargo:rerun-if-changed=../images/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../images/icon.ico")
        .set("ProductName", "Grodd")
        .set("FileDescription", "Grodd")
        .compile()
        .unwrap();
}
