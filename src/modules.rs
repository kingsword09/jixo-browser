//! Per-session DWeb Name System. The dispatcher and CEF resource handler
//! share the same immutable list of public manifests. No archive data is held here.
mod desk;
mod manager;
use crate::{
    browser_link::{BrowserLink, Target},
    library::{Provider, escape},
    navigation::HOME,
};
pub use manager::{MANAGER_ACTIONS, ManagerAction};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write};
use url::Url;

pub const DESK: &str = "desk.browser.dweb";
pub const DESKTOP: &str = "https://desk.browser.dweb/";
pub const JMM: &str = "jmm.browser.dweb";
pub const MANAGER: &str = "https://jmm.browser.dweb/";
pub const DNS: &str = "dns.std.dweb";
pub const BROWSER: &str = "web.browser.dweb";
pub const DIRECTORY: &str = "https://dns.std.dweb/";

#[derive(Clone, Debug)]
pub struct WebApp {
    pub id: String,
    pub name: String,
    pub short_name: String,
    pub version: String,
}

impl WebApp {
    fn manifest(&self) -> Value {
        // Static web frontends can be opened, but cannot claim a service,
        // arbitrary deep link, permission or IPC transport from metadata.
        json!({
            "id":self.id, "mmid":self.id, "name":self.name, "short_name":self.short_name,
            "version":self.version, "categories":["application"], "dweb_deeplinks":[],
            "dweb_protocols":[], "dweb_permissions":[], "icons":[], "shortcuts":[],
            "ipc_support_protocols":{"json":false,"cbor":false,"protobuf":false}
        })
    }
}

#[derive(Default)]
pub struct Registry {
    apps: BTreeMap<String, WebApp>,
    installations: BTreeMap<String, manager::Package>,
    management: bool,
    desktop: bool,
    review: Option<(i32, crate::apps::Review)>,
    notice: Option<String>,
}

impl Registry {
    pub fn add(&mut self, entry: &crate::apps::Entry) {
        let app = entry.app();
        self.register(app);
        if let Some((hash, size)) = entry.installation() {
            self.installations.insert(
                app.id.clone(),
                manager::Package {
                    hash: hash.to_owned(),
                    size,
                },
            );
        }
    }

    fn register(&mut self, app: &WebApp) {
        if query(&app.id).is_none() {
            self.apps.insert(app.id.clone(), app.clone());
        }
    }

    pub fn contains(&self, id: &str) -> bool {
        self.apps.contains_key(id)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Module {
    pub id: &'static str,
    name: &'static str,
    short: &'static str,
    categories: &'static [&'static str],
    links: &'static [&'static str],
    entry: &'static str,
}

const BUILT_INS: &[Module] = &[
    Module {
        id: BROWSER,
        name: "Web Browser",
        short: "浏览器",
        categories: &["application", "web-browser"],
        links: &["dweb://search", "dweb://openinbrowser"],
        entry: HOME,
    },
    Module {
        id: DNS,
        name: "Dweb Name System",
        short: "DNS",
        categories: &["service", "routing-service"],
        links: &["dweb://open"],
        entry: DIRECTORY,
    },
    Module {
        id: JMM,
        name: "Install Manager",
        short: "安装管理",
        categories: &["application", "service", "hub-service"],
        links: &[],
        entry: MANAGER,
    },
    Module {
        id: DESK,
        name: "Desk",
        short: "桌面",
        categories: &["service", "desktop"],
        links: &[],
        entry: DESKTOP,
    },
];

impl Module {
    pub fn manifest(&self) -> Value {
        json!({
            "id":self.id, "mmid":self.id, "name":self.name, "short_name":self.short,
            "categories":self.categories, "dweb_deeplinks":self.links,
            "dweb_protocols":[], "dweb_permissions":[], "icons":[], "shortcuts":[],
            "version":env!("CARGO_PKG_VERSION"),
            "ipc_support_protocols":{"json":true,"cbor":false,"protobuf":false}
        })
    }
}

pub fn query(id: &str) -> Option<&'static Module> {
    BUILT_INS.iter().find(|module| module.id == id)
}

fn plain_authority(url: &Url) -> bool {
    url.username().is_empty() && url.password().is_none() && url.port().is_none()
}

pub fn owner(raw: &str) -> Option<&'static Module> {
    let url = Url::parse(raw).ok()?;
    if !plain_authority(&url) {
        return None;
    }
    match url.scheme() {
        "file" => query(url.host_str()?),
        "dweb" if matches!(url.path(), "" | "/") => {
            let authority = format!("dweb://{}", url.host_str()?);
            BUILT_INS
                .iter()
                .find(|module| module.links.contains(&authority.as_str()))
        }
        _ => None,
    }
}

fn field(url: &Url, key: &str) -> Option<String> {
    let mut values = url.query_pairs().filter(|(name, _)| name == key);
    let value = values.next()?.1;
    (!value.is_empty() && values.next().is_none()).then(|| value.into_owned())
}

#[derive(Debug, Clone)]
pub enum Link {
    Browser(BrowserLink),
    Open(&'static Module),
    OpenApp(String),
    Inspect(Url),
}

impl Link {
    pub fn parse(raw: &str) -> Option<Self> {
        Self::parse_with(raw, |_| false)
    }

    // Startup arguments arrive before the profile catalogue is available.
    // discover_apps must resolve this ID before CEF initialization.
    pub(crate) fn launch(raw: &str) -> Option<Self> {
        Self::parse_with(raw, crate::bundle::valid_id)
    }

    pub fn parse_in(raw: &str, registry: &Registry) -> Option<Self> {
        Self::parse_with(raw, |id| registry.contains(id))
    }

    fn parse_with(raw: &str, accepts: impl Fn(&str) -> bool) -> Option<Self> {
        if raw.chars().any(char::is_control) {
            return None;
        }
        let raw = raw.trim();
        match owner(raw)?.id {
            BROWSER => BrowserLink::parse(raw).map(Self::Browser),
            DESK if raw == "file://desk.browser.dweb/" => query(DESK).map(Self::Open),
            JMM => {
                let url = Url::parse(raw).ok()?;
                if !matches!(url.path(), "/" | "/detail" | "/isInstalled") {
                    return None;
                }
                let mut internal = Url::parse(MANAGER).ok()?;
                internal.set_path(url.path());
                internal.set_query(url.query());
                Some(Self::Inspect(internal))
            }
            DNS => {
                let url = Url::parse(raw).ok()?;
                if url.scheme() == "dweb" || url.path() == "/open" {
                    let id = field(&url, "app_id")?;
                    return query(&id)
                        .map(Self::Open)
                        .or_else(|| accepts(&id).then_some(Self::OpenApp(id)));
                }
                if !matches!(url.path(), "/" | "/query" | "/queryDeeplink" | "/search") {
                    return None;
                }
                let mut internal = Url::parse(DIRECTORY).ok()?;
                internal.set_path(url.path());
                internal.set_query(url.query());
                Some(Self::Inspect(internal))
            }
            _ => None,
        }
    }

    pub fn target(&self) -> Target {
        match self {
            Self::Browser(link) => link.target,
            Self::Open(_) | Self::OpenApp(_) => Target::New,
            Self::Inspect(_) => Target::Current,
        }
    }

    pub fn destination(&self, provider: Provider) -> Option<String> {
        match self {
            Self::Browser(link) => link.destination(provider),
            Self::Open(module) => Some(module.entry.into()),
            // Opening an app requires a dedicated request context.
            Self::OpenApp(_) => None,
            Self::Inspect(url) => Some(url.to_string()),
        }
    }
}

pub struct Response {
    pub status: i32,
    pub mime: &'static str,
    pub body: String,
}

fn json_response(status: i32, value: Value) -> Response {
    Response {
        status,
        mime: "application/json",
        body: value.to_string(),
    }
}

impl Registry {
    pub fn respond(&self, method: &str, raw: &str) -> Response {
        let Ok(url) = Url::parse(raw) else {
            return json_response(400, Value::Null);
        };
        if url.scheme() != "https"
            || !matches!(url.host_str(), Some(DNS | JMM | DESK))
            || !plain_authority(&url)
        {
            return json_response(404, Value::Null);
        }
        if method != "GET" {
            return json_response(405, Value::Null);
        }
        if url.host_str() == Some(DESK) {
            return self.desk(&url);
        }
        if url.host_str() == Some(JMM) {
            return self.manager(&url);
        }
        let result = match url.path() {
            "/" => {
                return Response {
                    status: 200,
                    mime: "text/html",
                    body: self.directory(),
                };
            }
            "/query" => field(&url, "app_id").map(|id| {
                query(&id)
                    .map(Module::manifest)
                    .or_else(|| self.apps.get(&id).map(WebApp::manifest))
                    .unwrap_or(Value::Null)
            }),
            "/queryDeeplink" => field(&url, "deeplink").map(|link| {
                owner(&link)
                    .filter(|_| link.starts_with("dweb://"))
                    .map_or(Value::Null, Module::manifest)
            }),
            "/search" => field(&url, "category").map(|cat| {
                Value::Array(
                    BUILT_INS
                        .iter()
                        .filter(|m| m.categories.contains(&cat.as_str()))
                        .map(Module::manifest)
                        .chain(
                            self.apps
                                .values()
                                .filter(|_| cat == "application")
                                .map(WebApp::manifest),
                        )
                        .collect(),
                )
            }),
            _ => return json_response(404, Value::Null),
        };
        result.map_or_else(
            || json_response(400, Value::Null),
            |data| json_response(200, data),
        )
    }

    fn directory(&self) -> String {
        let mut html = format!(
            r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>DWeb 模块</title><style>{}</style></head><body>
<main class="library"><header><h1>DWeb 模块</h1></header>"#,
            include_str!("../assets/pages.css")
        );
        for (id, short) in BUILT_INS.iter().map(|m| (m.id, m.short)).chain(
            self.apps
                .values()
                .map(|app| (app.id.as_str(), app.short_name.as_str())),
        ) {
            write!(html,r#"<div class="row"><a class="primary" href="dweb://open?app_id={id}"><strong>{short}</strong><small>{id}</small></a><a href="/query?app_id={id}">查看清单</a></div>"#,id=escape(id),short=escape(short)).unwrap();
        }
        html.push_str("</main></body></html>");
        html
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::PROVIDERS;
    fn respond(method: &str, raw: &str) -> Response {
        Registry::default().respond(method, raw)
    }

    #[test]
    fn local_app_metadata_and_links_are_scoped_and_inert() {
        let mut registry = Registry::default();
        let mut app = WebApp {
            id: "local.demo.dweb".into(),
            name: "Demo".into(),
            short_name: "<strong> & \"test\"".into(),
            version: "1.0".into(),
        };
        registry.register(&app);
        app.id = BROWSER.into();
        registry.register(&app);
        let html = registry.respond("GET", DIRECTORY).body;
        assert!(html.contains("&lt;strong&gt; &amp; &quot;test&quot;"));
        assert_eq!(
            html.matches("dweb://open?app_id=").count(),
            BUILT_INS.len() + 1
        );
        let read = |path: &str| {
            serde_json::from_str::<Value>(
                &registry.respond("GET", &format!("{DIRECTORY}{path}")).body,
            )
            .unwrap()
        };
        assert_eq!(read("query?app_id=web.browser.dweb")["name"], "Web Browser");
        assert_eq!(
            read("search?category=application")[2],
            read("query?app_id=local.demo.dweb")
        );
        assert_eq!(read("search?category=service").as_array().unwrap().len(), 3);
        for raw in [
            "dweb://open?app_id=local.demo.dweb",
            "file://dns.std.dweb/open?app_id=local.demo.dweb",
        ] {
            assert!(
                matches!(Link::parse_in(raw,&registry),Some(Link::OpenApp(id)) if id=="local.demo.dweb")
            );
            assert!(Link::parse(raw).is_none());
        }
        assert!(
            Link::parse_in(
                "dweb://open?app_id=local.demo.dweb&app_id=web.browser.dweb",
                &registry
            )
            .is_none()
        );
    }

    fn get(path: &str, status: i32) -> Value {
        let response = respond("GET", &format!("{DIRECTORY}{path}"));
        assert_eq!(response.status, status);
        assert_eq!(response.mime, "application/json");
        serde_json::from_str(&response.body).unwrap()
    }
    #[test]
    fn exact_authority_and_module_routes() {
        for (raw, id) in [
            ("dweb://open?app_id=web.browser.dweb", DNS),
            ("dweb://openinbrowser?url=a", BROWSER),
            ("file://web.browser.dweb/search?q=x", BROWSER),
        ] {
            assert_eq!(owner(raw).unwrap().id, id);
        }
        for raw in [
            "dweb://openanything",
            "dweb://open/path",
            "dweb://a@open",
            "dweb://open:80",
            "dweb://search.example",
            "file://unknown.dweb/query",
        ] {
            assert!(owner(raw).is_none(), "{raw}");
        }
        let open = Link::parse("dweb://open?app_id=web.browser.dweb").unwrap();
        assert_eq!(open.destination(PROVIDERS[0]).as_deref(), Some(HOME));
        assert_eq!(open.target(), Target::New);
        assert!(Link::parse("dweb://open?app_id=missing.dweb").is_none());
        assert!(Link::parse("file://dns.std.dweb/uninstall?app_id=web.browser.dweb").is_none());
        let read = Link::parse("file://dns.std.dweb/query?app_id=web.browser.dweb").unwrap();
        assert_eq!(
            read.destination(PROVIDERS[0]).unwrap(),
            "https://dns.std.dweb/query?app_id=web.browser.dweb"
        );
    }
    #[test]
    fn manifest_contract_and_errors() {
        let found = get("query?app_id=web.browser.dweb", 200);
        assert_eq!(found["mmid"], BROWSER);
        assert_eq!(found["id"], found["mmid"]);
        assert_eq!(
            get(
                "queryDeeplink?deeplink=dweb%3A%2F%2Fopeninbrowser%3Furl%3Dx",
                200
            ),
            found
        );
        assert_eq!(
            get("queryDeeplink?deeplink=dweb%3A%2F%2Fopen", 200)["mmid"],
            DNS
        );
        assert_eq!(get("search?category=web-browser", 200), json!([found]));
        assert_eq!(get("search?category=service", 200)[0]["id"], DNS);
        assert_eq!(get("search?category=missing", 200), json!([]));
        assert_eq!(get("query?app_id=missing", 200), Value::Null);
        get("query?app_id=a&app_id=b", 400);
        get("queryDeeplink", 400);
        get("open?app_id=web.browser.dweb", 404);
        assert_eq!(respond("POST", DIRECTORY).status, 405);
        assert_eq!(
            respond("GET", "https://dns.std.dweb:444/query?app_id=a").status,
            404
        );
    }
}
