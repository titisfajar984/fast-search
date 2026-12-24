fn main() {
    #[cfg(windows)]
    {
        let icon_path = std::path::Path::new("assets/icon.ico");
        if icon_path.exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "Fast Search");
            res.set("FileDescription", "Fast Search");
            let _ = res.compile();
        }
    }
}
