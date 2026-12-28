fn main() {
    println!("cargo:rustc-check-cfg=cfg(jixo_renderer)");
    println!("cargo:rerun-if-env-changed=JIXO_CEF_FRAMEWORKS");
    println!("cargo:rerun-if-env-changed=JIXO_CEF_WINDOWS_LIB_DIR");
    println!("cargo:rerun-if-env-changed=JIXO_CEF_WINDOWS_BOOTSTRAP");
    let Ok(target) = std::env::var("TARGET") else {
        return;
    };
    if target == "x86_64-pc-windows-msvc" {
        if std::env::var_os("JIXO_CEF_WINDOWS_BOOTSTRAP").is_some() {
            println!("cargo:rustc-cdylib-link-arg=/SUBSYSTEM:WINDOWS");
            println!("cargo:rustc-cdylib-link-arg=/MANIFEST:NO");
        }
        if let Some(library_dir) = std::env::var_os("JIXO_CEF_WINDOWS_LIB_DIR") {
            println!(
                "cargo:rustc-link-search=native={}",
                library_dir.to_string_lossy()
            );
        }
        if std::env::var_os("JIXO_CEF_WINDOWS_BOOTSTRAP").is_none() {
            println!("cargo:rustc-link-lib=dylib=libcef");
        }
        return;
    }
    if !matches!(
        target.as_str(),
        "x86_64-apple-darwin" | "aarch64-apple-darwin"
    ) {
        return;
    }
    if let Some(frameworks) = std::env::var_os("JIXO_CEF_FRAMEWORKS") {
        println!("cargo:rustc-cfg=jixo_renderer");
        println!(
            "cargo:rustc-cdylib-link-arg=-F{}",
            frameworks.to_string_lossy()
        );
        println!("cargo:rustc-cdylib-link-arg=-framework");
        println!("cargo:rustc-cdylib-link-arg=Chromium Embedded Framework");
        println!(
            "cargo:rustc-link-arg-bin=jixo-browser=-F{}",
            frameworks.to_string_lossy()
        );
    }
    println!("cargo:rustc-link-arg-bin=jixo-browser=-framework");
    println!("cargo:rustc-link-arg-bin=jixo-browser=Chromium Embedded Framework");
}
