fn main() {
    println!("cargo:rerun-if-changed=assets");
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("assets/app.ico").set("ProductName", "Mixtape").set("FileDescription", "Mixtape (Rust)").compile().expect("the icon");
}
