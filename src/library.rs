//! Profile-local browser data and the addresses understood by our CEF handler.
pub mod downloads;
mod pages;
use downloads::Control;
pub(crate) use pages::escape;

use rusqlite::{Connection, OptionalExtension, Result, params};
use std::{path::Path, sync::Mutex};
use url::Url;

pub const DOMAIN: &str = "browser.fde2e.invalid";
pub const ORIGIN: &str = "https://browser.fde2e.invalid/";
pub const DATABASE: &str = "browser-library.sqlite3";

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Home,
    Bookmarks,
    History,
    Engines,
    Downloads,
}

impl Page {
    pub fn address(self) -> &'static str {
        match self {
            Self::Home => "about:newtab",
            Self::Bookmarks => "about:bookmarks",
            Self::History => "about:history",
            Self::Engines => "about:engines",
            Self::Downloads => "about:downloads",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Home => "Dweb Browser",
            Self::Bookmarks => "书签",
            Self::History => "历史记录",
            Self::Engines => "搜索引擎",
            Self::Downloads => "下载",
        }
    }
    pub fn parse(address: &str) -> Option<Self> {
        let trimmed = address.trim_end_matches('/');
        [
            Self::Home,
            Self::Bookmarks,
            Self::History,
            Self::Engines,
            Self::Downloads,
        ]
        .into_iter()
        .find(|page| page.address() == trimmed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    RemoveBookmark(i64),
    RemoveVisit(i64),
    RemoveDownload(i64),
    Transfer(i64, Control),
    SetProvider(usize),
}

#[derive(Clone, Copy)]
pub struct Provider {
    pub name: &'static str,
    url: &'static str,
    key: &'static str,
}

impl Provider {
    pub fn search(&self, text: &str) -> String {
        let mut url = Url::parse(self.url).expect("checked-in HTTPS search template");
        url.query_pairs_mut().append_pair(self.key, text);
        url.into()
    }
}

pub const PROVIDERS: [Provider; 8] = [
    Provider {
        name: "必应",
        url: "https://www.bing.com/search",
        key: "q",
    },
    Provider {
        name: "百度",
        url: "https://www.baidu.com/s",
        key: "wd",
    },
    Provider {
        name: "Google",
        url: "https://www.google.com/search",
        key: "q",
    },
    Provider {
        name: "360",
        url: "https://www.so.com/s",
        key: "q",
    },
    Provider {
        name: "搜狗",
        url: "https://www.sogou.com/web",
        key: "query",
    },
    Provider {
        name: "DuckDuckGo",
        url: "https://duckduckgo.com/",
        key: "q",
    },
    Provider {
        name: "雅虎",
        url: "https://sg.search.yahoo.com/search",
        key: "p",
    },
    Provider {
        name: "神马",
        url: "https://m.sm.cn/s",
        key: "q",
    },
];

pub struct Library {
    db: Mutex<Connection>,
    root: String,
}

struct Site {
    id: i64,
    title: String,
    url: String,
    day: String,
}

pub fn recordable(input: &str) -> bool {
    matches!(Url::parse(input), Ok(u) if matches!(u.scheme(),"http"|"https") && u.has_host()
        && u.host_str()!=Some(DOMAIN) && !matches!(u.host_str(),Some(crate::modules::DNS|crate::modules::JMM|crate::modules::DESK)) && u.username().is_empty() && u.password().is_none())
}

impl Library {
    pub fn open(profile: &Path) -> Result<Self> {
        Self::from_connection(Connection::open(profile.join(DATABASE))?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(db: Connection) -> Result<Self> {
        db.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS bookmarks (
              id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, url TEXT NOT NULL UNIQUE
            );
            CREATE TABLE IF NOT EXISTS visits (
              id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, url TEXT NOT NULL,
              day TEXT NOT NULL DEFAULT (date('now','localtime')), normalized TEXT NOT NULL,
              UNIQUE(day,normalized)
            );
            CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        ",
        )?;
        downloads::initialize(&db)?;
        let mut nonce = [0u8; 16];
        getrandom::fill(&mut nonce).map_err(|_| rusqlite::Error::InvalidQuery)?;
        let root = format!("{ORIGIN}{:032x}/", u128::from_le_bytes(nonce));
        Ok(Self {
            db: Mutex::new(db),
            root,
        })
    }

    fn connection(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn document(&self, address: &str) -> String {
        Page::parse(address).map_or_else(
            || address.into(),
            |p| format!("{}{}", self.root, &p.address()[6..]),
        )
    }

    pub fn page(&self, url: &str) -> Option<Page> {
        let route = url.strip_prefix(&self.root)?.split('?').next()?;
        Page::parse(&format!("about:{route}"))
    }

    pub fn action(&self, source: &str, target: &str, user_gesture: bool) -> Option<Change> {
        if !user_gesture {
            return None;
        }
        let page = self.page(source)?;
        let (kind, id) = target
            .strip_prefix(&self.root)?
            .strip_prefix("action/")?
            .split_once('/')?;
        match (page, kind) {
            (Page::Bookmarks, "unbookmark") => Some(Change::RemoveBookmark(id.parse().ok()?)),
            (Page::History, "forget") => Some(Change::RemoveVisit(id.parse().ok()?)),
            (Page::Downloads, "discard") => Some(Change::RemoveDownload(id.parse().ok()?)),
            (Page::Downloads, "pause") => Some(Change::Transfer(id.parse().ok()?, Control::Pause)),
            (Page::Downloads, "resume") => {
                Some(Change::Transfer(id.parse().ok()?, Control::Resume))
            }
            (Page::Downloads, "cancel") => {
                Some(Change::Transfer(id.parse().ok()?, Control::Cancel))
            }
            (Page::Engines, "provider") => {
                let i = id.parse::<usize>().ok()?;
                (i < PROVIDERS.len()).then_some(Change::SetProvider(i))
            }
            _ => None,
        }
    }

    pub fn apply(&self, change: Change) -> Result<()> {
        let db = self.connection();
        match change {
            Change::RemoveBookmark(id) => db.execute("DELETE FROM bookmarks WHERE id=?", [id])?,
            Change::RemoveVisit(id) => db.execute("DELETE FROM visits WHERE id=?", [id])?,
            Change::RemoveDownload(id)=>db.execute("DELETE FROM downloads WHERE id=? AND status IN ('complete','interrupted','canceled')",[id])?,
            Change::Transfer(_,_)=>return Err(rusqlite::Error::InvalidQuery),
            Change::SetProvider(i) => {
                let provider = PROVIDERS.get(i).ok_or(rusqlite::Error::InvalidQuery)?;
                db.execute(
                    "INSERT OR REPLACE INTO settings (key,value) VALUES ('provider',?)",
                    [provider.url],
                )?
            }
        };
        Ok(())
    }

    pub fn provider_index(&self) -> Result<usize> {
        let text = self
            .connection()
            .query_row(
                "SELECT value FROM settings WHERE key='provider'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(PROVIDERS
            .iter()
            .position(|p| Some(p.url) == text.as_deref())
            .unwrap_or(0))
    }

    pub fn bookmarked(&self, url: &str) -> Result<bool> {
        self.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM bookmarks WHERE url=?)",
            [url],
            |row| row.get(0),
        )
    }

    pub fn toggle_bookmark(&self, url: &str, title: &str) -> Result<()> {
        if !recordable(url) {
            return Ok(());
        }
        let mut db = self.connection();
        let tx = db.transaction()?;
        if tx.execute("DELETE FROM bookmarks WHERE url=?", [url])? == 0 {
            tx.execute("INSERT INTO bookmarks(title,url) VALUES(?,?)", [title, url])?;
        }
        tx.commit()
    }

    pub fn visit(&self, url: &str, title: &str) -> Result<()> {
        if recordable(url) {
            self.connection().execute(
                "INSERT OR REPLACE INTO visits(title,url,normalized) VALUES(?,?,?)",
                params![title, url, url.trim_end_matches('/')],
            )?;
        }
        Ok(())
    }

    pub fn update_title(&self, url: &str, title: &str) -> Result<()> {
        if recordable(url) && !title.is_empty() {
            self.connection().execute("UPDATE visits SET title=? WHERE day=date('now','localtime') AND normalized=? AND url=?",
                params![title,url.trim_end_matches('/'),url])?;
        }
        Ok(())
    }

    fn entries(&self, page: Page, offset: usize) -> Result<Vec<Site>> {
        let sql = match page {
            Page::Bookmarks => {
                "SELECT id,title,url,'' FROM bookmarks ORDER BY id DESC LIMIT 51 OFFSET ?"
            }
            Page::History => {
                "SELECT id,title,url,day FROM visits ORDER BY id DESC LIMIT 51 OFFSET ?"
            }
            _ => return Ok(Vec::new()),
        };
        let db = self.connection();
        let mut stmt = db.prepare(sql)?;
        stmt.query_map([offset as i64], |row| {
            Ok(Site {
                id: row.get(0)?,
                title: row.get(1)?,
                url: row.get(2)?,
                day: row.get(3)?,
            })
        })?
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn fixture() -> (std::path::PathBuf, Library) {
        let mut id = [0u8; 12];
        getrandom::fill(&mut id).unwrap();
        let path = std::env::temp_dir().join(format!("fde2e-library-{id:x?}"));
        std::fs::create_dir(&path).unwrap();
        let library = Library::open(&path).unwrap();
        (path, library)
    }

    #[test]
    fn reopens_history_bookmarks_and_provider() {
        let (path, store) = fixture();
        store.visit("https://example.org/", "old").unwrap();
        store.visit("https://example.org", "new").unwrap();
        store.visit("about:newtab", "home").unwrap();
        store
            .visit("https://user:private@example.org/", "private")
            .unwrap();
        store
            .visit(&store.document("about:history"), "internal")
            .unwrap();
        store
            .toggle_bookmark("https://example.org/", "site")
            .unwrap();
        store
            .toggle_bookmark("https://example.com/", "newer")
            .unwrap();
        store.apply(Change::SetProvider(5)).unwrap();
        let old = store.document("about:history");
        drop(store);
        let store = Library::open(&path).unwrap();
        assert_eq!(store.page(&old), None);
        let history = store.entries(Page::History, 0).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].title, "new");
        assert_eq!(store.provider_index().unwrap(), 5);
        let saved = store.entries(Page::Bookmarks, 0).unwrap();
        assert_eq!(saved[0].title, "newer");
        store.apply(Change::RemoveBookmark(saved[0].id)).unwrap();
        store.apply(Change::RemoveVisit(history[0].id)).unwrap();
        assert!(store.entries(Page::History, 0).unwrap().is_empty());
        assert!(!store.bookmarked("https://example.com/").unwrap());
        assert!(store.bookmarked("https://example.org/").unwrap());
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn checks_page_origin_gesture_and_provider_range() {
        let (path, store) = fixture();
        let target = format!("{}action/provider/2", store.root);
        let source = store.document("about:engines");
        assert_eq!(
            store.action(&source, &target, true),
            Some(Change::SetProvider(2))
        );
        assert!(store.action(&source, &target, false).is_none());
        assert!(
            store
                .action("https://example.org/", &target, true)
                .is_none()
        );
        assert!(
            store
                .action(&store.document("about:history"), &target, true)
                .is_none()
        );
        assert!(
            store
                .action(&source, &format!("{target}99"), true)
                .is_none()
        );
        assert!(store.apply(Change::SetProvider(99)).is_err());
        assert_eq!(store.provider_index().unwrap(), 0);
        for p in PROVIDERS {
            let url = Url::parse(&p.search("a & b 中文")).unwrap();
            assert_eq!(url.scheme(), "https");
            assert_eq!(url.query_pairs().next().unwrap().1, "a & b 中文");
        }
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn escapes_website_text_and_never_embeds_an_active_script() {
        let (path, store) = fixture();
        store
            .toggle_bookmark(
                "https://example.org/?x=1&y=2",
                "<script>alert('x')</script>",
            )
            .unwrap();
        let html = store
            .render(&store.document("about:bookmarks"))
            .unwrap()
            .unwrap();
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("x=1&amp;y=2"));
        drop(store);
        std::fs::remove_dir_all(path).unwrap();
    }
}
