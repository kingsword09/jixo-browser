use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use std::sync::LazyLock;
use url::{Host, Url};

pub const HOME: &str = "about:newtab";

pub static HOME_DOCUMENT: LazyLock<String> = LazyLock::new(|| {
    let html = format!(
        r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>Dweb Browser</title>
<style>
:root {{ color-scheme:light dark; font:500 16px -apple-system,system-ui,sans-serif }}
body {{margin:0;display:grid;align-content:center;justify-items:center;min-height:78vh;gap:16px}}
svg {{width:min(280px,48vw,40vh);display:block}}
h1 {{font:inherit;margin:0}}
</style><body>{}<h1>Dweb Browser</h1></body></html>"#,
        include_str!("../assets/dweb.svg")
    );
    format!(
        "data:text/html;charset=utf-8,{}",
        utf8_percent_encode(&html, NON_ALPHANUMERIC)
    )
});

pub fn document(address: &str) -> &str {
    if address == HOME {
        &HOME_DOCUMENT
    } else {
        address
    }
}

pub fn display_address(address: &str) -> &str {
    if address == HOME_DOCUMENT.as_str() {
        HOME
    } else {
        address
    }
}

pub fn resolve(input: &str) -> Option<String> {
    let input = input.trim();
    if input.is_empty() || input.chars().any(char::is_control) {
        return None;
    }
    if input == HOME {
        return Some(HOME.into());
    }
    let lower = input.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let url = Url::parse(input).ok()?;
        return url.has_host().then(|| url.into());
    }
    if !input.contains(char::is_whitespace)
        && !input.starts_with(['/', '\\'])
        && let Ok(url) = Url::parse(&format!("https://{input}"))
        && url.username().is_empty()
        && url.password().is_none()
        && let Some(host) = url.host()
        && match host {
            Host::Ipv4(_) | Host::Ipv6(_) => true,
            Host::Domain(name) => name == "localhost" || name.contains('.'),
        }
    {
        return Some(url.into());
    }
    // Local protocols and malformed explicit URLs must not become search terms.
    if Url::parse(input).is_ok() || input.contains("://") || input.starts_with("//") {
        return None;
    }
    let mut url = Url::parse("https://www.bing.com/search").ok()?;
    url.query_pairs_mut().append_pair("q", input);
    Some(url.into())
}

#[derive(Debug)]
pub struct TabSet<T> {
    entries: Vec<(i32, T)>,
    active: Option<i32>,
}

impl<T> Default for TabSet<T> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            active: None,
        }
    }
}

impl<T> TabSet<T> {
    pub fn entries(&self) -> &[(i32, T)] {
        &self.entries
    }
    pub fn active(&self) -> Option<i32> {
        self.active
    }
    pub fn position(&self, id: i32) -> Option<usize> {
        self.entries.iter().position(|(key, _)| *key == id)
    }
    pub fn get(&self, id: i32) -> Option<&T> {
        self.position(id).map(|i| &self.entries[i].1)
    }
    pub fn get_mut(&mut self, id: i32) -> Option<&mut T> {
        self.position(id).map(|i| &mut self.entries[i].1)
    }
    pub fn insert(&mut self, id: i32, item: T) {
        let index = self
            .active
            .and_then(|key| self.position(key))
            .map_or(0, |i| i + 1);
        self.entries.insert(index, (id, item));
        self.active = Some(id);
    }
    pub fn select(&mut self, id: i32) -> bool {
        if self.position(id).is_none() {
            return false;
        }
        self.active = Some(id);
        true
    }
    pub fn remove(&mut self, id: i32) -> Option<T> {
        let index = self.position(id)?;
        let (_, item) = self.entries.remove(index);
        if self.active == Some(id) {
            self.active = self
                .entries
                .get(index)
                .or_else(|| self.entries.last())
                .map(|v| v.0);
        }
        Some(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inserts_next_to_selection_and_keeps_identity() {
        let mut tabs = TabSet::default();
        tabs.insert(1, "a");
        tabs.insert(2, "b");
        assert!(tabs.select(1));
        tabs.insert(3, "c");
        assert_eq!(tabs.entries(), &[(1, "a"), (3, "c"), (2, "b")]);
        assert_eq!(tabs.active(), Some(3));
        assert!(!tabs.select(404));
        assert_eq!(tabs.remove(1), Some("a"));
        assert_eq!(tabs.active(), Some(3));
        tabs.remove(3);
        assert_eq!(tabs.active(), Some(2));
        tabs.remove(2);
        assert_eq!(tabs.active(), None);
    }
    #[test]
    fn closing_rightmost_selects_left_neighbor() {
        let mut tabs = TabSet::default();
        tabs.insert(4, ());
        tabs.insert(5, ());
        tabs.remove(5);
        assert_eq!(tabs.active(), Some(4));
    }
    #[test]
    fn resolves_hosts_and_search_terms() {
        for (src, target) in [
            (" example.org/path ", "https://example.org/path"),
            ("HTTP://localhost:5678", "http://localhost:5678/"),
            ("127.0.0.1:8000", "https://127.0.0.1:8000/"),
            ("localhost:3000", "https://localhost:3000/"),
            ("[::1]:3000", "https://[::1]:3000/"),
            (
                "数据 & Rust",
                "https://www.bing.com/search?q=%E6%95%B0%E6%8D%AE+%26+Rust",
            ),
        ] {
            assert_eq!(resolve(src).as_deref(), Some(target));
        }
        assert_eq!(display_address(document(HOME)), HOME);
    }
    #[test]
    fn does_not_forward_protocols_to_search() {
        for input in [
            "",
            "dweb://open/foo",
            "file:///tmp/private",
            "javascript:alert(1)",
            "data:text/plain,private",
            "https://",
            "about:config",
            "custom:secret",
            "//some.host/path",
        ] {
            assert_eq!(resolve(input), None, "{input}");
        }
    }
}
