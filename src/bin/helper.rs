#[cfg(all(
    target_os = "macos",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
fn run() -> Result<i32, Box<dyn std::error::Error>> {
    use cef::sys::{CEF_API_VERSION_LAST, cef_app_t, cef_main_args_t};
    use jixo_browser::MAC_CEF_API_HASH;
    use libloading::Library;
    use std::ffi::{CStr, CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::ptr;

    let args = std::env::args_os()
        .map(|arg| CString::new(arg.as_os_str().as_bytes()))
        .collect::<Result<Vec<_>, _>>()?;
    let argc = args.len().try_into()?;
    let mut argv: Vec<_> = args.iter().map(|arg| arg.as_ptr().cast_mut()).collect();
    argv.push(ptr::null_mut());
    let main_args = cef_main_args_t {
        argc,
        argv: argv.as_mut_ptr(),
    };
    let executable = std::env::current_exe()?;
    let framework = executable
        .parent()
        .ok_or("missing helper executable parent")?
        .join("../../../Chromium Embedded Framework.framework")
        .canonicalize()?;

    unsafe {
        let sandbox = Library::new(framework.join("Libraries/libcef_sandbox.dylib"))?;
        let initialize = sandbox
            .get::<unsafe extern "C" fn(c_int, *mut *mut c_char) -> *mut c_void>(
                b"cef_sandbox_initialize",
            )?;
        let destroy = sandbox.get::<unsafe extern "C" fn(*mut c_void)>(b"cef_sandbox_destroy")?;
        let context = initialize(argc, main_args.argv);
        if context.is_null() {
            return Err("CEF sandbox initialization failed".into());
        }

        let result = (|| -> Result<i32, Box<dyn std::error::Error>> {
            let cef = Library::new(framework.join("Chromium Embedded Framework"))?;
            let api_hash =
                cef.get::<unsafe extern "C" fn(c_int, c_int) -> *const c_char>(b"cef_api_hash")?;
            let hash = api_hash(CEF_API_VERSION_LAST, 0);
            if hash.is_null() || CStr::from_ptr(hash).to_bytes() != MAC_CEF_API_HASH {
                return Err("CEF helper ABI mismatch".into());
            }
            let execute = cef.get::<unsafe extern "C" fn(
                *const cef_main_args_t,
                *mut cef_app_t,
                *mut c_void,
            ) -> c_int>(b"cef_execute_process")?;
            if args.iter().any(|arg| arg.as_bytes() == b"--type=renderer") {
                let renderer = Library::new(framework.with_file_name("libjixo_renderer.dylib"))?;
                let create = renderer
                    .get::<unsafe extern "C" fn() -> *mut cef_app_t>(b"jixo_renderer_app")?;
                let code = execute(&main_args, create(), ptr::null_mut());
                std::mem::forget(renderer);
                return Ok(code);
            }
            Ok(execute(&main_args, ptr::null_mut(), ptr::null_mut()))
        })();
        destroy(context);
        result
    }
}

fn main() -> std::process::ExitCode {
    #[cfg(all(
        target_os = "macos",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    match run() {
        Ok(code) if (0..=255).contains(&code) => return std::process::ExitCode::from(code as u8),
        Ok(code) => eprintln!("CEF helper returned {code}"),
        Err(error) => eprintln!("CEF helper: {error}"),
    }
    std::process::ExitCode::FAILURE
}
