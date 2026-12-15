fn main() {
    println!("cargo:rerun-if-env-changed=FDE2E_CEF_FRAMEWORKS");
    if std::env::var("TARGET").as_deref() != Ok("x86_64-apple-darwin") {
        return;
    }
    if let Some(frameworks) = std::env::var_os("FDE2E_CEF_FRAMEWORKS") {
        println!(
            "cargo:rustc-link-arg-bin=fde2e-browser=-F{}",
            frameworks.to_string_lossy()
        );
    }
    println!("cargo:rustc-link-arg-bin=fde2e-browser=-framework");
    println!("cargo:rustc-link-arg-bin=fde2e-browser=Chromium Embedded Framework");
}
