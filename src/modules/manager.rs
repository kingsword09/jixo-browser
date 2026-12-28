use super::{MANAGER, Registry, Response, escape, field, json_response};
use crate::apps::Review;

pub const MANAGER_ACTIONS: &str = "https://jmm.browser.dweb/action/";
#[derive(Clone)]
pub enum ManagerAction {
    Choose,
    Remove(String),
    Decide { token: String, confirm: bool },
}

fn review_url(token: &str) -> String {
    format!("{MANAGER}review/{token}")
}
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
.notice {{background:var(--soft);padding:14px 18px;line-height:1.6;border-radius:12px;overflow-wrap:anywhere}}
.danger {{color:light-dark(#a02937,#f59ca7)}} .notice a {{font-weight:600}}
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
    pub fn enable_management(&mut self) {
        self.management = true;
    }

    pub fn notice(&mut self, message: String) {
        self.review = None;
        self.notice = Some(message);
    }

    pub fn request_review(&mut self, tab: i32, review: Review) -> String {
        let url = review_url(&review.token);
        self.review = Some((tab, review));
        self.notice = None;
        url
    }

    pub fn take_review(&mut self, tab: i32, token: &str) -> Option<Review> {
        if self
            .review
            .as_ref()
            .is_some_and(|(id, review)| *id == tab && review.token == token)
        {
            self.review.take().map(|(_, review)| review)
        } else {
            None
        }
    }

    pub fn manager_action(
        &self,
        tab: i32,
        source: &str,
        target: &str,
        gesture: bool,
    ) -> Option<ManagerAction> {
        if !self.management || !gesture {
            return None;
        }
        let action = target.strip_prefix(MANAGER_ACTIONS)?;
        if action == "choose" && source == MANAGER {
            return Some(ManagerAction::Choose);
        }
        if let Some(id) = action.strip_prefix("remove/")
            && self.installations.contains_key(id)
            && source == format!("{MANAGER}detail?app_id={id}")
        {
            return Some(ManagerAction::Remove(id.to_owned()));
        }
        let (owner, review) = self.review.as_ref()?;
        if *owner != tab || source != review_url(&review.token) {
            return None;
        }
        let (decision, token) = action.split_once('/')?;
        if token != review.token || !matches!(decision, "confirm" | "cancel") {
            return None;
        }
        Some(ManagerAction::Decide {
            token: token.into(),
            confirm: decision == "confirm",
        })
    }

    fn review_page(&self, url: &Url) -> Response {
        let Some((_, r)) = self
            .review
            .as_ref()
            .filter(|(_, r)| url.as_str() == review_url(&r.token))
        else {
            return page(404, "确认已失效", "<p>请返回安装管理重新选择应用。</p>");
        };
        let app = r.app();
        let title = format!("确认{}", r.label());
        let note = if r.removes_app() {
            "将移除本地安装包。原站点数据会保留在磁盘上，重新安装时会使用新的档案。"
        } else {
            "发布者身份未经验证。请确认安装包来源。安装和更新均会使用新的站点档案。"
        };
        let version = if let Some(old) = r.old_version()
            && !r.removes_app()
        {
            format!("{} → {}", escape(old), escape(&app.version))
        } else {
            escape(&app.version)
        };
        let mut permissions = String::new();
        for grant in r.grants() {
            let direction = if grant.incoming {
                "允许调用方"
            } else {
                "请求调用"
            };
            let stream = if grant.shared_memory {
                "（含流式读取和共享内存）"
            } else if grant.stream {
                "（含流式读取）"
            } else {
                ""
            };
            write!(
                permissions,
                "<dt>{direction}</dt><dd>{} · {}{stream}</dd>",
                escape(&grant.peer),
                escape(&grant.service)
            )
            .unwrap();
        }
        let body = format!(
            r#"<dl><dt>应用名称</dt><dd>{name}</dd><dt>应用 ID</dt><dd>{id}</dd>
<dt>版本</dt><dd>{version}</dd><dt>安装包大小</dt><dd>{size} 字节</dd>
<dt>SHA-256</dt><dd><code>{digest}</code></dd>{permissions}</dl>
<p class="notice">{note}</p><nav><a class="secondary" id="cancel" href="/action/cancel/{token}">取消</a>
<a class="open" id="confirm" href="/action/confirm/{token}">{title}</a></nav>"#,
            id = escape(&app.id),
            name = escape(&app.name),
            size = r.size(),
            digest = escape(r.digest()),
            token = r.token
        );
        page(200, &title, &body)
    }

    pub(super) fn manager(&self, url: &Url) -> Response {
        match url.path() {
            "/" => {
                let mut body = String::new();
                if self.management {
                    if let Some(message) = &self.notice {
                        write!(
                            body,
                            r#"<p class="notice" role="status">{}</p>"#,
                            escape(message)
                        )
                        .unwrap();
                    }
                    body.push_str(r#"<div class="row"><span class="primary">从本机安装或更新应用<small>选择安装包旁的 metadata.json</small></span><a id="choose" class="open" href="/action/choose">选择文件</a></div>"#);
                }
                write!(body, "<h2>本地应用 · {}</h2>", self.installations.len()).unwrap();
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
            path if path.starts_with("/review/") => self.review_page(url),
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
                let mut body = format!(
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
                if self.management {
                    write!(body,r#"<a class="secondary danger" id="remove" href="/action/remove/{}">卸载应用</a>"#,escape(&id)).unwrap();
                }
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
    fn requires_trusted_manager_gestures() {
        let mut registry = Registry::default();
        let target = format!("{MANAGER_ACTIONS}choose");
        assert!(registry.manager_action(1, MANAGER, &target, true).is_none());
        registry.enable_management();
        assert!(
            registry
                .manager_action(1, MANAGER, &target, false)
                .is_none()
        );
        assert!(
            registry
                .manager_action(1, "https://other.invalid/", &target, true)
                .is_none()
        );
        assert!(
            registry
                .manager_action(1, MANAGER, &format!("{target}?file=x"), true)
                .is_none()
        );
        assert!(matches!(
            registry.manager_action(1, MANAGER, &target, true),
            Some(ManagerAction::Choose)
        ));
        assert_eq!(registry.respond("GET", &target).status, 404);
    }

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
