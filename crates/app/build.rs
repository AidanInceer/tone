fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("icon.ico")
            .set("ProductName", "Tone")
            .set("FileDescription", "Tone");
        r.compile().expect("add the icon to the exe");
    }
}
