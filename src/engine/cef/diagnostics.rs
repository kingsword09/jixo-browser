use cef::{Browser, CefString, Frame, ImplBrowser, ImplFrame};
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

struct Trace {
    file: Mutex<File>,
    started: Instant,
}

static TRACE: OnceLock<Trace> = OnceLock::new();

pub fn initialize(profile: &Path) {
    if std::env::var_os("FDE2E_STARTUP_TRACE").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return;
    }
    let path = profile.join("startup-trace.jsonl");
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => {
            let _ = TRACE.set(Trace {
                file: Mutex::new(file),
                started: Instant::now(),
            });
            record("trace.started", json!({"os": std::env::consts::OS}));
        }
        Err(error) => eprintln!("Cannot open startup trace {}: {error}", path.display()),
    }
}

pub fn enabled() -> bool {
    TRACE.get().is_some()
}

pub fn record(event: &str, details: Value) {
    let Some(trace) = TRACE.get() else { return };
    let mut file = trace.file.lock().unwrap_or_else(|error| error.into_inner());
    let entry = json!({
        "elapsed_us": trace.started.elapsed().as_micros(),
        "pid": std::process::id(),
        "thread": format!("{:?}", std::thread::current().id()),
        "event": event,
        "details": details,
    });
    let _ = writeln!(file, "{entry}");
}

pub fn sample(counter: &AtomicU64) -> bool {
    if !enabled() {
        return false;
    }
    let count = counter.fetch_add(1, Ordering::Relaxed) + 1;
    count <= 24 || count.is_power_of_two()
}

pub fn safe_url(raw: &str) -> String {
    let Ok(mut parsed) = url::Url::parse(raw) else {
        return "[invalid URL]".to_owned();
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return format!("{}:[redacted]", parsed.scheme());
    }
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    parsed.set_query(None);
    parsed.set_fragment(None);
    if !matches!(
        parsed.host_str(),
        Some(crate::modules::DESK | crate::modules::DNS | crate::modules::JMM)
    ) {
        parsed.set_path("/");
    }
    parsed.into()
}

pub fn load(event: &str, browser: Option<&Browser>, frame: Option<&Frame>, details: Value) {
    if !enabled() {
        return;
    }
    record(
        event,
        json!({
            "browser": browser.map(|browser| browser.identifier()),
            "main": frame.map(|frame| frame.is_main() != 0),
            "url": frame.map(|frame| safe_url(&CefString::from(&frame.url()).to_string())),
            "state": details,
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::safe_url;

    #[test]
    fn trace_urls_redact_credentials_queries_and_nonlocal_paths() {
        assert_eq!(
            safe_url("https://alice:secret@desk.browser.dweb/desk.css?token=secret#fragment"),
            "https://desk.browser.dweb/desk.css"
        );
        assert_eq!(
            safe_url("https://example.org/private/document?secret=1"),
            "https://example.org/"
        );
        assert_eq!(
            safe_url("https://browser.fde2e.invalid/private-handle/newtab"),
            "https://browser.fde2e.invalid/"
        );
        assert_eq!(
            safe_url("file:///C:/private/document.html"),
            "file:[redacted]"
        );
        assert_eq!(safe_url("data:text/html,secret"), "data:[redacted]");
        assert_eq!(safe_url("not a URL"), "[invalid URL]");
    }
}
