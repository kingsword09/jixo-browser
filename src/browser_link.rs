//! web.browser.dweb request parsing, shared by window chrome and host routes.
use crate::{
    library::{Provider, recordable},
    navigation,
};
use url::Url;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Current,
    New,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserLink {
    pub target: Target,
    input: String,
}

impl BrowserLink {
    pub fn parse(input: &str) -> Option<Self> {
        if input.chars().any(char::is_control) {
            return None;
        }
        let url = Url::parse(input.trim()).ok()?;
        if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
            return None;
        }
        let route = match url.scheme() {
            "dweb" if matches!(url.path(), "" | "/") => url.host_str()?,
            "file" if url.host_str() == Some("web.browser.dweb") => url.path().strip_prefix('/')?,
            _ => return None,
        };
        let (key, mut target) = match route {
            "openinbrowser" => ("url", Target::New),
            "search" => ("q", Target::Current),
            _ => return None,
        };
        let mut value = None;
        let mut has_target = false;
        for (name, param) in url.query_pairs() {
            if name == key {
                if value.is_some() {
                    return None;
                }
                value = Some(param.into_owned());
            } else if name == "target" && route == "openinbrowser" {
                if has_target {
                    return None;
                }
                has_target = true;
                target = match param.as_ref() {
                    "_self" => Target::Current,
                    "_system" => Target::System,
                    _ => Target::New,
                }
            }
        }
        let input = value?;
        if input.trim().is_empty() || input.chars().any(char::is_control) {
            return None;
        }
        Some(Self { target, input })
    }

    pub fn destination(&self, provider: Provider) -> Option<String> {
        let url = navigation::resolve_with(&self.input, provider)?;
        recordable(&url).then_some(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::PROVIDERS;

    #[test]
    fn targets_and_nested_query_are_decoded_once() {
        let link = BrowserLink::parse(
            "dweb://openinbrowser?url=https%3A%2F%2Fe.test%2F%3Fv%3Da%252Bb%26id%3D2%23part",
        )
        .unwrap();
        assert_eq!(link.target, Target::New);
        assert_eq!(
            link.destination(PROVIDERS[0]).as_deref(),
            Some("https://e.test/?v=a%2Bb&id=2#part")
        );
        for (value, target) in [
            ("_self", Target::Current),
            ("_system", Target::System),
            ("_blank", Target::New),
            ("unknown", Target::New),
        ] {
            let input =
                format!("file://web.browser.dweb/openinbrowser?target={value}&url=example.org");
            assert_eq!(BrowserLink::parse(&input).unwrap().target, target);
        }
        for route in ["dweb://search", "file://web.browser.dweb/search"] {
            let link =
                BrowserLink::parse(&format!("{route}?q=中文+%26+Rust&target=_system")).unwrap();
            assert_eq!(link.target, Target::Current);
            assert_eq!(
                link.destination(PROVIDERS[1]),
                Some(PROVIDERS[1].search("中文 & Rust"))
            );
        }
    }

    #[test]
    fn rejects_ambiguous_directives_and_non_web_targets() {
        for raw in [
            "dweb://install?url=example.org",
            "dweb://openinbrowser?q=hello",
            "dweb://search?q=",
            "dweb://search?q=a&q=b",
            "dweb://a@search?q=hi",
            "dweb://search:9?q=hi",
            "dweb://openinbrowser?url=example.org&target=_self&target=_system",
            "file:///search?q=x",
            "file://other.dweb/search?q=x",
            "dweb://search?q=a%0Ab",
            "dweb://search?q=javascript:alert(1)",
            "dweb://openinbrowser?url=about:history",
            "dweb://openinbrowser?url=file:///tmp/a",
            "dweb://search?q=dweb://openinbrowser",
            "dweb://search?q=https://browser.fde2e.invalid/private",
            "dweb://openinbrowser?url=https://user:password@example.org",
        ] {
            assert!(
                BrowserLink::parse(raw)
                    .and_then(|link| link.destination(PROVIDERS[0]))
                    .is_none(),
                "{raw}"
            );
        }
    }
}
