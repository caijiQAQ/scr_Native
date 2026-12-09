fn main() {
    println!("cargo:rerun-if-changed=icon.ico");
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=src/media.cpp");
        cc::Build::new()
            .cpp(true)
            .std("c++17")
            .file("src/media.cpp")
            .compile("media");
        for lib in [
            "d2d1",
            "dwrite",
            "windowscodecs",
            "ole32",
            "oleaut32",
            "shlwapi",
            "d3d11",
            "mfplat",
            "mfuuid",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }
    #[cfg(windows)]
    if std::path::Path::new("icon.ico").exists() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon.ico");
        res.compile().expect("Could not embed icon.ico");
    }
}
