fn main() {
    #[cfg(windows)]
    {
        let icon_path = std::path::Path::new("assets/icon.ico");
        if icon_path.exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/icon.ico");
            res.set("ProductName", "fast-search");
            res.set(
                "FileDescription",
                "Blazing-fast offline Windows file search",
            );
            let _ = res.compile();
        }
    }
}
