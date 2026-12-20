fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "YKS Studio");
        res.set("FileDescription", "YKS Studio — Deneme Takip ve AI Koç");
        res.set("OriginalFilename", "YKS-Studio.exe");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource failed: {err}");
        }
    }
}
