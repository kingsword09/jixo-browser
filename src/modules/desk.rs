//! Desktop resources are local to the ordinary profile. App manifests supply
//! escaped text only. Their markup, URLs and scripts never enter the launcher.
use super::{BROWSER, BUILT_INS, JMM, Registry, Response, escape, json_response};
use serde_json::Value;
use std::fmt::Write;
use url::Url;

impl Registry {
    pub fn enable_desktop(&mut self) {
        self.desktop = true;
    }

    pub(super) fn desk(&self, url: &Url) -> Response {
        if !self.desktop || url.query().is_some() {
            return json_response(404, Value::Null);
        }
        let (mime, body) = match url.path() {
            "/" => ("text/html", self.launcher()),
            "/desk.js" => (
                "text/javascript",
                include_str!("../../assets/desk.js").to_owned(),
            ),
            "/desk.css" => ("text/css", include_str!("../../assets/desk.css").to_owned()),
            "/browser.svg" => (
                "image/svg+xml",
                include_str!("../../assets/browser-icons/web.browser.dweb.svg").to_owned(),
            ),
            "/manager.svg" => (
                "image/svg+xml",
                include_str!("../../assets/browser-icons/jmm.browser.dweb.svg").to_owned(),
            ),
            "/desk.svg" => (
                "image/svg+xml",
                include_str!("../../assets/browser-icons/desk.browser.dweb.svg").to_owned(),
            ),
            _ => return json_response(404, Value::Null),
        };
        Response {
            status: 200,
            mime,
            body,
        }
    }

    fn launcher(&self) -> String {
        let mut grid = String::new();
        let mut dock = String::new();
        for (index, (id, short, name)) in BUILT_INS
            .iter()
            .filter(|m| m.categories.contains(&"application"))
            .map(|m| (m.id, m.short, m.name))
            .chain(
                self.apps
                    .values()
                    .map(|a| (a.id.as_str(), a.short_name.as_str(), a.name.as_str())),
            )
            .enumerate()
        {
            let pinned = matches!(id, BROWSER | JMM);
            let glyph = match id {
                BROWSER => r#"<img src="/browser.svg" alt="">"#.to_owned(),
                JMM => r#"<img src="/manager.svg" alt="">"#.to_owned(),
                _ => format!(
                    "<b>{}</b>",
                    escape(&short.chars().take(1).collect::<String>())
                ),
            };
            let short = escape(short);
            let name = escape(name);
            let id = escape(id);
            let tile = format!(r#"<span class="tile c{}">{glyph}</span>"#, index % 6);
            let attrs =
                format!(r#"data-app="{id}" href="dweb://open?app_id={id}" title="{short} · {id}""#);
            write!(
                grid,
                r#"<a {attrs} data-name="{name}">{tile}<span class="label">{short}</span></a>"#
            )
            .unwrap();
            let state = if pinned { "data-pinned" } else { "hidden" };
            write!(
                dock,
                r#"<a {attrs} {state} aria-label="{short}">{tile}<i></i></a>"#
            )
            .unwrap();
        }
        include_str!("../../assets/desk.html")
            .replace("<!--dock-->", &dock)
            .replace("<!--grid-->", &grid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        library::recordable,
        modules::{DESK, DESKTOP, Link, WebApp, query},
    };

    #[test]
    fn desktop_is_a_service_and_only_available_to_an_enabled_profile() {
        assert_eq!(query(DESK).unwrap().categories, ["service", "desktop"]);
        assert!(!crate::bundle::valid_id(DESK));
        assert!(!recordable(DESKTOP));
        let mut registry = Registry::default();
        assert_eq!(registry.respond("GET", DESKTOP).status, 404);
        registry.enable_desktop();
        assert_eq!(registry.respond("POST", DESKTOP).status, 405);
        for path in [
            "?source=x",
            "list",
            "other.js",
            "closeApp?app_id=web.browser.dweb",
        ] {
            assert_eq!(
                registry.respond("GET", &format!("{DESKTOP}{path}")).status,
                404
            );
        }
        for path in [
            "",
            "browser.svg",
            "manager.svg",
            "desk.svg",
            "desk.js",
            "desk.css",
        ] {
            assert_eq!(
                registry.respond("GET", &format!("{DESKTOP}{path}")).status,
                200
            );
        }
        for raw in [
            "file://desk.browser.dweb/",
            "dweb://open?app_id=desk.browser.dweb",
        ] {
            assert_eq!(
                Link::parse(raw)
                    .unwrap()
                    .destination(crate::library::PROVIDERS[0])
                    .as_deref(),
                Some(DESKTOP)
            );
        }
    }

    #[test]
    fn launcher_includes_only_applications_and_escapes_untrusted_metadata() {
        let mut registry = Registry::default();
        registry.enable_desktop();
        registry.register(&WebApp {
            id: "my.demo.dweb".into(),
            name: "\"><img src=x>".into(),
            short_name: "<script>".into(),
            version: "1.0.0".into(),
        });
        let page = registry.respond("GET", DESKTOP).body;
        assert!(!page.contains("dns.std.dweb"));
        assert!(!page.contains("<img src=x>"));
        assert!(page.contains("&lt;script&gt;"));
        for id in [BROWSER, JMM, "my.demo.dweb"] {
            assert_eq!(page.matches(&format!("data-app=\"{id}\"")).count(), 2);
        }
    }
}
