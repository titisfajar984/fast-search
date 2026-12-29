fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        let icon_path = std::path::Path::new("assets/icon.ico");
        if icon_path.exists() {
            res.set_icon("assets/icon.ico");
        }
        res.set("ProductName", "Fast Search");
        res.set("FileDescription", "Fast Search");
        res.set("CompanyName", "Fast Search Open Source");
        res.set("LegalCopyright", "MIT License - titisfajar984/fast-search");
        res.set("OriginalFilename", "fast-search.exe");
        res.set("InternalName", "fast-search");
        res.set_manifest(
            r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.1.0" processorArchitecture="amd64" name="FastSearch.Desktop" type="win32"/>
  <description>Fast Search — All-Rounder Offline Windows File Search</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
</assembly>
"#,
        );
        let _ = res.compile();
    }
}
