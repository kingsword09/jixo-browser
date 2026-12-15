use crate::library::{PROVIDERS, Page, Provider};
use url::{Host, Url};

pub const HOME: &str = "about:newtab";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppTarget {
    Internal,
    Browser,
    Deny,
}

/// An installed or previewed module currently owns exactly one HTTPS host.
/// Ordinary pages never inherit its request context during top-level navigation.
pub fn app_target(host: &str, raw: &str) -> AppTarget {
    use crate::{
        library::DOMAIN,
        modules::{DNS, JMM},
    };
    if raw.chars().any(char::is_control) {
        return AppTarget::Deny;
    }
    if Page::parse(raw).is_some() || raw == "about:blank" {
        return AppTarget::Internal;
    }
    let Ok(url) = Url::parse(raw) else {
        return AppTarget::Deny;
    };
    let Some(name) = url.host_str() else {
        return AppTarget::Deny;
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return AppTarget::Deny;
    }
    if url.scheme() == "https"
        && url.port().is_none()
        && (name == host || matches!(name, DOMAIN | DNS | JMM))
    {
        return AppTarget::Internal;
    }
    let name = name.trim_end_matches('.');
    if name == "dweb" || name.ends_with(".dweb") || name == DOMAIN {
        return AppTarget::Deny;
    }
    AppTarget::Browser
}

pub fn resolve(input: &str) -> Option<String> {
    resolve_with(input, PROVIDERS[0])
}

pub fn resolve_with(input: &str, provider: Provider) -> Option<String> {
    let input = input.trim();
    if input.is_empty() || input.chars().any(char::is_control) {
        return None;
    }
    if let Some(page) = Page::parse(input) {
        return Some(page.address().into());
    }
    let lower = input.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let url = Url::parse(input).ok()?;
        return url.has_host().then(|| url.into());
    }
    if input.contains("://") || input.starts_with("//") {
        return None;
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
    if Url::parse(input).is_ok() {
        return None;
    }
    Some(provider.search(input))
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
    fn app_navigation_respects_https_origins_and_internal_hosts() {
        let classify = |raw| app_target("www.demo.dweb", raw);
        for url in [
            "https://www.demo.dweb/a",
            "https://WWW.DEMO.DWEB:443/page?q=1",
            "https://dns.std.dweb/",
            "https://jmm.browser.dweb/detail",
            HOME,
            "https://browser.fde2e.invalid/",
            "about:blank",
        ] {
            assert_eq!(classify(url), AppTarget::Internal, "{url}");
        }
        for url in [
            "https://other.dweb/",
            "https://www.demo.dweb:8443/",
            "https://www.notdemo.dweb/",
            "https://www.demo.dweb./",
            "http://www.demo.dweb/",
            "http://example.dweb./",
            "https://user@www.demo.dweb/",
            "http://u:p@localhost/",
            "file:///tmp/file",
            "data:text/html,hi",
            "javascript:alert(1)",
            "dweb://open",
            "https://example.org/\n",
        ] {
            assert_eq!(classify(url), AppTarget::Deny, "{url}");
        }
        for url in [
            "https://www.demo.dweb.example.org/",
            "http://127.0.0.1:1088/path?q=x",
            "https://[::1]/",
            "https://example.org/a?b=1#test",
        ] {
            assert_eq!(classify(url), AppTarget::Browser, "{url}");
        }
    }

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
        assert_eq!(resolve(HOME).as_deref(), Some(HOME));
    }
    #[test]
    fn does_not_forward_protocols_to_search() {
        for input in [
            "",
            "dweb://open/foo",
            "private.scheme://host/path",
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
