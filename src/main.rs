#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
mod mac;

fn main() -> std::process::ExitCode {
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    let result = mac::run();
    #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
    let result: Result<(), String> = Err("This build targets Intel macOS.".into());

    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Fde2e Browser: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
