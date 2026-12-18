#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
mod mac;

fn main() -> std::process::ExitCode {
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    let result = mac::run().map(|()| std::process::ExitCode::SUCCESS);
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    let result = fde2e_browser::windows::run();
    #[cfg(not(any(
        all(target_os = "macos", target_arch = "x86_64"),
        all(target_os = "windows", target_arch = "x86_64")
    )))]
    let result: Result<std::process::ExitCode, String> =
        Err("This build targets Intel macOS or x64 Windows.".into());

    match result {
        Ok(code) => code,
        Err(error) => {
            eprintln!("Fde2e Browser: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
