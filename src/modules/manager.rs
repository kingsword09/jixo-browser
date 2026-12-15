//! The JMM status and detail surfaces use the session's public catalogue.
//! Neither local paths nor untrusted manifest markup enter the document.
use super::{Registry, Response, escape, field, json_response};
use serde_json::Value;
use std::fmt::Write;
use url::Url;

pub(super) struct Package {
    pub hash: String,
    pub size: u64,
}

fn page(status: i32, title: &str, content: &str) -> Response {
    let body = format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title><style>{}
header>svg {{width:42px;height:42px;flex:none}}
header {{gap:12px}} header h1 {{flex:1}} h1,.row strong,dd {{overflow-wrap:anywhere}}
dl {{display:grid;grid-template-columns:6em minmax(0,1fr);gap:22px 10px;margin:32px 12px}}
dt,.muted {{color:var(--muted)}} dd {{margin:0}} .muted {{font-size:13px}}
code {{font:13px ui-monospace,monospace;line-height:1.7}}
.open {{background:var(--accent);color:var(--soft);padding:8px 18px;border-radius:18px;white-space:nowrap}}
</style></head><body><main class="library"><header>{}<h1>{title}</h1>
<a href="/">已安装</a></header>{content}</main></body></html>"#,
        include_str!("../../assets/pages.css"),
        include_str!("../../assets/browser-icons/jmm.browser.dweb.svg")
    );
    Response {
        status,
        mime: "text/html",
        body,
    }
}

impl Registry {
    pub(super) fn manager(&self, url: &Url) -> Response {
        match url.path() {
            "/" => {
                let mut body = format!("<h2>本地应用 · {}</h2>", self.installations.len());
                if self.installations.is_empty() {
                    body.push_str(r#"<p class="empty">当前档案中没有已安装的应用</p>"#);
                }
                for id in self.installations.keys() {
                    let app = &self.apps[id];
                    write!(body,r#"<div class="row"><a class="primary" href="/detail?app_id={id}"><strong>{name}</strong><small>{id}</small></a><span class="muted">{version}</span><a class="secondary" href="dweb://open?app_id={id}">打开</a></div>"#,
                       id=escape(id),name=escape(&app.name),version=escape(&app.version)).unwrap();
                }
                page(200, "安装管理", &body)
            }
            "/isInstalled" => match field(url, "app_id") {
                Some(id) => json_response(200, Value::Bool(self.installations.contains_key(&id))),
                None => json_response(400, Value::Null),
            },
            "/detail" => {
                let Some(id) = field(url, "app_id") else {
                    return page(400, "应用详情", "<p>缺少应用 ID</p>");
                };
                let Some(package) = self.installations.get(&id) else {
                    return page(404, "应用详情", "<p>当前档案中未安装此应用</p>");
                };
                let app = &self.apps[&id];
                let body = format!(
                    r#"<div class="row"><strong class="primary">{name}</strong><a class="open" href="dweb://open?app_id={id}">打开</a></div>
<dl><dt>应用 ID</dt><dd>{id}</dd><dt>版本</dt><dd>{version}</dd>
<dt>安装包大小</dt><dd>{size} 字节</dd><dt>SHA-256</dt><dd><code>{hash}</code></dd>
<dt>来源</dt><dd>本地安装包</dd><dt>发布者</dt><dd>身份未经验证</dd></dl>"#,
                    id = escape(&id),
                    name = escape(&app.name),
                    version = escape(&app.version),
                    size = package.size,
                    hash = escape(&package.hash)
                );
                page(200, "应用详情", &body)
            }
            _ => json_response(404, Value::Null),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{PROVIDERS, recordable};
    use crate::modules::{JMM, Link, MANAGER, WebApp};

    #[test]
    fn distinguishes_previews_and_escapes_installed_metadata() {
        let mut registry = Registry::default();
        let app = WebApp {
            id: "test.app.dweb".into(),
            name: "<script>alert(42)</script>".into(),
            short_name: "Test".into(),
            version: "1.2.3".into(),
        };
        registry.register(&app);
        let get = |reg: &Registry, path: &str| reg.respond("GET", &format!("{MANAGER}{path}"));
        assert_eq!(
            get(&registry, "isInstalled?app_id=test.app.dweb").body,
            "false"
        );
        assert!(get(&registry, "").body.contains("没有已安装的应用"));
        registry.installations.insert(
            app.id.clone(),
            Package {
                hash: "a".repeat(64),
                size: 1536,
            },
        );
        assert_eq!(
            get(&registry, "isInstalled?app_id=test.app.dweb").body,
            "true"
        );
        assert_eq!(
            get(&registry, "isInstalled?app_id=test.app.dweb&app_id=unknown").status,
            400
        );
        assert_eq!(get(&registry, "detail?app_id=unknown.dweb").status, 404);
        let detail = get(&registry, "detail?app_id=test.app.dweb");
        assert!(detail.body.contains("1536 字节"));
        for html in [detail.body, get(&registry, "").body] {
            assert!(html.contains("&lt;script&gt;"));
            assert!(!html.contains("<script>"));
            assert!(html.contains("dweb://open?app_id=test.app.dweb"));
        }
        assert!(!recordable(MANAGER));
        assert_eq!(registry.respond("POST", MANAGER).status, 405);
        for path in ["install", "uninstall", "update"] {
            assert_eq!(get(&registry, path).status, 404);
            assert!(Link::parse(&format!("file://{JMM}/{path}")).is_none());
        }
        let link = Link::parse("file://jmm.browser.dweb/detail?app_id=test.app.dweb").unwrap();
        assert_eq!(
            link.destination(PROVIDERS[0]).unwrap(),
            format!("{MANAGER}detail?app_id=test.app.dweb")
        );
        assert_eq!(
            Link::parse("dweb://open?app_id=jmm.browser.dweb")
                .unwrap()
                .destination(PROVIDERS[0])
                .unwrap(),
            MANAGER
        );
    }
}
