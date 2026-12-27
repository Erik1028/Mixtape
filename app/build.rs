fn main() {
    // Only for videos: a Windows without its media parts must be able to start this too.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        for part in ["/DELAYLOAD:mfplat.dll", "/DELAYLOAD:mfreadwrite.dll", "delayimp.lib"] {
            println!("cargo:rustc-link-arg-bins={part}");
        }
    }
    println!("cargo:rerun-if-changed=assets");
    #[cfg(windows)]
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new().set_icon("assets/app.ico").set("ProductName", "Mixtape").set("FileDescription", "Mixtape").compile().expect("the icon");
    }
}
