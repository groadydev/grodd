//! Gives the program its icon and name in Windows.
fn main() {
    println!("cargo:rerun-if-changed=../images/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../images/icon.ico")
        .set("ProductName", "Desktop Companion")
        .set("FileDescription", "Desktop Companion")
        .compile()
        .unwrap();
}
