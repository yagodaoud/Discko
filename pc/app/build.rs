fn main() {
    println!("cargo:rerun-if-changed=resources/discko.ico");
    println!("cargo:rerun-if-changed=resources/discko.png");

    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("resources/discko.ico");
            res.set("ProductName", "Discko");
            res.set("FileDescription", "Discko");
            res.set("OriginalFilename", "discko.exe");
            res.set("InternalName", "discko");
            if let Err(err) = res.compile() {
                println!("cargo:warning=Failed to compile the Windows resource: {err}");
            }
        }
    }
}
