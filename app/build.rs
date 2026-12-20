fn main() {
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("agy.ico");
            res.set("ProductName", "Agy Hub");
            res.set("FileDescription", "Agy Hub");
            res.compile().unwrap();
        }
    }
}
