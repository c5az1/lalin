fn main() {
    slint_build::compile("ui/app.slint").unwrap();
    println!("cargo:rerun-if-changed=assets/lalin.ico");
    println!("cargo:rerun-if-changed=src/lib.rs");

    // Windows: tanam ikon + info versi ke .exe. Nomor versi dibaca dari src/lib.rs (const VERSION).
    #[cfg(windows)]
    {
        let version = std::fs::read_to_string("src/lib.rs")
            .ok()
            .and_then(|t| {
                t.lines().find_map(|l| {
                    let rest = l.trim().strip_prefix("pub const VERSION: &str = \"")?;
                    rest.split('"').next().map(str::to_string)
                })
            })
            .unwrap_or_else(|| "0.0.0".to_string());
        // "1.2.3" -> angka 4 bagian (1.2.3.0) untuk kolom versi biner
        let packed = version
            .split('.')
            .filter_map(|p| p.parse::<u64>().ok())
            .take(4)
            .enumerate()
            .fold(0u64, |acc, (i, n)| acc | (n.min(65535) << (48 - 16 * i as u32)));

        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/lalin.ico")
            .set("ProductName", "lalin")
            .set("FileDescription", "lalin - pemantau lalu lintas jaringan")
            .set("FileVersion", &version)
            .set("ProductVersion", &version)
            .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
            .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
        if let Err(e) = res.compile() {
            // jangan gagalkan kompilasi hanya karena ikon (mis. assets/lalin.ico belum diunggah)
            println!("cargo:warning=gagal menanam ikon: {e}");
        }
    }
}
