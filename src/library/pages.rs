use super::{Library, PROVIDERS, Page, Result, recordable};
use std::fmt::Write;

pub(crate) fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const SHORTCUTS: &[(Page, &str)] = &[
    (Page::Bookmarks, "M6 3h12v18l-6-4-6 4V3Z M9 7h6"),
    (Page::History, "M3 11a9 9 0 1 1 2 7 M3 5v6h6 M12 7v5l3 2"),
    (
        Page::Engines,
        "M16 10a6 6 0 1 1-12 0 6 6 0 1 1 12 0 M15 15l6 6 M8 10h4 M10 8v4",
    ),
    (Page::Downloads, "M12 3v12 M6 9l6 6 6-6 M4 15v5h16v-5"),
];

impl Library {
    pub fn render(&self, url: &str) -> Result<Option<String>> {
        let Some(page) = self.page(url) else {
            return Ok(None);
        };
        let mut html = format!(
            r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title><style>{}</style></head><body>"#,
            page.name(),
            include_str!("../../assets/pages.css")
        );
        if page == Page::Home {
            write!(html,r#"<main class="home"><div class="hero">{}</div><h1>Jixo Browser</h1><div class="shortcuts">"#,include_str!("../../assets/dweb.svg")).unwrap();
            for (p, icon) in SHORTCUTS {
                write!(html,r#"<a href="{}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="{}"/></svg>{}</a>"#,self.document(p.address()),icon,p.name()).unwrap();
            }
            html.push_str("</div></main>");
        } else {
            write!(
                html,
                r#"<main class="library"><header><a href="{}">← 首页</a><h1>{}</h1></header>"#,
                self.document(Page::Home.address()),
                page.name()
            )
            .unwrap();
            if page == Page::Downloads {
                self.render_downloads(&mut html, url)?;
            } else if page == Page::Engines {
                let selected = self.provider_index()?;
                for (i, provider) in PROVIDERS.iter().enumerate() {
                    let (class, label) = if i == selected {
                        (" selected", "✓ 当前使用")
                    } else {
                        ("", "设为默认")
                    };
                    write!(html,r#"<a class="row{class}" href="{}action/provider/{i}"><span>{}</span><span class="secondary">{label}</span></a>"#,self.root,provider.name).unwrap();
                }
            } else {
                let offset = url
                    .split_once("?offset=")
                    .and_then(|(_, value)| value.parse::<u32>().ok())
                    .unwrap_or(0) as usize;
                let sites = self.entries(page, offset)?;
                let mut day = String::new();
                if sites.is_empty() {
                    let text = if page == Page::Bookmarks {
                        "暂无书签。浏览网页时按 ⌘D 保存书签。"
                    } else {
                        "暂无历史记录"
                    };
                    write!(html, r#"<p class="empty">{text}</p>"#).unwrap();
                }
                for site in sites.iter().take(50) {
                    if !recordable(&site.url) {
                        continue;
                    }
                    if site.day != day {
                        day.clone_from(&site.day);
                        write!(html, "<h2>{}</h2>", escape(&day)).unwrap();
                    }
                    let addr = escape(&site.url);
                    let title = if site.title.is_empty() {
                        &addr
                    } else {
                        &escape(&site.title)
                    };
                    let action = if page == Page::History {
                        "forget"
                    } else {
                        "unbookmark"
                    };
                    write!(html,r#"<div class="row"><a class="primary" href="{addr}" rel="noreferrer"><span>{title}</span><small>{addr}</small></a><a class="secondary" href="{}action/{action}/{}">移除</a></div>"#,self.root,site.id).unwrap();
                }
                html.push_str("<nav>");
                if offset > 0 {
                    write!(
                        html,
                        r#"<a class="secondary" href="?offset={}">上一页</a>"#,
                        offset.saturating_sub(50)
                    )
                    .unwrap();
                }
                if sites.len() > 50 {
                    write!(
                        html,
                        r#"<a class="secondary" href="?offset={}">下一页</a>"#,
                        offset + 50
                    )
                    .unwrap();
                }
                html.push_str("</nav>");
            }
            html.push_str("</main>");
        }
        html.push_str("</body></html>");
        Ok(Some(html))
    }
}

impl Library {
    fn render_downloads(&self, html: &mut String, url: &str) -> Result<()> {
        use super::downloads::Status;
        let all = self.downloads()?;
        let selected = url.split_once("?type=").map_or("all", |(_, kind)| kind);
        html.push_str("<nav>");
        for (key, label) in [
            ("all", "全部"),
            ("image", "图片"),
            ("video", "视频"),
            ("audio", "音频"),
            ("other", "其他"),
        ] {
            let class = if selected == key { " selected" } else { "" };
            write!(
                html,
                r#"<a class="secondary{class}" href="?type={key}">{label}</a>"#
            )
            .unwrap();
        }
        html.push_str("</nav>");
        let mut count = 0;
        for item in all {
            let kind = item
                .mime
                .split('/')
                .next()
                .filter(|key| matches!(*key, "image" | "video" | "audio"))
                .unwrap_or("other");
            if selected != "all" && selected != kind {
                continue;
            }
            count += 1;
            let name = std::path::Path::new(&item.path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&item.name);
            let total = if item.total > 0 {
                format!(" / {}", item.total)
            } else {
                String::new()
            };
            write!(html,r#"<div class="row"><div class="primary"><span>{}</span><small>{} · {}{} B</small>"#,escape(name),item.status.label(),item.received,total).unwrap();
            if item.status == Status::Complete {
                write!(html, "<small>{}</small>", escape(&item.path)).unwrap();
            }
            html.push_str("</div>");
            let actions: &[(&str, &str)] = match item.status {
                Status::Choosing => &[],
                Status::Running => &[("pause", "暂停"), ("cancel", "取消")],
                Status::Paused => &[("resume", "继续"), ("cancel", "取消")],
                _ => &[("discard", "移除记录")],
            };
            for (action, label) in actions {
                write!(
                    html,
                    r#"<a class="secondary" href="{}action/{action}/{}">{label}</a>"#,
                    self.root, item.id
                )
                .unwrap();
            }
            html.push_str("</div>");
        }
        if count == 0 {
            html.push_str(r#"<p class="empty">暂无下载记录</p>"#);
        }
        Ok(())
    }
}
